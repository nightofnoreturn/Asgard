//! Single-pass verification, parallel AES-128-ECB decryption, and streaming ZIP extraction.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use aes::Aes128;
use aes::cipher::{Array, BlockCipherDecrypt, KeyInit};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use crc32fast::Hasher as Crc32Hasher;
use md5::{Digest, Md5};
use rayon::prelude::*;

use crate::error::{AsgardError, Result};

const VERIFY_BUF_SIZE: usize = 1024 * 1024;
const DECRYPT_CHUNK_SIZE: usize = 4 * 1024 * 1024;
const PARALLEL_SUBCHUNK_SIZE: usize = 64 * 1024;
const ECB_STREAM_CACHE_SIZE: usize = 64 * 1024;

/// Verifies CRC32 and/or MD5 of `path` in a single sequential pass.
pub fn verify_file_single_pass<F>(
    path: &Path,
    expected_crc32: Option<u32>,
    expected_md5: Option<&str>,
    mut on_progress: F,
) -> Result<()>
where
    F: FnMut(u64, u64),
{
    if expected_crc32.is_none() && expected_md5.is_none() {
        return Ok(());
    }
    let file = File::open(path)?;
    let total_size = file.metadata()?.len();
    let mut reader = BufReader::with_capacity(VERIFY_BUF_SIZE, file);
    let mut crc_hasher = expected_crc32.map(|_| Crc32Hasher::new());
    let mut md5_hasher = expected_md5.map(|_| Md5::new());
    let mut buf = vec![0u8; VERIFY_BUF_SIZE];
    let mut processed = 0u64;

    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let slice = &buf[..n];
        if let Some(ref mut crc) = crc_hasher {
            crc.update(slice);
        }
        if let Some(ref mut md5) = md5_hasher {
            md5.update(slice);
        }
        processed += n as u64;
        on_progress(processed, total_size);
    }

    check_crc_and_md5(expected_crc32, crc_hasher, expected_md5, md5_hasher)
}

fn check_crc_and_md5(
    expected_crc32: Option<u32>,
    crc_hasher: Option<Crc32Hasher>,
    expected_md5: Option<&str>,
    md5_hasher: Option<Md5>,
) -> Result<()> {
    if let (Some(expected), Some(crc)) = (expected_crc32, crc_hasher) {
        let actual = crc.finalize();
        if actual != expected {
            return Err(AsgardError::ChecksumMismatch {
                kind: "CRC32",
                expected: format!("{expected:#010x}"),
                actual: format!("{actual:#010x}"),
            });
        }
    }
    if let (Some(expected_raw), Some(md5)) = (expected_md5, md5_hasher) {
        let digest = md5.finalize();
        let actual_hex = hex::encode(digest);
        let trimmed = expected_raw.trim();
        let matches = if trimmed.len() == 32 {
            actual_hex.eq_ignore_ascii_case(trimmed)
        } else {
            BASE64.encode(digest) == trimmed
        };
        if !matches {
            return Err(AsgardError::ChecksumMismatch {
                kind: "MD5",
                expected: trimmed.to_owned(),
                actual: actual_hex,
            });
        }
    }
    Ok(())
}

/// Decrypts an `.enc2` or `.enc4` firmware archive using parallel AES-128-ECB.
pub fn decrypt_file_parallel<F>(
    input_path: &Path,
    output_path: &Path,
    key: &[u8; 16],
    mut on_progress: F,
) -> Result<u64>
where
    F: FnMut(u64, u64),
{
    let in_file = File::open(input_path)?;
    let total_size = in_file.metadata()?.len();
    if total_size == 0 || total_size % 16 != 0 {
        return Err(AsgardError::Crypto(format!(
            "encrypted file size ({total_size} bytes) must be a non-zero multiple of 16 bytes"
        )));
    }

    let out_file = File::create(output_path)?;
    let mut reader = BufReader::with_capacity(DECRYPT_CHUNK_SIZE, in_file);
    let mut writer = BufWriter::with_capacity(DECRYPT_CHUNK_SIZE, out_file);
    let cipher = Aes128::new(&Array::from(*key));
    let mut buf = vec![0u8; DECRYPT_CHUNK_SIZE];
    let mut processed = 0u64;

    loop {
        let n = read_exact_or_eof(&mut reader, &mut buf)?;
        if n == 0 {
            break;
        }
        if n % 16 != 0 {
            return Err(AsgardError::Crypto(
                "unexpected non-aligned block during decryption".into(),
            ));
        }
        buf[..n]
            .par_chunks_mut(PARALLEL_SUBCHUNK_SIZE)
            .for_each(|subchunk| {
                for block_slice in subchunk.as_chunks_mut::<16>().0 {
                    let mut block = Array::from(*block_slice);
                    cipher.decrypt_block(&mut block);
                    block_slice.copy_from_slice(&block);
                }
            });
        writer.write_all(&buf[..n])?;
        processed += n as u64;
        on_progress(processed, total_size);
    }

    writer.flush()?;
    Ok(processed)
}

/// Random-access `Read + Seek` adapter decrypting AES-128-ECB blocks on demand.
pub struct Aes128EcbReadSeek<R: Read + Seek> {
    inner: R,
    cipher: Aes128,
    logical_len: u64,
    pos: u64,
    cache_start: u64,
    cache: Vec<u8>,
}

impl<R: Read + Seek> Aes128EcbReadSeek<R> {
    pub fn new(mut inner: R, key: &[u8; 16]) -> Result<Self> {
        let raw_len = inner.seek(SeekFrom::End(0))?;
        if raw_len == 0 || raw_len % 16 != 0 {
            return Err(AsgardError::Crypto(format!(
                "encrypted archive size ({raw_len} bytes) must be a non-zero multiple of 16 bytes"
            )));
        }
        let cipher = Aes128::new(&Array::from(*key));
        let logical_len = detect_zip_logical_len(&mut inner, &cipher, raw_len)?;
        inner.seek(SeekFrom::Start(0))?;
        Ok(Self {
            inner,
            cipher,
            logical_len,
            pos: 0,
            cache_start: u64::MAX,
            cache: Vec::new(),
        })
    }

    fn fill_cache_for(&mut self, offset: u64) -> io::Result<()> {
        let chunk_sz = ECB_STREAM_CACHE_SIZE as u64;
        let aligned_start = (offset / chunk_sz) * chunk_sz;
        let raw_total = self.inner.seek(SeekFrom::End(0))?;
        let to_read = chunk_sz.min(raw_total.saturating_sub(aligned_start)) as usize;
        if to_read == 0 {
            self.cache.clear();
            self.cache_start = aligned_start;
            return Ok(());
        }
        self.inner.seek(SeekFrom::Start(aligned_start))?;
        self.cache.resize(to_read, 0);
        let actual = read_exact_or_eof(&mut self.inner, &mut self.cache)?;
        self.cache.truncate(actual - (actual % 16));
        for block_slice in self.cache.as_chunks_mut::<16>().0 {
            let mut block = Array::from(*block_slice);
            self.cipher.decrypt_block(&mut block);
            block_slice.copy_from_slice(&block);
        }
        self.cache_start = aligned_start;
        Ok(())
    }
}

fn detect_zip_logical_len<R: Read + Seek>(
    inner: &mut R,
    cipher: &Aes128,
    raw_len: u64,
) -> Result<u64> {
    const EOCD_SIG: [u8; 4] = [0x50, 0x4B, 0x05, 0x06];
    let window_raw = raw_len.min(66 * 1024);
    let tail_start = (raw_len - window_raw) & !15;
    let tail_len = (raw_len - tail_start) as usize;
    if tail_len < 22 {
        return Ok(raw_len);
    }
    inner.seek(SeekFrom::Start(tail_start))?;
    let mut tail = vec![0u8; tail_len];
    let n = read_exact_or_eof(inner, &mut tail)?;
    tail.truncate(n - (n % 16));
    for block_slice in tail.as_chunks_mut::<16>().0 {
        let mut block = Array::from(*block_slice);
        cipher.decrypt_block(&mut block);
        block_slice.copy_from_slice(&block);
    }
    if tail.len() >= 22 {
        for i in (0..=tail.len() - 22).rev() {
            if tail[i..i + 4] == EOCD_SIG {
                let comment_len = u16::from_le_bytes([tail[i + 20], tail[i + 21]]) as usize;
                let end_in_tail = i + 22 + comment_len;
                if end_in_tail <= tail.len() && tail.len() - end_in_tail <= 16 {
                    return Ok(tail_start + end_in_tail as u64);
                }
            }
        }
    }
    Ok(raw_len)
}

impl<R: Read + Seek> Read for Aes128EcbReadSeek<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.pos >= self.logical_len {
            return Ok(0);
        }
        let max_avail = (self.logical_len - self.pos).min(out.len() as u64) as usize;
        let in_cache = self.cache_start <= self.pos
            && self.pos < self.cache_start.saturating_add(self.cache.len() as u64);
        if !in_cache {
            self.fill_cache_for(self.pos)?;
        }
        if self.pos >= self.cache_start.saturating_add(self.cache.len() as u64) {
            return Ok(0);
        }
        let start_idx = (self.pos - self.cache_start) as usize;
        let copy_len = max_avail.min(self.cache.len() - start_idx);
        out[..copy_len].copy_from_slice(&self.cache[start_idx..start_idx + copy_len]);
        self.pos += copy_len as u64;
        Ok(copy_len)
    }
}

impl<R: Read + Seek> Seek for Aes128EcbReadSeek<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let next = match pos {
            SeekFrom::Start(v) => v as i128,
            SeekFrom::Current(delta) => self.pos as i128 + i128::from(delta),
            SeekFrom::End(delta) => self.logical_len as i128 + i128::from(delta),
        };
        if next < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot seek before start of decrypted archive",
            ));
        }
        self.pos = next as u64;
        Ok(self.pos)
    }
}

/// Streams and extracts an encrypted `.enc4`/`.enc2` ZIP directly into `output_dir`.
pub fn extract_encrypted_to_folder<F>(
    input_path: &Path,
    output_dir: &Path,
    key: &[u8; 16],
    mut on_progress: F,
) -> Result<Vec<PathBuf>>
where
    F: FnMut(u64, u64),
{
    let stream = Aes128EcbReadSeek::new(File::open(input_path)?, key)?;
    let mut archive = zip::ZipArchive::new(stream)
        .map_err(|e| AsgardError::Crypto(format!("invalid encrypted firmware zip: {e}")))?;
    fs::create_dir_all(output_dir)?;

    let mut total_uncompressed = 0u64;
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i)
            && !entry.is_dir()
        {
            total_uncompressed = total_uncompressed.saturating_add(entry.size());
        }
    }

    let mut extracted = Vec::new();
    let mut extracted_bytes = 0u64;
    let mut buf = vec![0u8; DECRYPT_CHUNK_SIZE];
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AsgardError::Crypto(format!("zip entry error: {e}")))?;
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let target = output_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut writer = BufWriter::with_capacity(DECRYPT_CHUNK_SIZE, File::create(&target)?);
        loop {
            let n = entry.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
            extracted_bytes = extracted_bytes.saturating_add(n as u64);
            on_progress(extracted_bytes, total_uncompressed.max(extracted_bytes));
        }
        writer.flush()?;
        extracted.push(target);
    }
    on_progress(total_uncompressed, total_uncompressed);
    Ok(extracted)
}

fn read_exact_or_eof<R: Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = reader.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use aes::cipher::BlockCipherEncrypt;
    use tempfile::tempdir;

    use super::*;
    use crate::crypto::{key_from_string, md5_hex};

    #[test]
    fn parallel_decrypt_and_single_pass_verify_roundtrip() {
        let dir = tempdir().expect("tempdir");
        let enc_path = dir.path().join("test.zip.enc4");
        let dec_path = dir.path().join("test.zip");
        let key = key_from_string("test-v4-key");
        let cipher = Aes128::new(&Array::from(key));

        let plaintext: Vec<u8> = (0..(256 * 1024 + 32)).map(|i| (i % 251) as u8).collect();
        let mut ciphertext = plaintext.clone();
        for chunk in ciphertext.as_chunks_mut::<16>().0 {
            let mut block = Array::from(*chunk);
            cipher.encrypt_block(&mut block);
            chunk.copy_from_slice(&block);
        }
        fs::write(&enc_path, &ciphertext).expect("write enc");

        let crc = crc32fast::hash(&ciphertext);
        let md5 = md5_hex(&ciphertext).to_uppercase();
        verify_file_single_pass(&enc_path, Some(crc), Some(&md5), |_, _| {})
            .expect("single-pass verify");

        let written = decrypt_file_parallel(&enc_path, &dec_path, &key, |_, _| {}).expect("dec");
        assert_eq!(written, plaintext.len() as u64);
        assert_eq!(fs::read(&dec_path).expect("read dec"), plaintext);
    }

    #[test]
    fn streams_encrypted_zip_directly_to_folder() {
        use zip::write::SimpleFileOptions;

        let dir = tempdir().expect("tempdir");
        let enc_path = dir.path().join("fw.zip.enc4");
        let out_dir = dir.path().join("extracted");

        let mut zip_buf = io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut zip_buf);
            writer
                .start_file("AP_sample.tar.md5", SimpleFileOptions::default())
                .expect("start file");
            writer.write_all(b"sample-firmware-payload").expect("write");
            writer.finish().expect("finish");
        }
        let mut plain_zip = zip_buf.into_inner();
        let pad_len = 16 - (plain_zip.len() % 16);
        plain_zip.extend(std::iter::repeat_n(pad_len as u8, pad_len));

        let key = key_from_string("stream-extract-key");
        let cipher = Aes128::new(&Array::from(key));
        for chunk in plain_zip.as_chunks_mut::<16>().0 {
            let mut block = Array::from(*chunk);
            cipher.encrypt_block(&mut block);
            chunk.copy_from_slice(&block);
        }
        fs::write(&enc_path, &plain_zip).expect("write enc");

        let files =
            extract_encrypted_to_folder(&enc_path, &out_dir, &key, |_, _| {}).expect("extract");
        assert_eq!(files.len(), 1);
        assert_eq!(
            fs::read(out_dir.join("AP_sample.tar.md5")).expect("read"),
            b"sample-firmware-payload"
        );
    }
}
