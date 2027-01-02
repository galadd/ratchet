use ratchet::error::StorageError;
use ratchet::format::{
    FLAG_SEALED, FORMAT_VERSION, FRAME_CHECKSUM_SIZE, FRAME_HEADER_SIZE, FRAME_OVERHEAD,
    HEADER_CRC_OFFSET, HEADER_SIZE, MAX_PAYLOAD_LEN, RECORD_MAGIC, SEGMENT_MAGIC,
    checked_next_offset, frame_fits, framed_len,
};

#[test]
fn format_constants_are_fixed_and_consistent() {
    assert_eq!(SEGMENT_MAGIC, *b"SEG0V001");
    assert_eq!(RECORD_MAGIC, *b"REC0");
    assert_eq!(FORMAT_VERSION, 1);
    assert_eq!(HEADER_SIZE, 64);
    assert_eq!(HEADER_CRC_OFFSET, 60);
    assert_eq!(FRAME_HEADER_SIZE, 10);
    assert_eq!(FRAME_CHECKSUM_SIZE, 4);
    assert_eq!(FRAME_OVERHEAD, 14);
    assert_eq!(MAX_PAYLOAD_LEN, 1 << 20);
    assert_eq!(FLAG_SEALED, 1);
}

#[test]
fn framed_len_is_checked() {
    assert_eq!(framed_len(0).unwrap(), 14);
    assert_eq!(framed_len(121).unwrap(), 135);
    assert_eq!(framed_len(MAX_PAYLOAD_LEN).unwrap(), MAX_PAYLOAD_LEN + 14);
    assert!(matches!(
        framed_len(MAX_PAYLOAD_LEN + 1),
        Err(StorageError::RecordTooLarge)
    ));
    assert!(matches!(
        framed_len(u32::MAX),
        Err(StorageError::RecordTooLarge)
    ));
}

#[test]
fn checked_next_offset_bounds_and_overflow() {
    assert_eq!(checked_next_offset(64, 0).unwrap(), 78);
    assert_eq!(checked_next_offset(64, 121).unwrap(), 199);
    assert!(matches!(
        checked_next_offset(63, 0),
        Err(StorageError::InvalidRecordId)
    ));
    assert!(matches!(
        checked_next_offset(0, 10),
        Err(StorageError::InvalidRecordId)
    ));
    assert!(matches!(
        checked_next_offset(u64::MAX - 5, 0),
        Err(StorageError::IntegerOverflow)
    ));
    assert!(matches!(
        checked_next_offset(64, MAX_PAYLOAD_LEN + 1),
        Err(StorageError::RecordTooLarge)
    ));
}

#[test]
fn frame_fits_respects_capacity_and_header() {
    let max = 256u64;
    assert!(frame_fits(64, 121, max).unwrap()); // 64 + 135 = 199 <= 256
    assert!(frame_fits(199, 0, max).unwrap()); // 199 + 14 = 213 <= 256
    assert!(!frame_fits(199, 50, max).unwrap()); // 199 + 64 = 263 > 256
    assert!(!frame_fits(64, 243, max).unwrap()); // 64 + 257 > 256
    assert!(matches!(
        frame_fits(64, 10, 63),
        Err(StorageError::InvalidSegmentHeader)
    ));
    assert!(matches!(
        frame_fits(0, 10, 256),
        Err(StorageError::InvalidRecordId)
    ));
    assert!(matches!(
        frame_fits(u64::MAX, 0, u64::MAX),
        Err(StorageError::IntegerOverflow)
    ));
}

#[test]
fn error_display_and_source() {
    use std::error::Error;
    let err = StorageError::UnsupportedFormatVersion(7);
    assert_eq!(err.to_string(), "unsupported format version: 7");
    assert!(err.source().is_none());
    let io_err = StorageError::from(std::io::Error::new(std::io::ErrorKind::NotFound, "missing"));
    assert!(io_err.source().is_some());
}
