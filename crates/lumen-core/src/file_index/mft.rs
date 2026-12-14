//! Parsing of NTFS file records, as read from the master file table, for
//! the one thing `FSCTL_ENUM_USN_DATA` does not give: when each file was
//! last modified (the `$STANDARD_INFORMATION` time Explorer shows).
//!
//! Like [`super::usn`], everything is decoded from bytes with bounds
//! checks; a damaged record is skipped, never trusted.

/// `$STANDARD_INFORMATION`
const STANDARD_INFORMATION: u32 = 0x10;
/// `$DATA`
const DATA: u32 = 0x80;
/// Ends the attributes of a record.
const END: u32 = 0xFFFF_FFFF;
/// `FILE_RECORD_SEGMENT_IN_USE`
const IN_USE: u16 = 0x0001;

fn u16_at(buf: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(buf.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(buf: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(buf.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(buf: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(buf.get(at..at + 8)?.try_into().ok()?))
}

/// Restores the last two bytes of every 512-byte stride of a record from
/// its update sequence array, as NTFS requires before reading it. False
/// (record left as is) when it is not a file record or is torn.
pub fn apply_fixup(record: &mut [u8]) -> bool {
    if record.get(..4) != Some(b"FILE") {
        return false;
    }
    let (Some(offset), Some(count)) = (u16_at(record, 4), u16_at(record, 6)) else {
        return false;
    };
    let (offset, count) = (usize::from(offset), usize::from(count));
    if count < 2 || offset + count * 2 > record.len() {
        return false;
    }
    let stride = record.len() / (count - 1);
    if stride < 2 {
        return false;
    }
    let check = [record[offset], record[offset + 1]];
    for i in 1..count {
        let end = i * stride;
        if record[end - 2..end] != check {
            return false;
        }
        let fix = offset + i * 2;
        let (a, b) = (record[fix], record[fix + 1]);
        record[end - 2] = a;
        record[end - 1] = b;
    }
    true
}

/// The attributes of a fixed-up record: (type, header offset, length).
fn attributes(record: &[u8]) -> impl Iterator<Item = (u32, usize, usize)> + '_ {
    let mut at = u16_at(record, 0x14).map_or(usize::MAX, usize::from);
    std::iter::from_fn(move || {
        let kind = u32_at(record, at)?;
        let len = u32_at(record, at + 4)? as usize;
        if kind == END || len < 16 || at + len > record.len() {
            return None;
        }
        let item = (kind, at, len);
        at += len;
        Some(item)
    })
}

/// The last modification of the file of a fixed-up record, as a
/// `FILETIME`; `None` for a free record or an extension of another one.
pub fn modified_time(record: &[u8]) -> Option<u64> {
    let flags = u16_at(record, 0x16)?;
    if flags & IN_USE == 0 || u64_at(record, 0x20)? != 0 {
        return None;
    }
    let (_, at, _) = attributes(record).find(|(kind, ..)| *kind == STANDARD_INFORMATION)?;
    if record.get(at + 8) != Some(&0) {
        return None; // always resident
    }
    let value = at + usize::from(u16_at(record, at + 0x14)?);
    // CreationTime, then LastModificationTime.
    u64_at(record, value + 8)
}

/// The extents of the unnamed `$DATA` attribute of a fixed-up record (the
/// `$MFT` itself, record 0), as (first cluster, cluster count); `None`
/// when it is not stored outside the record.
pub fn data_runs(record: &[u8]) -> Option<Vec<(u64, u64)>> {
    let (_, at, len) =
        attributes(record).find(|&(kind, at, _)| kind == DATA && record.get(at + 9) == Some(&0))?;
    if record.get(at + 8) != Some(&1) {
        return None;
    }
    let mut pos = at + usize::from(u16_at(record, at + 0x20)?);
    let end = at + len;
    let mut runs = Vec::new();
    let mut lcn: i64 = 0;
    while pos < end {
        let header = record[pos];
        if header == 0 {
            break;
        }
        let (len_size, off_size) = (usize::from(header & 0x0F), usize::from(header >> 4));
        if len_size == 0 || len_size > 8 || off_size > 8 || pos + 1 + len_size + off_size > end {
            return None;
        }
        let field = |from: usize, size: usize, signed: bool| -> u64 {
            let bytes = &record[from..from + size];
            let fill = if signed && bytes.last().is_some_and(|b| b & 0x80 != 0) {
                0xFF
            } else {
                0
            };
            let mut value = [fill; 8];
            value[..size].copy_from_slice(bytes);
            u64::from_le_bytes(value)
        };
        let count = field(pos + 1, len_size, false);
        if off_size > 0 {
            #[allow(clippy::cast_possible_wrap, reason = "a sign-extended offset")]
            let delta = field(pos + 1 + len_size, off_size, true) as i64;
            lcn = lcn.checked_add(delta)?;
            runs.push((u64::try_from(lcn).ok()?, count));
        }
        // A sparse run (no offset) has no clusters to read; the MFT has none.
        pos += 1 + len_size + off_size;
    }
    Some(runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1024-byte record with an update sequence array and the given
    /// attributes (type, resident value or raw non-resident run list).
    fn record(flags: u16, attrs: &[(u32, bool, &[u8])]) -> Vec<u8> {
        let mut rec = vec![0u8; 1024];
        rec[..4].copy_from_slice(b"FILE");
        rec[4..6].copy_from_slice(&0x30u16.to_le_bytes());
        rec[6..8].copy_from_slice(&3u16.to_le_bytes());
        rec[0x14..0x16].copy_from_slice(&0x38u16.to_le_bytes());
        rec[0x16..0x18].copy_from_slice(&flags.to_le_bytes());
        let mut at = 0x38;
        for (kind, resident, value) in attrs {
            let header = if *resident { 0x18 } else { 0x40 };
            let len = (header + value.len()).next_multiple_of(8);
            rec[at..at + 4].copy_from_slice(&kind.to_le_bytes());
            rec[at + 4..at + 8].copy_from_slice(&u32::try_from(len).unwrap().to_le_bytes());
            if *resident {
                rec[at + 0x10..at + 0x14]
                    .copy_from_slice(&u32::try_from(value.len()).unwrap().to_le_bytes());
                rec[at + 0x14..at + 0x16].copy_from_slice(&0x18u16.to_le_bytes());
            } else {
                rec[at + 8] = 1;
                rec[at + 0x20..at + 0x22].copy_from_slice(&0x40u16.to_le_bytes());
            }
            rec[at + header..at + header + value.len()].copy_from_slice(value);
            at += len;
        }
        rec[at..at + 4].copy_from_slice(&END.to_le_bytes());
        // Protect the end of both 512-byte strides, as NTFS does.
        let check = [0x2A, 0x00];
        for i in 1..3 {
            let end = i * 512;
            let fix = 0x30 + i * 2;
            rec[fix] = rec[end - 2];
            rec[fix + 1] = rec[end - 1];
            rec[end - 2..end].copy_from_slice(&check);
        }
        rec[0x30..0x32].copy_from_slice(&check);
        rec
    }

    fn standard_information(modified: u64) -> Vec<u8> {
        let mut value = vec![0u8; 48];
        value[8..16].copy_from_slice(&modified.to_le_bytes());
        value
    }

    #[test]
    fn reads_the_modification_time() {
        let si = standard_information(133_000_000_000_000_000);
        let mut rec = record(IN_USE, &[(STANDARD_INFORMATION, true, &si)]);
        assert!(apply_fixup(&mut rec));
        assert_eq!(rec[510..512], [0, 0]);
        assert_eq!(modified_time(&rec), Some(133_000_000_000_000_000));

        let mut free = record(0, &[(STANDARD_INFORMATION, true, &si)]);
        assert!(apply_fixup(&mut free));
        assert_eq!(modified_time(&free), None);
    }

    #[test]
    fn rejects_torn_records() {
        let si = standard_information(1);
        let mut rec = record(IN_USE, &[(STANDARD_INFORMATION, true, &si)]);
        rec[1022] = 0x99;
        assert!(!apply_fixup(&mut rec));
        let mut junk = vec![0u8; 1024];
        assert!(!apply_fixup(&mut junk));
    }

    #[test]
    fn decodes_data_runs() {
        // 0x21: 1-byte length, 2-byte offset. Run 1: 0x40 clusters at
        // 0x1000; run 2: 0x10 clusters at 0x1000 - 0x100 (negative delta).
        let runs: &[u8] = &[0x21, 0x40, 0x00, 0x10, 0x21, 0x10, 0x00, 0xFF, 0x00];
        let si = standard_information(1);
        let mut rec = record(
            IN_USE,
            &[(STANDARD_INFORMATION, true, &si), (DATA, false, runs)],
        );
        assert!(apply_fixup(&mut rec));
        assert_eq!(data_runs(&rec), Some(vec![(0x1000, 0x40), (0x0F00, 0x10)]));
    }
}
