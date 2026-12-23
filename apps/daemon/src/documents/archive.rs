//! The files inside an archive of the kind Office files are, read from memory.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::Read;

use flate2::read::DeflateDecoder;

/// So much is unpacked of one archive, against small ones that become huge.
const MOST: u64 = 32 * 1024 * 1024;

pub struct Archive {
    bytes: Vec<u8>,
    /// How each file is packed, how long it is then, and where its own head is.
    files: HashMap<String, (u16, usize, usize)>,
    left: Cell<u64>,
}

impl Archive {
    pub fn open(bytes: Vec<u8>) -> Option<Self> {
        // The list of files is at the end, before a remark of at most 64 KiB.
        let from = bytes.len().saturating_sub(22 + 0xffff);
        let end = from + bytes[from..].windows(4).rposition(|it| it == b"PK\x05\x06")?;
        let (count, mut at) = (short(&bytes, end + 10)?, long(&bytes, end + 16)?);
        let mut files = HashMap::new();
        for _ in 0..count {
            if bytes.get(at..at + 4)? != b"PK\x01\x02" {
                return None;
            }
            let (name, extra, remark) =
                (short(&bytes, at + 28)?, short(&bytes, at + 30)?, short(&bytes, at + 32)?);
            let name = bytes.get(at + 46..at + 46 + usize::from(name))?;
            let packed = (short(&bytes, at + 10)?, long(&bytes, at + 20)?, long(&bytes, at + 42)?);
            // One with a password is as good as none.
            if short(&bytes, at + 8)? & 1 == 0 {
                files.insert(String::from_utf8_lossy(name).into_owned(), packed);
            }
            at += 46 + name.len() + usize::from(extra) + usize::from(remark);
        }
        Some(Self { bytes, files, left: Cell::new(MOST) })
    }

    pub fn read(&self, name: &str) -> Option<String> {
        let &(how, long, head) = self.files.get(name.trim_start_matches('/'))?;
        let (name, extra) = (short(&self.bytes, head + 26)?, short(&self.bytes, head + 28)?);
        let from = head + 30 + usize::from(name) + usize::from(extra);
        let packed = self.bytes.get(from..from.checked_add(long)?)?;
        let left = self.left.get();
        let mut bytes = Vec::new();
        match how {
            0 => packed.take(left + 1).read_to_end(&mut bytes).ok()?,
            8 => DeflateDecoder::new(packed).take(left + 1).read_to_end(&mut bytes).ok()?,
            _ => return None,
        };
        self.left.set(left.checked_sub(bytes.len() as u64)?);
        // Some programs lock what is inside and not the archive, which leaves no XML.
        Some(decoded(&bytes)).filter(|it| it.trim_start().starts_with('<'))
    }
}

/// XML is written in UTF-8 or UTF-16.
fn decoded(bytes: &[u8]) -> String {
    let wide = |of: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|it| of(*it)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_owned(),
    }
}

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?)).ok()
}
