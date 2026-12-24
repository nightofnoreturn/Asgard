//! Nonce authentication transform and MD5 key derivation helpers.

use md5::{Digest, Md5};

use crate::error::{AsgardError, Result};

const AUTH_PARAM: &[u8] = include_bytes!("../../assets/auth_param.dat");
const SHIFT_INDICES: [usize; 16] = [0, 5, 10, 15, 4, 9, 14, 3, 8, 13, 2, 7, 12, 1, 6, 11];
const HEADER_LEN: usize = 56;
const FINAL_SRC_START: usize = 288;

#[derive(Debug, Clone, Copy)]
struct AuthHeader {
    block1_size: usize,
    block2_size: usize,
    block3_size: usize,
}

fn parse_auth_header(data: &[u8]) -> Result<AuthHeader> {
    if data.len() < HEADER_LEN {
        return Err(AsgardError::Crypto(
            "auth_param.dat header truncated".into(),
        ));
    }
    let read_i32 = |idx: usize| -> Result<usize> {
        let start = idx * 4;
        let bytes: [u8; 4] = data[start..start + 4]
            .try_into()
            .map_err(|_| AsgardError::Crypto("invalid header slice".into()))?;
        usize::try_from(i32::from_le_bytes(bytes))
            .map_err(|_| AsgardError::Crypto("negative header size in auth_param.dat".into()))
    };
    Ok(AuthHeader {
        block1_size: read_i32(3)?,
        block2_size: read_i32(5)?,
        block3_size: read_i32(11)?,
    })
}

fn stream_slice(stream: &[u8], pos: usize, len: usize) -> Result<&[u8]> {
    stream.get(pos..pos + len).ok_or_else(|| {
        AsgardError::Crypto(format!(
            "auth_param.dat out-of-bounds slice at {pos}..{}",
            pos + len
        ))
    })
}

fn eval_round(
    stream: &[u8],
    header: AuthHeader,
    temp_block: &mut [usize; 320],
    v15: &mut [usize; 64],
    round: usize,
) -> Result<()> {
    let src_start = round * 32;
    let next_src_start = (round + 1) * 32;
    let blk_id_base = round * 16;
    let src_mid = src_start + 16;
    let base_final = header.block1_size;

    for idx in 0..16 {
        temp_block[src_mid + idx] = temp_block[src_start + SHIFT_INDICES[idx]];
    }

    for i in 0..4 {
        let i4 = i << 2;
        let i16 = i << 4;
        let blk_id_row = blk_id_base + i4;
        let base_tbl =
            base_final + header.block2_size + header.block3_size + (6144 * (i + (round << 2)));

        for k in 0..4 {
            let idx_val = temp_block[src_mid + i4 + k];
            let blk_id = blk_id_row + k;
            let src16 = stream_slice(stream, (blk_id << 12) + (idx_val << 4), 16)?;
            let sel_offset = base_final + header.block2_size + (blk_id << 5);
            let selector = stream_slice(stream, sel_offset, 32)?;
            let out_start = i16 + (k << 2);

            for out_idx in 0..4 {
                let mut acc = 0usize;
                let sel_base = out_idx << 3;
                for bit_idx in 0..8 {
                    let sel_byte = selector[sel_base + bit_idx] as usize;
                    let src_idx = (sel_byte >> 3) & 0x1F;
                    let bit_pos = 7 - (sel_byte & 0x7);
                    let src_byte = if src_idx < 16 {
                        src16[src_idx] as usize
                    } else {
                        0
                    };
                    acc |= ((src_byte >> bit_pos) & 1) << (7 - bit_idx);
                }
                v15[out_start + out_idx] = acc & 0xFF;
            }
        }

        for k2 in 0..4 {
            let tbl = stream_slice(stream, base_tbl + 1536 * k2, 1536)?;
            let (a1, a2, a3, a4) = (
                v15[i16 + k2],
                v15[i16 + k2 + 4],
                v15[i16 + k2 + 8],
                v15[i16 + k2 + 12],
            );
            let mix = |x: usize, y: usize, lo_off: usize, hi_off: usize| -> usize {
                let hi = ((x & 0xF0) | (y >> 4)) & 0xFF;
                let lo = (((x & 0x0F) << 4) | (y & 0x0F)) & 0xFF;
                ((16 * (tbl[hi_off + hi] as usize)) ^ (tbl[lo_off + lo] as usize)) & 0xFF
            };
            let v6 = mix(a1, a2, 256, 0);
            let v7 = mix(a3, a4, 768, 512);
            temp_block[next_src_start + i4 + k2] = mix(v6, v7, 1280, 1024);
        }
    }
    Ok(())
}

/// Evaluates the table-driven block transform (`auth_param.dat`) on a 16-byte nonce block.
pub fn authenticate_block(in_block: &[u8; 16]) -> Result<[u8; 16]> {
    let header = parse_auth_header(AUTH_PARAM)?;
    let stream = AUTH_PARAM
        .get(HEADER_LEN..)
        .ok_or_else(|| AsgardError::Crypto("auth_param.dat missing payload".into()))?;

    let mut temp_block = [0usize; 320];
    for (dst, &src) in temp_block[..16].iter_mut().zip(in_block.iter()) {
        *dst = src as usize;
    }

    let mut v15 = [0usize; 64];
    for round in 0..9 {
        eval_round(stream, header, &mut temp_block, &mut v15, round)?;
    }

    let mut out_block = [0u8; 16];
    let base_final = header.block1_size;
    for (idx, out) in out_block.iter_mut().enumerate() {
        let pos = base_final + (idx << 8) + temp_block[SHIFT_INDICES[idx] + FINAL_SRC_START];
        *out = *stream.get(pos).ok_or_else(|| {
            AsgardError::Crypto(format!("auth_param.dat out-of-bounds read at {pos}"))
        })?;
    }
    Ok(out_block)
}

/// Signs a nonce string (zero-padded with ASCII `'0'` to 16 bytes) and returns lowercase hex.
pub fn decrypt_nonce(nonce: &str) -> Result<String> {
    let mut block = [b'0'; 16];
    let bytes = nonce.as_bytes();
    let copy_len = bytes.len().min(16);
    block[..copy_len].copy_from_slice(&bytes[..copy_len]);
    Ok(hex::encode(authenticate_block(&block)?))
}

/// Computes an MD5 digest as a raw 16-byte key.
pub fn md5_bytes(input: &[u8]) -> [u8; 16] {
    let digest = Md5::digest(input);
    let mut out = [0u8; 16];
    out.copy_from_slice(digest.as_ref());
    out
}

/// Computes a lowercase hexadecimal MD5 digest.
pub fn md5_hex(input: &[u8]) -> String {
    hex::encode(Md5::digest(input))
}

/// Derives the `.enc2` AES-128 decryption key from `(fw, model, region)`.
pub fn get_v2_key(fw: &str, model: &str, region: &str) -> ([u8; 16], String) {
    let raw = format!("{region}:{model}:{fw}");
    (md5_bytes(raw.as_bytes()), raw)
}

/// Derives a 16-byte AES-128 key from a raw decryption key string.
pub fn key_from_string(raw_key: &str) -> [u8; 16] {
    md5_bytes(raw_key.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_param_transform_is_deterministic() {
        let block = *b"0123456789abcdef";
        let sig1 = authenticate_block(&block).expect("transform succeeds");
        let sig2 = authenticate_block(&block).expect("deterministic");
        assert_eq!(sig1, sig2);
        assert_ne!(sig1, [0u8; 16]);
        assert_eq!(decrypt_nonce("short").expect("padded nonce").len(), 32);
    }

    #[test]
    fn v2_key_matches_md5_format() {
        let (key, raw) = get_v2_key("A/B/C/D", "SM-G998B", "XID");
        assert_eq!(raw, "XID:SM-G998B:A/B/C/D");
        assert_eq!(hex::encode(key), md5_hex(b"XID:SM-G998B:A/B/C/D"));
        assert_eq!(key_from_string(&raw), key);
    }
}
