//! Firmware catalog metadata, CSC region lookup, and TAC/IMEI helpers.

pub mod csc;
pub mod tac;

use serde::{Deserialize, Serialize};

pub use csc::{CscDb, CscItem, country_name};
pub use tac::ImeiDb;

/// Metadata for a firmware binary returned by the FUS `BINARY_INFORM` endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BinaryFileInfo {
    pub path: String,
    pub file_name: String,
    pub size: u64,
    pub crc32: Option<u32>,
    /// Pair of `(md5_key_bytes, raw_key_string)` for `.enc4` packages.
    pub v4_key: Option<([u8; 16], String)>,
    pub fw_ver: Option<String>,
    pub model_type: Option<String>,
    pub logic_val: String,
}
