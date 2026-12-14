//! Compact binary encoding of [`IndexEvent`]s, used to stream the index from
//! the index service (or the elevated helper) to the launcher over a
//! named pipe. A service stream starts with a header (magic + version).
//!
//! Frame: `tag: u8` followed by little-endian fields; strings are
//! `len: u16` + UTF-8 bytes.

use std::io::{self, Read};

use super::IndexEvent;

/// First bytes of a stream from the index service, before its version.
const MAGIC: [u8; 4] = *b"LUMN";
/// Version of the stream sent by the index service. Bump it whenever the
/// encoding or the service code changes: a launcher that finds another
/// version installs its own copy of the service again (one UAC prompt).
pub const VERSION: u32 = 3;

const VOLUME: u8 = 1;
const UPSERT: u8 = 2;
const REMOVE: u8 = 3;
const READY: u8 = 4;
const TOUCH: u8 = 5;
const TIMES: u8 = 6;
/// Most records a `TIMES` frame may announce (protects the allocation).
const MAX_TIMES: usize = 1 << 28;

fn put_str(out: &mut Vec<u8>, s: &str) {
    let len = u16::try_from(s.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&s.as_bytes()[..usize::from(len)]);
}

/// Appends the encoding of `event` to `out`.
pub fn encode(event: &IndexEvent, out: &mut Vec<u8>) {
    match event {
        IndexEvent::Volume { volume, root, path } => {
            out.extend_from_slice(&[VOLUME, *volume]);
            out.extend_from_slice(&root.to_le_bytes());
            put_str(out, path);
        }
        IndexEvent::Upsert {
            volume,
            id,
            parent,
            name,
            is_dir,
            modified,
        } => {
            out.extend_from_slice(&[UPSERT, *volume]);
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&parent.to_le_bytes());
            out.push(u8::from(*is_dir));
            out.extend_from_slice(&modified.to_le_bytes());
            put_str(out, name);
        }
        IndexEvent::Times { volume, times } => {
            out.extend_from_slice(&[TIMES, *volume]);
            let count = u32::try_from(times.len().min(MAX_TIMES)).unwrap_or(0);
            out.extend_from_slice(&count.to_le_bytes());
            out.reserve(times.len() * 4);
            for time in &times[..count as usize] {
                out.extend_from_slice(&time.to_le_bytes());
            }
        }
        IndexEvent::Touch {
            volume,
            id,
            modified,
        } => {
            out.extend_from_slice(&[TOUCH, *volume]);
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&modified.to_le_bytes());
        }
        IndexEvent::Remove { volume, id } => {
            out.extend_from_slice(&[REMOVE, *volume]);
            out.extend_from_slice(&id.to_le_bytes());
        }
        IndexEvent::Ready { volume } => out.extend_from_slice(&[READY, *volume]),
    }
}

/// Appends the stream header: `MAGIC` and [`VERSION`].
pub fn encode_header(out: &mut Vec<u8>) {
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
}

/// Reads the stream header and returns the sender's version.
pub fn decode_header(r: &mut impl Read) -> io::Result<u32> {
    let mut header = [0u8; 8];
    r.read_exact(&mut header)?;
    let (magic, version) = header.split_at(4);
    if magic != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a Lumen index stream",
        ));
    }
    Ok(u32::from_le_bytes(version.try_into().unwrap_or_default()))
}

fn get_u8(r: &mut impl Read) -> io::Result<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

fn get_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn get_u64(r: &mut impl Read) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn get_str(r: &mut impl Read) -> io::Result<String> {
    let mut len = [0u8; 2];
    r.read_exact(&mut len)?;
    let mut bytes = vec![0u8; usize::from(u16::from_le_bytes(len))];
    r.read_exact(&mut bytes)?;
    String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Reads the next event; `Ok(None)` on a clean end of stream.
pub fn decode(r: &mut impl Read) -> io::Result<Option<IndexEvent>> {
    let mut tag = [0u8; 1];
    if r.read(&mut tag)? == 0 {
        return Ok(None);
    }
    let volume = get_u8(r)?;
    let event = match tag[0] {
        VOLUME => IndexEvent::Volume {
            volume,
            root: get_u64(r)?,
            path: get_str(r)?,
        },
        UPSERT => IndexEvent::Upsert {
            volume,
            id: get_u64(r)?,
            parent: get_u64(r)?,
            is_dir: get_u8(r)? != 0,
            modified: get_u32(r)?,
            name: get_str(r)?,
        },
        TIMES => {
            let count = get_u32(r)? as usize;
            if count > MAX_TIMES {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "too many times"));
            }
            let mut bytes = vec![0u8; count * 4];
            r.read_exact(&mut bytes)?;
            let times = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| u32::from_le_bytes(*b))
                .collect();
            IndexEvent::Times { volume, times }
        }
        TOUCH => IndexEvent::Touch {
            volume,
            id: get_u64(r)?,
            modified: get_u32(r)?,
        },
        REMOVE => IndexEvent::Remove {
            volume,
            id: get_u64(r)?,
        },
        READY => IndexEvent::Ready { volume },
        other => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unknown index event tag {other}"),
            ));
        }
    };
    Ok(Some(event))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_round_trip() {
        let mut wire = Vec::new();
        encode_header(&mut wire);
        assert_eq!(decode_header(&mut wire.as_slice()).unwrap(), VERSION);
        assert!(decode_header(&mut &b"NOPE\x01\0\0\0"[..]).is_err());
    }

    #[test]
    fn round_trip() {
        let events = vec![
            IndexEvent::Volume {
                volume: 2,
                root: 0x0005_0000_0000_0005,
                path: "C:\\".into(),
            },
            IndexEvent::Upsert {
                volume: 2,
                id: 77,
                parent: 5,
                name: "Città.pdf".into(),
                is_dir: false,
                modified: 1_765_000_000,
            },
            IndexEvent::Touch {
                volume: 2,
                id: 77,
                modified: 1_765_000_001,
            },
            IndexEvent::Times {
                volume: 2,
                times: vec![0, 7, 1_765_000_002],
            },
            IndexEvent::Remove { volume: 2, id: 77 },
            IndexEvent::Ready { volume: 2 },
        ];
        let mut wire = Vec::new();
        for event in &events {
            encode(event, &mut wire);
        }
        let mut reader = wire.as_slice();
        let mut back = Vec::new();
        while let Some(event) = decode(&mut reader).unwrap() {
            back.push(event);
        }
        assert_eq!(back, events);
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode(&mut [9u8, 0].as_slice()).is_err());
        assert!(decode(&mut [UPSERT, 0, 1].as_slice()).is_err());
    }
}
