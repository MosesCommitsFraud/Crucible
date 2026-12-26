//! A screen as an agent sees and uses it: a connection of its own, for one picture or a few actions.

use std::time::Duration;

use crucible_client::rfb::{Seen, Session};
use crucible_proto::{Failure, FailureKind, Reason};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::time::Instant;

use super::input::Step;
use super::vnc::{ANSWERED, WELCOME};

/// The longer edge of a picture. More only takes room without helping.
const EDGE: u16 = 1600;
/// How long the first picture may take.
const FIRST: Duration = Duration::from_secs(15);
/// A picture is taken once nothing changed for a moment, or after a while if something always moves.
const STILL: Duration = Duration::from_millis(250);
const MOST: Duration = Duration::from_secs(2);

pub struct Sight {
    session: Session,
    from: ChildStdout,
    to: ChildStdin,
    /// Ends with this.
    _child: Child,
}

fn gone(why: impl std::fmt::Display) -> Failure {
    Failure::new(FailureKind::Conflict, format!("the screen went away: {why}"))
}

/// How many times smaller than the screen its picture is.
pub fn scale((width, height): (u16, u16)) -> f64 {
    (f64::from(width.max(height)) / f64::from(EDGE)).max(1.0)
}

impl Sight {
    /// Of a screen that is signed in to, once it showed itself.
    pub async fn open(mut child: Child) -> Result<Self, Failure> {
        let (from, to) = child.stdout.take().zip(child.stdin.take()).ok_or(Reason::NoMachineScreen)?;
        let mut session = Session::new();
        session.feed(WELCOME);
        let said = session.take_out().split_off(ANSWERED);
        let mut sight = Self { session, from, to, _child: child };
        sight.to.write_all(&said).await.map_err(gone)?;
        sight.to.flush().await.map_err(gone)?;
        let end = Instant::now() + FIRST;
        while !sight.hear(end).await?.1 {
            if Instant::now() >= end {
                return Err(Failure::new(FailureKind::Conflict, "the screen did not show itself"));
            }
        }
        Ok(sight)
    }

    pub fn size(&self) -> (u16, u16) {
        self.session.size()
    }

    async fn say(&mut self) -> Result<(), Failure> {
        let out = self.session.take_out();
        if !out.is_empty() {
            self.to.write_all(&out).await.map_err(gone)?;
            self.to.flush().await.map_err(gone)?;
        }
        Ok(())
    }

    /// Takes what comes next, until `end` at the latest. Whether something came, and whether the picture is another one.
    async fn hear(&mut self, end: Instant) -> Result<(bool, bool), Failure> {
        let mut buffer = vec![0; 64 * 1024];
        let read = match tokio::time::timeout_at(end, self.from.read(&mut buffer)).await {
            Err(_) => return Ok((false, false)),
            Ok(read) => read.map_err(gone)?,
        };
        if read == 0 {
            return Err(gone("it closed the connection"));
        }
        let seen = self.session.feed(&buffer[..read]);
        self.say().await?;
        let mut changed = false;
        for it in seen {
            match it {
                Seen::Changed => changed = true,
                Seen::Refused(said) => return Err(Failure::new(FailureKind::Conflict, said)),
                Seen::Size { .. } => {}
            }
        }
        Ok((true, changed))
    }

    /// Goes on reading, so that the other end does not wait.
    async fn wait(&mut self, time: Duration) -> Result<(), Failure> {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.hear(end).await?;
        }
        Ok(())
    }

    pub async fn act(&mut self, steps: &[Step]) -> Result<(), Failure> {
        for step in steps {
            match *step {
                Step::Pointer { x, y, buttons } => self.session.pointer(x, y, buttons),
                Step::Key { symbol, down } => self.session.key(symbol, down),
                Step::Wait(time) => self.wait(Duration::from_millis(time)).await?,
            }
            self.say().await?;
        }
        Ok(())
    }

    /// A PNG, taken when the screen came to rest after `at_least`.
    pub async fn picture(&mut self, at_least: Duration) -> Result<Vec<u8>, Failure> {
        self.wait(at_least).await?;
        let end = Instant::now() + MOST;
        // A large picture comes in many parts, and is only there with the last one.
        while Instant::now() < end && self.hear(end.min(Instant::now() + STILL)).await?.0 {}
        let (width, height) = self.size();
        let pixels = self.session.pixels().to_vec();
        let drawn = tokio::task::spawn_blocking(move || png(width, height, pixels)).await;
        drawn.ok().flatten().ok_or_else(|| Failure::new(FailureKind::Internal, "the picture failed"))
    }
}

fn png(width: u16, height: u16, pixels: Vec<u8>) -> Option<Vec<u8>> {
    let picture = image::RgbaImage::from_raw(width.into(), height.into(), pixels)?;
    small(image::DynamicImage::ImageRgba8(picture))
}

/// The same from what libvirt wrote: a PPM of QEMU, or a PNG.
pub fn taken(bytes: &[u8]) -> Option<Vec<u8>> {
    small(image::load_from_memory(bytes).ok()?)
}

fn small(picture: image::DynamicImage) -> Option<Vec<u8>> {
    let edge = u32::from(EDGE);
    let picture =
        if picture.width().max(picture.height()) > edge { picture.thumbnail(edge, edge) } else { picture };
    let mut to = std::io::Cursor::new(Vec::new());
    picture.to_rgb8().write_to(&mut to, image::ImageFormat::Png).ok()?;
    Some(to.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_screen_is_shown_smaller() {
        assert_eq!((scale((1280, 800)), scale((3200, 1800)), scale((1080, 2400))), (1.0, 2.0, 1.5));
        let bytes = png(3200, 1800, vec![255; 3200 * 1800 * 4]).unwrap();
        let read = image::load_from_memory(&bytes).unwrap();
        assert_eq!((read.width(), read.height()), (1600, 900));
    }

    #[test]
    fn a_picture_of_libvirt_becomes_a_png() {
        let mut ppm = b"P6\n# from QEMU\n2 1\n255\n".to_vec();
        ppm.extend_from_slice(&[255, 0, 0, 0, 0, 255]);
        let read = image::load_from_memory(&taken(&ppm).unwrap()).unwrap().to_rgb8();
        assert_eq!((read.dimensions(), read.into_raw()), ((2, 1), vec![255, 0, 0, 0, 0, 255]));
        // The same again from a PNG, and nothing from one that was cut or is no picture.
        assert!(taken(&taken(&ppm).unwrap()).is_some());
        assert!(taken(&ppm[..ppm.len() - 1]).is_none() && taken(b"error: no domain").is_none());
    }

    #[test]
    fn the_answers_to_the_welcome_are_left_out() {
        let mut session = Session::new();
        session.feed(WELCOME);
        assert_eq!(session.take_out().split_off(ANSWERED), [1], "only that the screen is shared");
    }
}
