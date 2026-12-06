
#[derive(Debug, Clone, PartialEq)]
pub enum DataType {
    Int32,
    Int64,
    Float64,
    Utf8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Encoding {
    Plain,
    Rle,
    BitPacked,
    Dictionary,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScalarValue {
    Null,
    Int32(i32),
    Int64(i64),
    Float64(f64),
    Utf8(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnSchema {
    name: String,
    data_type: DataType,
    nullable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ZoneMap {
    min: ScalarValue,
    max: ScalarValue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnChunkMetadata {
    offset: u64,
    byte_len: u64,
    encoding: Encoding,
    null_count: u32,
    zone_map: ZoneMap
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowGroupMetadata {
    num_rows: u32,
    columns: Vec<ColumnChunkMetadata>,
}

#[derive(Debug, Clone, PartialEq)]
struct Header {
    magic_bytes: [u8; 5],
    version: u8,
    row_group_count: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trailer {
    footer_offset: u64,
    footer_len: u32,
    magic_bytes: [u8; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Footer {
    total_rows: u64,
    row_group_size: u32,
    schemas: Vec<ColumnSchema>,
    row_groups: Vec<RowGroupMetadata>,
}