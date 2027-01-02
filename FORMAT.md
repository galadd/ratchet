# Segment Storage Format (v1)

Physical byte format for the generic, file-backed segment store. This document
is the authority for on-disk layout; no Rust struct is written directly to disk.

## Conventions

- **Byte order:** little-endian for every multi-byte integer.
- **Coordinate system:** offsets are **absolute byte offsets from the start of
  the segment file**, including the header. A frame at offset 64 begins
  immediately after the header.
- **RecordId:** `{ segment_id: u32, offset: u64, length: u32 }`. `offset` points
  to the **first byte of the frame**; `length` is the **complete framed record
  length** (header + payload + checksum), not the payload length.
- **Integrity:** IEEE CRC32 (polynomial `0xEDB88320`, standard reflected
  initialization `0xFFFFFFFF` and final XOR), stored little-endian.
- **Opaque payloads:** the record layer treats payload bytes as opaque.

## Segment header (64 bytes)

| Offset | Size | Field | Meaning |
|---:|---:|---|---|
| 0 | 8 | magic | `SEG0V001` |
| 8 | 2 | version | `1` (only version 1 is supported) |
| 10 | 2 | header_len | `64` |
| 12 | 4 | flags | bit 0 = `SEALED`; all other bits zero |
| 16 | 4 | segment_id | monotonic, unique within a store directory |
| 20 | 8 | max_size | configured maximum file size in bytes, including header |
| 28 | 32 | reserved | zero-filled; ignored by v1 readers |
| 60 | 4 | header_crc32 | CRC32 of bytes `0..60` |

On open, validate magic, version, `header_len`, `segment_id`, CRC32, and
`max_size >= 64 + 14` before using the file.

## Record frame (14 + payload_len bytes)

| Offset | Size | Field | Meaning |
|---:|---:|---|---|
| 0 | 4 | magic | `REC0` |
| 4 | 2 | version | `1` |
| 6 | 4 | payload_len | length of payload in bytes, `<= 1_048_576` |
| 10 | payload_len | payload | opaque bytes |
| 10 + payload_len | 4 | crc32 | CRC32 of bytes `0..10` concatenated with payload |

- Minimum frame size: 14 bytes (empty payload).
- `MAX_PAYLOAD_LEN = 1 MiB` bounds allocations and keeps framed length in u32.
- Frames are packed back-to-back starting at offset 64 with no alignment gaps.

## Segment-size policy

- `max_size` is configured when a segment is created and persisted in its header.
- Usable capacity is `max_size - 64`.
- A frame with `payload_len` fits at `next_offset` iff
  `checked_add(next_offset, 14 + payload_len) <= max_size`.
- A frame larger than the usable capacity of an empty segment is rejected
  (`RecordTooLarge`); otherwise, when it does not fit in the active segment, the
  active segment is sealed and a new segment is created (rotation).
- All size calculations use checked arithmetic; overflow returns
  `IntegerOverflow`.

## Durability and recovery

Written down here when the write path and recovery stage are implemented. Stage 0
defines the format and checked arithmetic only; it makes no durability claims.
