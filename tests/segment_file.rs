use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ratchet::error::StorageError;
use ratchet::format::{FLAG_SEALED, FORMAT_VERSION, HEADER_SIZE, SEGMENT_MAGIC};
use ratchet::segment::{SegmentFile, SegmentHeader};

struct TempDir(PathBuf);

static COUNTER: AtomicU64 = AtomicU64::new(0);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            env::temp_dir().join(format!("ratchet-segment-{tag}-{}-{n}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn create_writes_valid_header_and_reopens() {
    let dir = TempDir::new("create");
    let path = dir.path().join("seg-0007.dat");
    {
        let seg = SegmentFile::create(&path, 7, 4096).unwrap();
        assert_eq!(seg.segment_id(), 7);
        assert_eq!(seg.max_size(), 4096);
        assert_eq!(seg.file_len().unwrap(), HEADER_SIZE as u64);
        assert_eq!(seg.path(), path.as_path());
        assert_eq!(seg.header().version, FORMAT_VERSION);
        assert_eq!(seg.header().header_len, HEADER_SIZE as u16);
        assert_eq!(seg.header().flags, 0);
        let raw = fs::read(&path).unwrap();
        assert_eq!(raw.len(), HEADER_SIZE);
        assert_eq!(&raw[0..8], &SEGMENT_MAGIC);
        assert_eq!(SegmentHeader::decode(&raw).unwrap(), *seg.header());
    }
    let reopened = SegmentFile::open(&path, 7).unwrap();
    assert_eq!(reopened.header(), &SegmentHeader::new(7, 4096).unwrap());
}

#[test]
fn create_uses_create_new_and_rejects_invalid_capacity() {
    let dir = TempDir::new("create_new");
    let path = dir.path().join("seg-0001.dat");
    let _seg = SegmentFile::create(&path, 1, 1024).unwrap();
    assert!(matches!(
        SegmentFile::create(&path, 2, 1024),
        Err(StorageError::Io(err)) if err.kind() == std::io::ErrorKind::AlreadyExists
    ));
    // Capacity must accommodate at least the header plus one empty frame.
    assert!(matches!(
        SegmentFile::create(dir.path().join("too-small.dat"), 2, 77),
        Err(StorageError::InvalidSegmentHeader)
    ));
    SegmentFile::create(dir.path().join("min.dat"), 2, 78).unwrap();
}

#[test]
fn open_missing_file_returns_not_found() {
    let dir = TempDir::new("missing");
    let err = SegmentFile::open(dir.path().join("absent.dat"), 1).unwrap_err();
    assert!(matches!(err, StorageError::Io(e) if e.kind() == std::io::ErrorKind::NotFound));
}

#[test]
fn open_rejects_mismatched_segment_id() {
    let dir = TempDir::new("mismatch");
    let path = dir.path().join("seg-0009.dat");
    SegmentFile::create(&path, 9, 1024).unwrap();
    drop(SegmentFile::open(&path, 9).unwrap());
    assert!(matches!(
        SegmentFile::open(&path, 10),
        Err(StorageError::SegmentIdMismatch)
    ));
}

#[test]
fn open_rejects_corrupt_or_truncated_header() {
    let dir = TempDir::new("corrupt");
    let path = dir.path().join("seg-0003.dat");
    SegmentFile::create(&path, 3, 1024).unwrap();
    let good = fs::read(&path).unwrap();

    let cases: &[(usize, u8, &str)] = &[
        (0, 0xFF, "magic"),
        (8, 0xFF, "version"),
        (10, 0xFF, "header_len"),
        (30, 0x01, "reserved-but-crc-covered"),
        (60, 0xFF, "header_crc32"),
    ];
    for &(offset, mask, label) in cases {
        let mut bad = good.clone();
        bad[offset] ^= mask;
        fs::write(&path, &bad).unwrap();
        let err = SegmentFile::open(&path, 3).unwrap_err();
        assert!(
            matches!(
                err,
                StorageError::InvalidSegmentHeader | StorageError::UnsupportedFormatVersion(_)
            ),
            "{label}: unexpected error {err:?}"
        );
    }

    for len in [0, 1, HEADER_SIZE - 1] {
        fs::write(&path, &good[..len]).unwrap();
        assert!(
            matches!(
                SegmentFile::open(&path, 3),
                Err(StorageError::Io(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof
            ),
            "truncated header of {len} bytes must fail"
        );
    }
}

#[test]
fn header_encode_decode_round_trip() {
    let h = SegmentHeader {
        version: FORMAT_VERSION,
        header_len: HEADER_SIZE as u16,
        flags: FLAG_SEALED,
        segment_id: u32::MAX,
        max_size: u64::MAX,
    };
    let encoded = h.encode();
    assert_eq!(encoded.len(), HEADER_SIZE);
    assert_eq!(SegmentHeader::decode(&encoded).unwrap(), h);
    assert!(matches!(
        SegmentHeader::decode(&encoded[..HEADER_SIZE - 1]),
        Err(StorageError::InvalidSegmentHeader)
    ));
}
