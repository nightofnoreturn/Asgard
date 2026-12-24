//! Authentication transform, checksum verification, and parallel decryption.

pub mod auth;
pub mod decrypt;

pub use auth::{decrypt_nonce, get_v2_key, key_from_string, md5_bytes, md5_hex};
pub use decrypt::{decrypt_file_parallel, extract_encrypted_to_folder, verify_file_single_pass};
