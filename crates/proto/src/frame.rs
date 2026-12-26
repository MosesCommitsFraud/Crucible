//! Frames: payload length, channel, payload. Lengths and channels are little-endian `u32`s.

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Bytes in front of every payload.
pub const HEADER: usize = 8;
/// The largest payload accepted before the handshake has agreed on a limit.
pub const HANDSHAKE_LIMIT: u32 = 64 * 1024;
/// The largest payload this version offers in its handshake.
pub const MAX_PAYLOAD: u32 = 16 * 1024 * 1024;
/// The longest message that is put together from several frames.
pub const LONGEST: u32 = 256 * 1024 * 1024;

/// Which stream of a connection a frame belongs to. Control messages are JSON, all others are binary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Channel(pub u32);

impl Channel {
    pub const CONTROL: Self = Self(0);
    /// The beginning of a control message that is longer than a frame may be. Its end follows on [`Self::CONTROL`].
    pub const MORE: Self = Self(u32::MAX);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub channel: Channel,
    pub payload: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("a frame of {length} bytes exceeds the limit of {limit}")]
    TooLarge { length: u64, limit: u32 },
    #[error("malformed control message: {0}")]
    Json(#[from] serde_json::Error),
    #[error("expected a control message on channel 0, got channel {0}")]
    NotControl(u32),
}

impl Frame {
    /// A control frame carrying `message` as JSON.
    pub fn control(message: &impl Serialize) -> Result<Self, FrameError> {
        Ok(Self { channel: Channel::CONTROL, payload: serde_json::to_vec(message)? })
    }

    /// Reads a control frame's message.
    pub fn parse<T: DeserializeOwned>(&self) -> Result<T, FrameError> {
        if self.channel != Channel::CONTROL {
            return Err(FrameError::NotControl(self.channel.0));
        }
        Ok(serde_json::from_slice(&self.payload)?)
    }

    /// Appends the encoded frame to `out`. If the other side joins them, a control message may take several.
    pub fn encode(&self, limit: u32, joins: bool, out: &mut Vec<u8>) -> Result<(), FrameError> {
        let length = self.payload.len() as u64;
        let most = if joins && self.channel == Channel::CONTROL { LONGEST.max(limit) } else { limit };
        if length > most.into() {
            return Err(FrameError::TooLarge { length, limit: most });
        }
        out.reserve(HEADER + self.payload.len());
        let mut rest = &self.payload[..];
        loop {
            let (piece, after) = rest.split_at(rest.len().min(limit.max(1) as usize));
            let channel = if after.is_empty() { self.channel } else { Channel::MORE };
            out.extend_from_slice(&(piece.len() as u32).to_le_bytes());
            out.extend_from_slice(&channel.0.to_le_bytes());
            out.extend_from_slice(piece);
            if after.is_empty() {
                return Ok(());
            }
            rest = after;
        }
    }
}

/// Splits a byte stream into frames. The limit is checked on the header, before a payload is collected.
#[derive(Debug)]
pub struct Decoder {
    buffer: Vec<u8>,
    read: usize,
    limit: u32,
    /// Whether long messages come in several frames, and what there is of one.
    joins: bool,
    begun: Vec<u8>,
}

impl Decoder {
    pub fn new(limit: u32) -> Self {
        Self { buffer: Vec::new(), read: 0, limit, joins: false, begun: Vec::new() }
    }

    /// Applies what was agreed in the handshake.
    pub fn agree(&mut self, limit: u32, joins: bool) {
        (self.limit, self.joins) = (limit, joins);
    }

    pub fn push(&mut self, bytes: &[u8]) {
        if self.read > 0 {
            self.buffer.drain(..self.read);
            self.read = 0;
        }
        self.buffer.extend_from_slice(bytes);
    }

    /// The next complete frame, or `None` until more bytes arrive. After an error the stream is unusable.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, FrameError> {
        while let Some(mut frame) = self.any_frame()? {
            let begins = self.joins && frame.channel == Channel::MORE;
            if !begins && (self.begun.is_empty() || frame.channel != Channel::CONTROL) {
                return Ok(Some(frame));
            }
            let length = (self.begun.len() + frame.payload.len()) as u64;
            if length > LONGEST.into() {
                return Err(FrameError::TooLarge { length, limit: LONGEST });
            }
            self.begun.append(&mut frame.payload);
            if !begins {
                return Ok(Some(Frame { payload: std::mem::take(&mut self.begun), ..frame }));
            }
        }
        Ok(None)
    }

    fn any_frame(&mut self) -> Result<Option<Frame>, FrameError> {
        let rest = &self.buffer[self.read..];
        let Some((length, rest)) = rest.split_first_chunk::<4>() else { return Ok(None) };
        let length = u32::from_le_bytes(*length);
        if length > self.limit {
            return Err(FrameError::TooLarge { length: length.into(), limit: self.limit });
        }
        let Some((channel, rest)) = rest.split_first_chunk::<4>() else { return Ok(None) };
        let Some(payload) = rest.get(..length as usize) else { return Ok(None) };
        let frame = Frame { channel: Channel(u32::from_le_bytes(*channel)), payload: payload.to_vec() };
        self.read += HEADER + payload.len();
        Ok(Some(frame))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(channel: u32, payload: &[u8]) -> Frame {
        Frame { channel: Channel(channel), payload: payload.to_vec() }
    }

    #[test]
    fn frames_survive_any_split_of_the_stream() {
        let frames = [frame(0, b"{}"), frame(7, b""), frame(9, &[1; 300])];
        let mut bytes = Vec::new();
        for frame in &frames {
            frame.encode(1024, false, &mut bytes).unwrap();
        }
        for size in [1, 3, 7, 8, 9, 100, bytes.len()] {
            let mut decoder = Decoder::new(1024);
            let mut got = Vec::new();
            for part in bytes.chunks(size) {
                decoder.push(part);
                while let Some(frame) = decoder.next_frame().unwrap() {
                    got.push(frame);
                }
            }
            assert_eq!(got, frames, "chunks of {size}");
        }
    }

    #[test]
    fn an_oversized_frame_fails_on_its_length_alone() {
        let mut decoder = Decoder::new(16);
        decoder.push(&17_u32.to_le_bytes());
        assert!(matches!(decoder.next_frame(), Err(FrameError::TooLarge { length: 17, limit: 16 })));
        assert!(frame(0, &[0; 17]).encode(16, false, &mut Vec::new()).is_err());
        assert!(frame(3, &[0; 17]).encode(16, true, &mut Vec::new()).is_err());
    }

    #[test]
    fn a_long_message_goes_out_in_several_frames_and_is_whole_again() {
        let payload = |length: u8| (0..length).collect::<Vec<_>>();
        // One that fits, one that fills its frames exactly, one of another kind, and longer ones.
        let frames = [(0, 16), (0, 48), (7, 9), (0, 33), (0, 0)].map(|it| frame(it.0, &payload(it.1)));
        let mut bytes = Vec::new();
        for frame in &frames {
            frame.encode(16, true, &mut bytes).unwrap();
        }
        assert_eq!(bytes.len(), 16 + 48 + 9 + 33 + HEADER * (1 + 3 + 1 + 3 + 1));
        for size in [1, 9, bytes.len()] {
            let mut decoder = Decoder::new(16);
            decoder.agree(16, true);
            let mut got = Vec::new();
            for part in bytes.chunks(size) {
                decoder.push(part);
                while let Some(frame) = decoder.next_frame().unwrap() {
                    got.push(frame);
                }
            }
            assert_eq!(got, frames, "chunks of {size}");
        }
    }

    #[test]
    fn control_messages_are_json_on_channel_zero() {
        let control = Frame::control(&vec![1, 2]).unwrap();
        assert_eq!(control.parse::<Vec<u8>>().unwrap(), [1, 2]);
        assert!(matches!(frame(3, b"[1,2]").parse::<Vec<u8>>(), Err(FrameError::NotControl(3))));
        assert!(matches!(frame(0, b"[1,").parse::<Vec<u8>>(), Err(FrameError::Json(_))));
    }
}
