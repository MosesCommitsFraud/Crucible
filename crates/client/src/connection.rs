//! Frames over a stream, and the handshake that comes first. Used by both ends.

use std::io;

use crucible_proto::frame::{HANDSHAKE_LIMIT, MAX_PAYLOAD};
use crucible_proto::hello::{Agreed, LONG};
use crucible_proto::{Decoder, Frame, FrameError, Hello, Incompatible};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};

#[derive(Debug, thiserror::Error)]
pub enum ConnectionError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error(transparent)]
    Incompatible(#[from] Incompatible),
}

pub struct Reader<S> {
    stream: ReadHalf<S>,
    decoder: Decoder,
}

pub struct Writer<S> {
    stream: WriteHalf<S>,
    buffer: Vec<u8>,
    limit: u32,
    /// Whether the other side puts together what takes several frames.
    joins: bool,
}

impl<S: AsyncRead> Reader<S> {
    /// The next frame, or `None` at the end of the stream. Nothing is lost if the future is dropped.
    pub async fn next(&mut self) -> Result<Option<Frame>, ConnectionError> {
        let mut bytes = [0; 16 * 1024];
        loop {
            if let Some(frame) = self.decoder.next_frame()? {
                return Ok(Some(frame));
            }
            match self.stream.read(&mut bytes).await? {
                0 => return Ok(None),
                read => self.decoder.push(&bytes[..read]),
            }
        }
    }
}

impl<S: AsyncWrite> Writer<S> {
    pub async fn send(&mut self, frame: &Frame) -> Result<(), ConnectionError> {
        self.buffer.clear();
        frame.encode(self.limit, self.joins, &mut self.buffer)?;
        self.stream.write_all(&self.buffer).await?;
        Ok(self.stream.flush().await?)
    }
}

/// Splits a stream and exchanges greetings. The client speaks first.
pub async fn greet<S: AsyncRead + AsyncWrite>(
    stream: S,
    ours: &Hello,
    client: bool,
) -> Result<(Reader<S>, Writer<S>, Hello, Agreed), ConnectionError> {
    let (read, write) = tokio::io::split(stream);
    let mut reader = Reader { stream: read, decoder: Decoder::new(HANDSHAKE_LIMIT) };
    let mut writer = Writer { stream: write, buffer: Vec::new(), limit: HANDSHAKE_LIMIT, joins: false };
    let hello = Frame::control(ours)?;
    if client {
        writer.send(&hello).await?;
    }
    let theirs: Hello = reader.next().await?.ok_or(io::Error::from(io::ErrorKind::UnexpectedEof))?.parse()?;
    if !client {
        // Also sent to an incompatible client, so that it can say what is wrong.
        writer.send(&hello).await?;
    }
    let agreed = ours.agree(&theirs)?;
    let limit = agreed.max_payload.min(MAX_PAYLOAD);
    let joins = agreed.capabilities.contains(LONG);
    reader.decoder.agree(limit, joins);
    (writer.limit, writer.joins) = (limit, joins);
    Ok((reader, writer, theirs, agreed))
}
