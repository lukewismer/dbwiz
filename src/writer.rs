use crate::format::{ColumnChunkMetadata, ColumnSchema, DataType, Footer, Header, RowGroupMetadata, ScalarValue, Trailer, ZoneMap};

use std::io::{self, Write};


pub enum ColumnData {
    Int32(Vec<i32>),
    Int64(Vec<i64>),
    Float64(Vec<f64>),
    Utf8(Vec<String>),
}

impl ColumnData {
    pub fn len(&self) -> usize {
        match self {
            ColumnData::Int32(v) => v.len(),
            ColumnData::Int64(v)=> v.len(),
            ColumnData::Float64(v) => v.len(),
            ColumnData::Utf8(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn data_type(&self) -> DataType {
        match self {
            ColumnData::Int32(_) => DataType::Int32,
            ColumnData::Int64(_) => DataType::Int64,
            ColumnData::Float64(_) => DataType::Float64,
            ColumnData::Utf8(_) => DataType::Utf8,
        }
    }
}

fn min_max_ord<T: Ord + Copy>(vals: &[T]) -> Option<(T, T)> {
    vals.iter().fold(None, |acc, &x| match acc {
        None => Some((x,x)),
        Some((min, max)) => Some((min.min(x), max.max(x))),
    })
}


pub fn compute_zone_map(col: &ColumnData) -> ZoneMap {
    match col {
        ColumnData::Int32(vals) => match min_max_ord(vals) {
            Some((min, max)) => ZoneMap {
                min: ScalarValue::Int32(min),
                max: ScalarValue::Int32(max),
            },
            None => ZoneMap { min: ScalarValue::Null, max: ScalarValue::Null},
        },
        ColumnData::Int64(vals) => match min_max_ord(vals) {
            Some((min, max)) => ZoneMap {
                min: ScalarValue::Int64(min),
                max: ScalarValue::Int64(max),
            },
            None => ZoneMap {min: ScalarValue::Null, max: ScalarValue::Null },
        },
        ColumnData::Float64(vals)=> {
            let bounds = vals
                .iter()
                .copied()
                .filter(|x| !x.is_nan())
                .fold(None, |acc, x| match acc{
                    None => Some((x, x)),
                    Some((min, max)) => Some((min.min(x), max.max(x))),
                });
            match bounds {
                Some((min, max)) => ZoneMap {
                    min: ScalarValue::Float64(min),
                    max: ScalarValue::Float64(max),
                },
                None => ZoneMap { min: ScalarValue::Null, max: ScalarValue::Null },
            }
        }
        ColumnData::Utf8(vals) => {
            let bounds = vals.iter().fold(None, |acc, x| match acc {
                None => Some((x.as_str(), x.as_str())),
                Some((min, max)) => Some((min.min(x.as_str()), max.max(x.as_str())))
            });
            match bounds {
                Some((min, max)) => ZoneMap {
                    min: ScalarValue::Utf8(min.to_string()),
                    max: ScalarValue::Utf8(max.to_string()),
                },
                None => ZoneMap {min: ScalarValue::Null, max: ScalarValue::Null}
            }
        }
    }
}

pub fn write_plain_column(col: &ColumnData, out: &mut impl Write) -> io::Result<u64> {
    
    let mut bytes_written: u64 = 0;
    match col {
        ColumnData::Int32(vals) => {
            
            for val in vals {
                out.write_all(&val.to_le_bytes())?;
                bytes_written += 4;
            }
        },
        ColumnData::Int64(vals) => {
            for val in vals {
                out.write_all(&val.to_le_bytes())?;
                bytes_written += 8;
            }
        },
        ColumnData::Float64(vals) => {
            for val in vals {
                out.write_all(&val.to_le_bytes())?;
                bytes_written += 8;
            }
        },
        ColumnData::Utf8(vals) => {
            for val in vals {
                let len_val = u32::try_from(val.len())
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "string exceeds u32 max"))?;
                out.write_all(&len_val.to_le_bytes())?;
                out.write_all(&val.as_bytes())?;
                bytes_written += 4 + val.len() as u64;
            }
        }   
    }

    Ok(bytes_written)
}

pub struct DbwizWriter<W: Write> {
    out: W,
    schemas: Vec<ColumnSchema>,
    row_group_size: u32,
    bytes_written: u64,
    total_rows: u64,
    row_groups: Vec<RowGroupMetadata>
}

impl<W: Write> DbwizWriter<W> {

    pub fn new(mut out: W, schemas: Vec<ColumnSchema>, row_group_size: u32) -> io::Result<Self> {
        
        if row_group_size == 0{
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "cannot create DBwizWriter with 0-row batches"))
        }
        if schemas.is_empty(){
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "cannot create DBwizWriter with 0 columns"))
        }

        let header = Header::new();
        header.write_to(&mut out)?;
        
        Ok(DbwizWriter {
            out,
            schemas, 
            row_group_size,
            bytes_written: 8,
            total_rows: 0,
            row_groups: Vec::new()
        })
    }

    pub fn finish(mut self) -> io::Result<W> {

        let footer_offset = self.bytes_written;

        let footer = Footer {
            total_rows: self.total_rows,
            row_group_size: self.row_group_size,
            schemas: self.schemas,
            row_groups: self.row_groups
        };

        let mut footer_buf = Vec::new();
        footer.write_to(&mut footer_buf)?;
        let footer_len = footer_buf.len() as u32;
        self.out.write_all(&footer_buf)?;
        

        let trailer = Trailer::new(footer_offset, footer_len);
        trailer.write_to(&mut self.out)?;

        self.out.flush()?;
        Ok(self.out)
    }

    pub fn write_row_group(&mut self, columns: &[ColumnData]) -> io::Result<()> {

        if columns.len() != self.schemas.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput, 
                "columns length doesn't match schema definition"
            ));
        }

        let num_rows = columns[0].len();
        if num_rows < 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput, 
                "must have at least 1 row in a column"
            ));
        }
        if num_rows > self.row_group_size as usize {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput, 
                "columns length can't be longer than the row group size"
            ));
        }

        let mut chunk_metas: Vec<ColumnChunkMetadata> = Vec::with_capacity(columns.len());
        for (col, schema) in columns.iter().zip(&self.schemas) {
            if col.len() != num_rows {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput, 
                    "column length mismatch"
                ));
            }
            if col.data_type() != schema.data_type {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput, 
                    "columns data types doesn't matchup schema definition"
                ));
            }
            let pad = ((64 - (self.bytes_written % 64)) % 64) as usize;
            if pad > 0 {
                const ZEROS: [u8; 64] = [0u8; 64];
                self.out.write_all(&ZEROS[..pad])?;
                self.bytes_written += pad as u64;
            }

            let offset = self.bytes_written;
            let zone_map = compute_zone_map(col);
            let byte_len = write_plain_column(col, &mut self.out)?;
            self.bytes_written += byte_len;

            chunk_metas.push(ColumnChunkMetadata{
                offset,
                byte_len,
                encoding: crate::format::Encoding::Plain,
                null_count: 0,
                zone_map,
            });
        }

        self.row_groups.push(RowGroupMetadata{
            num_rows: num_rows as u32,
            columns: chunk_metas,
        });

        self.total_rows += num_rows as u64;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{DataType, Header, ScalarValue, Trailer};
    use std::io::Cursor;

    #[test]
    fn test_write_and_inspect_row_groups() {
        let schemas = vec![
            ColumnSchema {
                name: "trip_id".to_string(),
                data_type: DataType::Int64,
                nullable: false,
            },
            ColumnSchema {
                name: "fare".to_string(),
                data_type: DataType::Float64,
                nullable: false,
            },
            ColumnSchema {
                name: "vendor".to_string(),
                data_type: DataType::Utf8,
                nullable: false,
            },
        ];

        let mut writer = DbwizWriter::new(Vec::new(), schemas, 4).unwrap();

        // Row group 0: full batch of 4 rows
        writer
            .write_row_group(&[
                ColumnData::Int64(vec![10, 20, 30, 40]),
                ColumnData::Float64(vec![12.5, 8.0, 42.25, 19.0]),
                ColumnData::Utf8(vec![
                    "CMT".into(),
                    "VTS".into(),
                    "CMT".into(),
                    "DDS".into(),
                ]),
            ])
            .unwrap();

        // Row group 1: partial batch of 2 rows
        writer
            .write_row_group(&[
                ColumnData::Int64(vec![50, 60]),
                ColumnData::Float64(vec![5.5, 99.0]),
                ColumnData::Utf8(vec!["VTS".into(), "CMT".into()]),
            ])
            .unwrap();

        let buf = writer.finish().unwrap();

        // 1. Validate 8-byte Header at byte 0
        let mut cursor = Cursor::new(&buf);
        let header = Header::read_from(&mut cursor).unwrap();
        assert_eq!(&header.magic_bytes, b"DBWIZ");

        // 2. Read 16-byte Trailer from the very end of the buffer
        let mut trailer_cursor = Cursor::new(&buf[buf.len() - 16..]);
        let trailer = Trailer::read_from(&mut trailer_cursor).unwrap();

        // 3. Jump to footer_offset and read Footer
        let mut footer_cursor = Cursor::new(&buf[trailer.footer_offset as usize..]);
        let footer = Footer::read_from(&mut footer_cursor).unwrap();

        assert_eq!(footer.total_rows, 6);
        assert_eq!(footer.row_groups.len(), 2);
        assert_eq!(footer.row_groups[0].num_rows, 4);
        assert_eq!(footer.row_groups[1].num_rows, 2);

        // 4. Verify every single column chunk starts on a 64-byte SIMD boundary
        for rg in &footer.row_groups {
            for col_meta in &rg.columns {
                assert_eq!(col_meta.offset % 64, 0, "chunk offset not 64-byte aligned!");
            }
        }

        // 5. Verify ZoneMap min/max on Row Group 0's `fare` column (column index 1)
        assert_eq!(
            footer.row_groups[0].columns[1].zone_map.min,
            ScalarValue::Float64(8.0)
        );
        assert_eq!(
            footer.row_groups[0].columns[1].zone_map.max,
            ScalarValue::Float64(42.25)
        );
    }
}