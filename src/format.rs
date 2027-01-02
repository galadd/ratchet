//! Explicit, versioned on-disk format constants and checked size arithmetic.
//!
//! No Rust struct layout is ever written to disk. See FORMAT.md for the
//! authoritative byte-level specification.

use std::sync::OnceLock;

use crate::error::{Result, StorageError};

pub const FORMAT_VERSION: u16 = 1;

/// Fixed-size segment header: 64 bytes.
pub const HEADER_SIZE: usize = 64;
pub const HEADER_CRC_OFFSET: usize = 60;
pub const SEGMENT_MAGIC: [u8; 8] = *b"SEG0V001";
pub const FLAG_SEALED: u32 = 1 << 0;

/// Record frame: 4B tag + 2B version + 4B payload length + payload + 4B CRC32.
pub const RECORD_MAGIC: [u8; 4] = *b"REC0";
pub const FRAME_HEADER_SIZE: usize = 10;
pub const FRAME_CHECKSUM_SIZE: usize = 4;
pub const FRAME_OVERHEAD: usize = FRAME_HEADER_SIZE + FRAME_CHECKSUM_SIZE; // 14

/// Upper bound on one payload, to bound allocations and keep framed length in u32.
pub const MAX_PAYLOAD_LEN: u32 = 1 << 20; // 1 MiB

fn crc32_table() -> &'static [u32; 256] {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (i, entry) in table.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *entry = c;
        }
        table
    })
}

/// IEEE CRC32 (reflected polynomial 0xEDB88320), initializing with 0xFFFFFFFF
/// and XORing the result with 0xFFFFFFFF.
pub fn crc32(data: &[u8]) -> u32 {
    let table = crc32_table();
    let mut crc = !0u32;
    for &byte in data {
        crc = table[((crc ^ u32::from(byte)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Total framed record length for a payload of `payload_len` bytes.
/// Returns `RecordTooLarge` if the payload exceeds the format limit.
pub fn framed_len(payload_len: u32) -> Result<u32> {
    if payload_len > MAX_PAYLOAD_LEN {
        return Err(StorageError::RecordTooLarge);
    }
    let overhead = u32::try_from(FRAME_OVERHEAD).map_err(|_| StorageError::IntegerOverflow)?;
    payload_len
        .checked_add(overhead)
        .ok_or(StorageError::IntegerOverflow)
}

/// Absolute file offset immediately after a frame starting at `offset`.
/// Uses u64 arithmetic throughout; `offset` must be >= `HEADER_SIZE`.
pub fn checked_next_offset(offset: u64, payload_len: u32) -> Result<u64> {
    if offset < HEADER_SIZE as u64 {
        return Err(StorageError::InvalidRecordId);
    }
    let frame_len = u64::from(framed_len(payload_len)?);
    offset
        .checked_add(frame_len)
        .ok_or(StorageError::IntegerOverflow)
}

/// Whether a frame with `payload_len` fits starting at `next_offset` within
/// `max_segment_size` (which includes the segment header).
pub fn frame_fits(next_offset: u64, payload_len: u32, max_segment_size: u64) -> Result<bool> {
    if next_offset < HEADER_SIZE as u64 {
        return Err(StorageError::InvalidRecordId);
    }
    if max_segment_size < HEADER_SIZE as u64 {
        return Err(StorageError::InvalidSegmentHeader);
    }
    let end = checked_next_offset(next_offset, payload_len)?;
    Ok(end <= max_segment_size)
}
