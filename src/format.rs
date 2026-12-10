use std::io::{self, Read, Write};
use std::cmp::Ordering;

pub const HEADER_MAGIC_BYTES: &[u8; 5] = b"DBWIZ";
pub const TRAILER_MAGIC_BYTES: &[u8; 4] = b"DBWZ";
pub const FORMAT_VERSION: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataType {
    Int32,
    Int64,
    Float64,
    Utf8,
}

impl DataType {

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        let tag: u8 = match self {
            DataType::Int32 => 0x01,
            DataType::Int64 => 0x02,
            DataType::Float64 => 0x03,
            DataType::Utf8 => 0x04,
        };
        out.write_all(&[tag])
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        let mut buf = [0u8; 1];
        input.read_exact(&mut buf)?;

        match buf[0] {
            0x01 => Ok(DataType::Int32),
            0x02 => Ok(DataType::Int64),
            0x03 => Ok(DataType::Float64),
            0x04 => Ok(DataType::Utf8),
            bad => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unkown DataType tag: {bad:#x}"),
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Plain,
    Rle,
    BitPacked,
    Dictionary,
}

impl Encoding {
    
    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        let tag: u8 = match self {
            Encoding::Plain => 0x01,
            Encoding::Rle => 0x02,
            Encoding::BitPacked => 0x03,
            Encoding::Dictionary => 0x04,
        };
        out.write_all(&[tag])
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        let mut buf = [0u8; 1];
        input.read_exact(&mut buf)?;

        match buf[0] {
            0x01 => Ok(Encoding::Plain),
            0x02 => Ok(Encoding::Rle),
            0x03 => Ok(Encoding::BitPacked),
            0x04 => Ok(Encoding::Dictionary),
            bad => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unkown Encoding tag: {bad:#x}"),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScalarValue {
    Null,
    Int32(i32),
    Int64(i64),
    Float64(f64),
    Utf8(String),
}

impl ScalarValue {
    
    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        match self {
            ScalarValue::Null => out.write_all(&[0x01]),
            ScalarValue::Int32(v) => {
                out.write_all(&[0x02])?;
                out.write_all(&v.to_le_bytes())
            }
            ScalarValue::Int64(v) => {
                out.write_all(&[0x03])?;
                out.write_all(&v.to_le_bytes())
            }
            ScalarValue::Float64(v) => {
                out.write_all(&[0x04])?;
                out.write_all(&v.to_le_bytes())
            }
            ScalarValue::Utf8(s) => {
                out.write_all(&[0x05])?;
                let len = u16::try_from(s.len())
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "string too long"))?;
                out.write_all(&len.to_le_bytes())?;
                out.write_all(s.as_bytes())
            }
        }
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        let mut tag = [0u8; 1];
        input.read_exact(&mut tag)?;

        match tag[0] {
            0x01 => Ok(ScalarValue::Null),
            0x02 => {
                let mut buf = [0u8; 4];
                input.read_exact(&mut buf)?;
                Ok(ScalarValue::Int32(i32::from_le_bytes(buf)))
            }
            0x03 => {
                let mut buf = [0u8; 8];
                input.read_exact(&mut buf)?;
                Ok(ScalarValue::Int64(i64::from_le_bytes(buf)))
            }
            0x04 => {
                let mut buf = [0u8; 8];
                input.read_exact(&mut buf)?;
                Ok(ScalarValue::Float64(f64::from_le_bytes(buf)))
            }
            0x05 => {
                let mut len_buf = [0u8; 2];
                input.read_exact(&mut len_buf)?;
                let len = u16::from_le_bytes(len_buf) as usize;

                let mut str_buf = vec![0u8; len];
                input.read_exact(&mut str_buf)?;
                let s = String::from_utf8(str_buf)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                Ok(ScalarValue::Utf8(s))
            }
            bad => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unkown ScalarValue tag: {bad:#x}"),
            )),
        }
    }
}

impl PartialOrd for ScalarValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (ScalarValue::Int32(a), ScalarValue::Int32(b)) => a.partial_cmp(b),
            (ScalarValue::Int64(a), ScalarValue::Int64(b)) => a.partial_cmp(b),
            (ScalarValue::Float64(a), ScalarValue::Float64(b)) => a.partial_cmp(b),
            (ScalarValue::Utf8(a), ScalarValue::Utf8(b)) => a.partial_cmp(b),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnSchema {
    pub name: String,
    pub data_type: DataType,
    pub nullable: bool,
}

impl ColumnSchema {

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        let name_len = u16::try_from(self.name.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "column name too long"))?;
        out.write_all(&name_len.to_le_bytes())?;
        out.write_all(self.name.as_bytes())?;

        self.data_type.write_to(out)?;

        let nullable_byte: u8 = if self.nullable { 1 } else { 0 };
        out.write_all(&[nullable_byte])
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        
        let mut len_buf = [0u8; 2];
        input.read_exact(&mut len_buf)?;
        let name_len = u16::from_le_bytes(len_buf) as usize;

        let mut name_bytes = vec![0u8; name_len];
        input.read_exact(&mut name_bytes)?;
        let name = String::from_utf8(name_bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "column name too long"))?;

        let data_type = DataType::read_from(input)?;

        let mut null_buf = [0u8; 1];
        input.read_exact(&mut null_buf)?;
        let nullable = null_buf[0] != 0;

        Ok(ColumnSchema {
            name,
            data_type,
            nullable,
        })
    }
}

pub enum Predicate {
    Eq(usize, ScalarValue),
    Gt(usize, ScalarValue),
    Ge(usize, ScalarValue),
    Lt(usize, ScalarValue),
    Le(usize, ScalarValue),
    Between(usize, ScalarValue, ScalarValue),
}


#[derive(Debug, Clone, PartialEq)]
pub struct ZoneMap {
    pub min: ScalarValue,
    pub max: ScalarValue,
}

impl ZoneMap {

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        
        self.min.write_to(out)?;
        self.max.write_to(out)?;

        Ok(())
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        let min = ScalarValue::read_from(input)?;
        let max = ScalarValue::read_from(input)?;

        Ok(ZoneMap {
            min,
            max
        })
    }

    pub fn might_match(&self, pred: &Predicate) -> bool {
        // If min or max is Null, no non-null predicate can match
        if matches!(self.min, ScalarValue::Null) || matches!(self.max, ScalarValue::Null) {
            return false;
        };

        match pred {
            Predicate::Eq(_, val) => {
                matches!(self.min.partial_cmp(val), Some(Ordering::Less | Ordering::Equal))
                    && matches!(self.max.partial_cmp(val), Some(Ordering::Greater | Ordering::Equal))
            }
            Predicate::Gt(_, val) => {
                matches!(self.max.partial_cmp(val), Some(Ordering::Greater))
            }
            Predicate::Ge(_, val) => {
                matches!(self.max.partial_cmp(val), Some(Ordering::Greater | Ordering::Equal))
            }
            Predicate::Lt(_, val) => {
                matches!(self.min.partial_cmp(val), Some(Ordering::Less))
            }
            Predicate::Le(_, val) => {
                matches!(self.min.partial_cmp(val), Some(Ordering::Less | Ordering::Equal))
            }
            Predicate::Between(_, low, high) => {
                matches!(self.max.partial_cmp(low), Some(Ordering::Greater | Ordering::Equal))
                    && matches!(self.min.partial_cmp(high), Some(Ordering::Less | Ordering::Equal))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnChunkMetadata {
    pub offset: u64,
    pub byte_len: u64,
    pub encoding: Encoding,
    pub null_count: u32,
    pub zone_map: ZoneMap
}

impl ColumnChunkMetadata {

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {

        out.write_all(&self.offset.to_le_bytes())?;
        out.write_all(&self.byte_len.to_le_bytes())?;
        self.encoding.write_to(out)?;
        out.write_all(&self.null_count.to_le_bytes())?;
        self.zone_map.write_to(out)?;

        Ok(())
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        
        let mut buf8 = [0u8; 8];
        let mut buf4 = [0u8; 4];

        input.read_exact(&mut buf8)?;
        let offset = u64::from_le_bytes(buf8);

        input.read_exact(&mut buf8)?;
        let byte_len = u64::from_le_bytes(buf8);

        let encoding = Encoding::read_from(input)?;

        input.read_exact(&mut buf4)?;
        let null_count = u32::from_le_bytes(buf4);

        let zone_map = ZoneMap::read_from(input)?;

        Ok(ColumnChunkMetadata {
            offset,
            byte_len,
            encoding,
            null_count,
            zone_map,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowGroupMetadata {
    pub num_rows: u32,
    pub columns: Vec<ColumnChunkMetadata>,
}

impl RowGroupMetadata {

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {

        out.write_all(&self.num_rows.to_le_bytes())?;
        
        let num_cols = u16::try_from(self.columns.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many columns"))?;
        out.write_all(&num_cols.to_le_bytes())?;

        for column in &self.columns {
            column.write_to(out)?;
        }

        Ok(())
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        let mut buf4 = [0u8; 4];
        input.read_exact(&mut buf4)?;
        let num_rows = u32::from_le_bytes(buf4);

        let mut buf2 = [0u8; 2];
        input.read_exact(&mut buf2)?;
        let num_cols = u16::from_le_bytes(buf2) as usize;

        let mut columns = Vec::with_capacity(num_cols);
        for _ in 0..num_cols {
            columns.push(ColumnChunkMetadata::read_from(input)?);
        }

        Ok(RowGroupMetadata { num_rows, columns })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub magic_bytes: [u8; 5],
    pub version: u8,
    pub reserved: [u8; 2],
}

impl Header {

    pub fn new() -> Self {
        Header {
            magic_bytes: *HEADER_MAGIC_BYTES,
            version: FORMAT_VERSION,
            reserved: [0u8; 2],
        }
    }

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        out.write_all(&self.magic_bytes)?;
        out.write_all(&[self.version])?;
        out.write_all(&self.reserved)?;

        Ok(())
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        let mut magic_bytes = [0u8; 5];
        input.read_exact(&mut magic_bytes)?;

        if &magic_bytes != HEADER_MAGIC_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid DBWIZ header magic bytes",
            ))
        }

        let mut version_buf = [0u8; 1];
        input.read_exact(&mut version_buf)?;
        let version = version_buf[0];

        let mut reserved = [0u8; 2];
        input.read_exact(&mut reserved)?;

        Ok(Header {
            magic_bytes,
            version,
            reserved,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trailer {
    pub footer_offset: u64,
    pub footer_len: u32,
    pub magic_bytes: [u8; 4],
}

impl Trailer {

    pub fn new(footer_offset: u64, footer_len: u32) -> Self {
        Trailer {
            footer_offset,
            footer_len,
            magic_bytes: *TRAILER_MAGIC_BYTES,
        }
    }

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        out.write_all(&self.footer_offset.to_le_bytes())?;
        out.write_all(&self.footer_len.to_le_bytes())?;
        out.write_all(&self.magic_bytes)?;

        Ok(())
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        
        let mut offset_buf = [0u8; 8];
        input.read_exact(&mut offset_buf)?;
        let footer_offset = u64::from_le_bytes(offset_buf);

        let mut len_buf = [0u8; 4];
        input.read_exact(&mut len_buf)?;
        let footer_len = u32::from_le_bytes(len_buf);

        let mut magic_bytes = [0u8; 4];
        input.read_exact(&mut magic_bytes)?;

        if &magic_bytes != TRAILER_MAGIC_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid DBWZ trailer magic bytes",
            ))
        }

        Ok(Trailer {
            footer_offset,
            footer_len,
            magic_bytes,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Footer {
    pub total_rows: u64,
    pub row_group_size: u32,
    pub schemas: Vec<ColumnSchema>,
    pub row_groups: Vec<RowGroupMetadata>,
}

impl Footer {

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {

        out.write_all(&self.total_rows.to_le_bytes())?;
        out.write_all(&self.row_group_size.to_le_bytes())?;
        
        let num_cols = u16::try_from(self.schemas.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many columns"))?;
        out.write_all(&num_cols.to_le_bytes())?;
        for schema in &self.schemas {
            schema.write_to(out)?;
        }

        let num_rgs = self.row_groups.len() as u64;
        out.write_all(&num_rgs.to_le_bytes())?;
        for rg in &self.row_groups {
            rg.write_to(out)?;
        }

        Ok(())
    }

    pub fn read_from(input: &mut impl Read) -> io::Result<Self> {
        let mut buf8 = [0u8; 8];
        let mut buf4 = [0u8; 4];
        let mut buf2 = [0u8; 2];

        input.read_exact(&mut buf8)?;
        let total_rows = u64::from_le_bytes(buf8);

        input.read_exact(&mut buf4)?;
        let row_group_size = u32::from_le_bytes(buf4);

        input.read_exact(&mut buf2)?;
        let num_cols = u16::from_le_bytes(buf2) as usize;
        let mut schemas = Vec::with_capacity(num_cols);
        for _ in 0..num_cols {
            schemas.push(ColumnSchema::read_from(input)?);
        }

        input.read_exact(&mut buf8)?;
        let num_rgs = u64::from_le_bytes(buf8) as usize;
        let mut row_groups = Vec::with_capacity(num_rgs);
        for _ in 0..num_rgs {
            row_groups.push(RowGroupMetadata::read_from(input)?);
        }

        Ok(Footer {
            total_rows,
            row_group_size,
            schemas,
            row_groups,
        })
    } 
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_format_round_trip() {
        let header = Header::new();
        let footer = Footer {
            total_rows: 8192,
            row_group_size: 8192,
            schemas: vec![
                ColumnSchema {
                    name: "fare_amount".to_string(),
                    data_type: DataType::Float64,
                    nullable: false,
                },
            ],
            row_groups: vec![RowGroupMetadata {
                num_rows: 8192,
                columns: vec![ColumnChunkMetadata {
                    offset: 64,
                    byte_len: 65536,
                    encoding: Encoding::Plain,
                    null_count: 0,
                    zone_map: ZoneMap {
                        min: ScalarValue::Float64(4.50),
                        max: ScalarValue::Float64(65.00),
                    },
                }],
            }],
        };

        // Assert: Header equals 8 bytes.
        let mut buf = Vec::new();
        header.write_to(&mut buf).unwrap();
        assert_eq!(buf.len(), 8);

        let footer_offset = buf.len() as u64;
        footer.write_to(&mut buf).unwrap();
        let footer_len = (buf.len() as u64 - footer_offset) as u32;

        // Assert: Trailer is 16 bytes long.
        let trailer = Trailer::new(footer_offset, footer_len);
        trailer.write_to(&mut buf).unwrap();
        assert_eq!(buf.len() as u64, footer_offset + footer_len as u64 + 16);

        // Assert: Read back from cursor and make sure header, footer, and trailer are as expected.
        let mut cursor = Cursor::new(&buf);
        assert_eq!(Header::read_from(&mut cursor).unwrap(), header);
        assert_eq!(Footer::read_from(&mut cursor).unwrap(), footer);
        assert_eq!(Trailer::read_from(&mut cursor).unwrap(), trailer);
    }
}