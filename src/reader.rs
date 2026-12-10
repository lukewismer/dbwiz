use std::fs::File;
use std::io::{self, Cursor};
use std::path::Path;
use memmap2::Mmap;
use crate::format::{ColumnChunkMetadata, DataType, Footer, Header, Trailer};

#[derive(Debug, PartialEq)]
pub enum ColumnSlice<'a> {
    Int32(&'a [i32]),
    Int64(&'a [i64]),
    Float64(&'a [f64]),
    Utf8(Vec<&'a str>),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ScanStats {
    pub row_group_total: usize,
    pub row_groups_scanned: usize,
    pub row_groups_skipped: usize,
    pub rows_scanned: u64,
    pub bytes_touched: u64,
}

pub struct DbwizReader {
    mmap: Mmap,
    footer: Footer,
}

impl DbwizReader {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let file = File::open(path)?;

        let mmap = unsafe { Mmap::map(&file)? };

        if mmap.len() < 24 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "file too small to be a valid .dbwiz file",
            ));
        }

        Header::read_from(&mut Cursor::new(&mmap[0..8]))?;

        let trailer_start = mmap.len() - 16;
        let trailer = Trailer::read_from(&mut Cursor::new(&mmap[trailer_start..]))?;

        let footer_start = trailer.footer_offset as usize;
        let footer_end = footer_start
            .checked_add(trailer.footer_len as usize)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "footer offset overflow"))?;

        if footer_end > trailer_start {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "footer extends past trailer",
            ))
        }

        let footer = Footer::read_from(&mut Cursor::new(&mmap[footer_start..footer_end]))?;

        Ok(DbwizReader { mmap, footer })

    }

    pub fn read_column_chunk(&self, chunk: &ColumnChunkMetadata, data_type: DataType, num_rows: usize) -> io::Result<ColumnSlice<'_>> {
        
        let start = chunk.offset as usize;
        let end = start
            .checked_add(chunk.byte_len as usize)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "chunk offset overflow"))?;

        if end > self.mmap.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "column chunk extends past end of file",
            ));
        }

        let raw = &self.mmap[start..end];

        match data_type{
            DataType::Int32 => Ok(ColumnSlice::Int32(Self::cast_slice::<i32>(raw)?)),
            DataType::Int64 => Ok(ColumnSlice::Int64(Self::cast_slice::<i64>(raw)?)),
            DataType::Float64 => Ok(ColumnSlice::Float64(Self::cast_slice::<f64>(raw)?)),
            DataType::Utf8 => Ok(ColumnSlice::Utf8(Self::read_utf8_chunk(raw, num_rows)?)),
        }


    }

    pub fn scan(&self, projected_cols: &[usize], predicates: &[Predicate]) -> io::Result<(Vec<Vec<ColumnSlice<'_>>>, ScanStats)> {
        
    }

    fn cast_slice<T: Copy>(bytes: &[u8]) -> io::Result<&[T]> {
        let elem_size = std::mem::size_of::<T>();
        let align = std::mem::align_of::<T>();

        if bytes.len() % elem_size != 0 || (bytes.as_ptr() as usize) % align != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unaligned or truncated column chunk",
            ));
        }

        // SAFETY: Alignment, element-size divisibility, and lifetime tied to `bytes` are verified above.
        let slice = unsafe {
            std::slice::from_raw_parts(bytes.as_ptr() as *const T, bytes.len() / elem_size)
        };
        
        Ok(slice)
    }

    fn read_utf8_chunk<'a>(bytes: &'a [u8], num_rows: usize) -> io::Result<Vec<&'a str>> {

        let mut pos = 0usize;
        let mut out = Vec::with_capacity(num_rows);

        for _ in 0..num_rows {
            if pos + 4 > bytes.len() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "truncated file reading our len",
                ));
            }

            let len = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;

            if pos + len > bytes.len() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "truncated file reading our bytes",
                ));
            }

            let s = std::str::from_utf8(&bytes[pos..pos + len])
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            out.push(s);
            pos+= len;
        }

        Ok(out)
    }
}
