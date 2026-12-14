//! Parsing of NTFS `USN_RECORD_V2` / `USN_RECORD_V3` structures, as returned
//! by `FSCTL_ENUM_USN_DATA` (MFT enumeration) and `FSCTL_READ_USN_JOURNAL`.
//!
//! Records are decoded from raw bytes with bounds checks instead of pointer
//! casts, so a malformed buffer can never cause undefined behaviour.

/// `USN_REASON_DATA_OVERWRITE | USN_REASON_DATA_EXTEND |
/// USN_REASON_DATA_TRUNCATION`: the content changed.
pub const REASON_DATA_CHANGE: u32 = 0x0000_0007;
/// `USN_REASON_FILE_CREATE`
pub const REASON_FILE_CREATE: u32 = 0x0000_0100;
/// `USN_REASON_FILE_DELETE`
pub const REASON_FILE_DELETE: u32 = 0x0000_0200;
/// `USN_REASON_RENAME_NEW_NAME`
pub const REASON_RENAME_NEW_NAME: u32 = 0x0000_2000;
/// `FILE_ATTRIBUTE_DIRECTORY`
pub const ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// One record of the MFT enumeration or of the USN change journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsnRecord {
    /// File reference number (low 64 bits for 128-bit ids).
    pub id: u64,
    pub parent: u64,
    pub usn: i64,
    pub reason: u32,
    pub attributes: u32,
    pub name: String,
    /// When the change was logged, as a `FILETIME`; 0 in an MFT
    /// enumeration.
    pub time: u64,
}

impl UsnRecord {
    /// The record describes a directory.
    pub fn is_dir(&self) -> bool {
        self.attributes & ATTRIBUTE_DIRECTORY != 0
    }
}

fn u16_at(buf: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(buf.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(buf: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(buf.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(buf: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(buf.get(at..at + 8)?.try_into().ok()?))
}

fn i64_at(buf: &[u8], at: usize) -> Option<i64> {
    Some(i64::from_le_bytes(buf.get(at..at + 8)?.try_into().ok()?))
}

/// Decodes one record that starts at the beginning of `rec`.
fn parse_one(rec: &[u8]) -> Option<UsnRecord> {
    let major = u16_at(rec, 4)?;
    // Field offsets differ only in the size of the two file ids.
    let (id, parent, rest) = match major {
        2 => (u64_at(rec, 8)?, u64_at(rec, 16)?, 24),
        3 => (u64_at(rec, 8)?, u64_at(rec, 24)?, 40),
        _ => return None,
    };
    let usn = i64_at(rec, rest)?;
    let time = u64_at(rec, rest + 8)?;
    let reason = u32_at(rec, rest + 16)?;
    // rest + 20: SourceInfo, rest + 24: SecurityId
    let attributes = u32_at(rec, rest + 28)?;
    let name_len = usize::from(u16_at(rec, rest + 32)?);
    let name_offset = usize::from(u16_at(rec, rest + 34)?);
    let name_bytes = rec.get(name_offset..name_offset + name_len)?;
    let units: Vec<u16> = name_bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some(UsnRecord {
        id,
        parent,
        usn,
        reason,
        attributes,
        name: String::from_utf16_lossy(&units),
        time,
    })
}

/// Iterates over the records packed in `buf` (the output buffer minus its
/// leading 8-byte USN / file-reference header). Stops at the first
/// truncated or malformed record.
pub fn records(buf: &[u8]) -> impl Iterator<Item = UsnRecord> + '_ {
    let mut offset = 0usize;
    std::iter::from_fn(move || {
        loop {
            let len = u32_at(buf, offset)? as usize;
            if len < 8 || offset + len > buf.len() {
                return None;
            }
            let record = parse_one(&buf[offset..offset + len]);
            offset += len;
            if record.is_some() {
                return record;
            }
        }
    })
}

#[cfg(test)]
pub(crate) fn encode_v2(id: u64, parent: u64, reason: u32, attributes: u32, name: &str) -> Vec<u8> {
    let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let header = 60usize;
    let len = (header + name.len()).next_multiple_of(8);
    let mut rec = vec![0u8; len];
    rec[0..4].copy_from_slice(&u32::try_from(len).unwrap().to_le_bytes());
    rec[4..6].copy_from_slice(&2u16.to_le_bytes());
    rec[8..16].copy_from_slice(&id.to_le_bytes());
    rec[16..24].copy_from_slice(&parent.to_le_bytes());
    rec[24..32].copy_from_slice(&42i64.to_le_bytes());
    rec[32..40].copy_from_slice(&7u64.to_le_bytes());
    rec[40..44].copy_from_slice(&reason.to_le_bytes());
    rec[52..56].copy_from_slice(&attributes.to_le_bytes());
    rec[56..58].copy_from_slice(&u16::try_from(name.len()).unwrap().to_le_bytes());
    rec[58..60].copy_from_slice(&60u16.to_le_bytes());
    rec[60..60 + name.len()].copy_from_slice(&name);
    rec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_v2_records() {
        let mut buf = encode_v2(100, 5, REASON_FILE_CREATE, ATTRIBUTE_DIRECTORY, "Città");
        buf.extend(encode_v2(101, 100, REASON_FILE_DELETE, 0x20, "a.txt"));
        let recs: Vec<_> = records(&buf).collect();
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].name, "Città");
        assert!(recs[0].is_dir());
        assert_eq!(recs[0].usn, 42);
        assert_eq!(recs[0].time, 7);
        assert_eq!(recs[1].parent, 100);
        assert_eq!(recs[1].reason, REASON_FILE_DELETE);
        assert!(!recs[1].is_dir());
    }

    #[test]
    fn stops_on_truncated_buffer() {
        let buf = encode_v2(1, 5, 0, 0, "x");
        assert_eq!(records(&buf[..buf.len() - 4]).count(), 0);
        assert_eq!(records(&[]).count(), 0);
        assert_eq!(records(&[0u8; 16]).count(), 0);
    }
}
