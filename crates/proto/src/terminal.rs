//! What goes over a terminal's own channel, as a tag and bytes instead of JSON.

/// One frame on the channel a client chose for a terminal. Numbers are little-endian.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalData {
    /// To the client: output of the program. To the daemon: input for it.
    Bytes(Vec<u8>),
    /// To the client, at first and after it fell behind: a new screen of this size, and the output that fills it.
    Start { columns: u16, rows: u16, output: Vec<u8> },
    /// To the daemon: the size the client has room for. To the client: the size from here on.
    Size { columns: u16, rows: u16 },
    /// To the daemon: the colors of text and background, for programs that ask.
    Colors { text: [u8; 3], back: [u8; 3] },
}

impl TerminalData {
    pub fn encode(&self) -> Vec<u8> {
        let size = |tag, columns: &u16, rows: &u16| {
            let mut out = vec![tag];
            out.extend(columns.to_le_bytes());
            out.extend(rows.to_le_bytes());
            out
        };
        match self {
            Self::Bytes(bytes) => [&[0], bytes.as_slice()].concat(),
            Self::Start { columns, rows, output } => [size(1, columns, rows), output.clone()].concat(),
            Self::Size { columns, rows } => size(2, columns, rows),
            Self::Colors { text, back } => [&[3], text.as_slice(), back].concat(),
        }
    }

    /// `None` for what this version does not know.
    pub fn decode(payload: &[u8]) -> Option<Self> {
        let (tag, rest) = payload.split_first()?;
        let size = |rest: &[u8]| {
            let (columns, rest) = rest.split_first_chunk()?;
            let (rows, rest) = rest.split_first_chunk()?;
            Some((u16::from_le_bytes(*columns), u16::from_le_bytes(*rows), rest.to_vec()))
        };
        Some(match tag {
            0 => Self::Bytes(rest.into()),
            1 => {
                let (columns, rows, output) = size(rest)?;
                Self::Start { columns, rows, output }
            }
            2 => {
                let (columns, rows, _) = size(rest)?;
                Self::Size { columns, rows }
            }
            3 => {
                let (text, rest) = rest.split_first_chunk()?;
                Self::Colors { text: *text, back: *rest.first_chunk()? }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_read_as_they_were_written() {
        for data in [
            TerminalData::Bytes(b"ls\r".into()),
            TerminalData::Bytes(Vec::new()),
            TerminalData::Start { columns: 80, rows: 300, output: b"$ ".into() },
            TerminalData::Size { columns: 1, rows: 2 },
            TerminalData::Colors { text: [1, 2, 3], back: [4, 5, 6] },
        ] {
            assert_eq!(TerminalData::decode(&data.encode()), Some(data));
        }
        for broken in [&[][..], &[1, 0], &[2, 0, 0, 1], &[3, 1, 2, 3, 4], &[9, 1]] {
            assert_eq!(TerminalData::decode(broken), None);
        }
    }
}
