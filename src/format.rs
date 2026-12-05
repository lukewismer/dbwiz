

#[derive(Debug, Clone)]
pub struct ColumnMetadata {
    pub min_value: i32,
    pub max_value: i32
}

#[derive(Debug)]
pub struct RowGroupMetadata {
    pub byte_offset: u64,
    pub row_count: u32,
    pub columns: Vec<ColumnMetadata>
}

#[derive(Debug)]
pub struct Footer {
    pub row_groups: Vec<RowGroupMetadata>
}

pub const MAGIC_BYTES: &str = "DBWIZ";

#[derive(Debug)]
pub struct Header {
    magic_bytes: MAGIC_BYTES,
    version: u8,
    row_group_count: u32
}

#[derive(Debug)]
pub struct RowGroupView<'a> {
    pub columns: Vec<ColumnChunkView<'a>>,
}

#[derive(Debug)]
pub struct ColumnChunkView<'a> {
    pub compression_type: u8,
    pub uncompressed_rows: u32,

    pub bytes: &'a [u8]
}

#[derive(Debug, Clone)]
pub struct ColumMetaData {
    pub min_value: i32,
    pub max_value: i32
}