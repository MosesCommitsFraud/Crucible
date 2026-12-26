//! The screen of a virtual machine, as VNC sends it (RFB 3.8). Only what libvirt needs: no password, raw pixels,
//! copied rectangles and a screen that changes its size. Bytes go in as they come, the picture and what to send
//! back come out.

/// What the session made of the bytes so far.
#[derive(Debug, PartialEq, Eq)]
pub enum Seen {
    /// The size of the screen, and its name. The picture starts black.
    Size { width: u16, height: u16, name: String },
    /// The picture changed, and all of the change is there.
    Changed,
    /// The machine refused, in its own words.
    Refused(String),
}

#[derive(Debug, PartialEq, Eq)]
enum Stage {
    Version,
    Security,
    SecurityResult,
    Init,
    Running,
    Over,
}

pub struct Session {
    stage: Stage,
    taken: Vec<u8>,
    width: u16,
    height: u16,
    /// RGBA, rows top first.
    pixels: Vec<u8>,
    /// To send to the machine.
    out: Vec<u8>,
    /// Rectangles still to come in the update that is read now.
    rects: u16,
}

/// What this session asks the server to send: 32 bits, little endian, red in the lowest byte. Then each pixel
/// arrives as R, G, B and one byte that is not used.
const PIXEL_FORMAT: [u8; 16] = [32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0];
const RAW: i32 = 0;
const COPY: i32 = 1;
const DESKTOP_SIZE: i32 = -223;

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            stage: Stage::Version,
            taken: Vec::new(),
            width: 0,
            height: 0,
            pixels: Vec::new(),
            out: Vec::new(),
            rects: 0,
        }
    }

    pub fn size(&self) -> (u16, u16) {
        (self.width, self.height)
    }

    /// RGBA, rows top first.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// What to send to the machine now.
    pub fn take_out(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out)
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Seen> {
        self.taken.extend_from_slice(bytes);
        let mut seen = Vec::new();
        loop {
            let before = self.taken.len();
            match self.step() {
                Ok(Some(it)) => seen.push(it),
                Ok(None) => {}
                Err(said) => {
                    self.stage = Stage::Over;
                    seen.push(Seen::Refused(said));
                    return seen;
                }
            }
            if self.taken.len() == before || self.stage == Stage::Over {
                break;
            }
        }
        // One note for many rectangles is enough.
        seen.dedup();
        seen
    }

    /// Takes `count` bytes once they are all there.
    fn take(&mut self, count: usize) -> Option<Vec<u8>> {
        (self.taken.len() >= count).then(|| self.taken.drain(..count).collect())
    }

    fn has(&self, count: usize) -> bool {
        self.taken.len() >= count
    }

    fn step(&mut self) -> Result<Option<Seen>, String> {
        match self.stage {
            Stage::Version => {
                let Some(version) = self.take(12) else { return Ok(None) };
                if !version.starts_with(b"RFB 003.") {
                    return Err("this is no VNC server".into());
                }
                // 3.8 says why it refuses. Older servers are asked for 3.8 all the same, which they all understand.
                self.out.extend_from_slice(b"RFB 003.008\n");
                self.stage = Stage::Security;
                Ok(None)
            }
            Stage::Security => {
                let Some(&count) = self.taken.first() else { return Ok(None) };
                if count == 0 {
                    return self.reason(1);
                }
                let Some(types) = self.take(1 + count as usize) else { return Ok(None) };
                if !types[1..].contains(&1) {
                    return Err("the screen asks for a password, which Crucible does not know".into());
                }
                self.out.push(1);
                self.stage = Stage::SecurityResult;
                Ok(None)
            }
            Stage::SecurityResult => {
                if !self.has(4) {
                    return Ok(None);
                }
                if self.taken[..4] != [0, 0, 0, 0] {
                    return self.reason(4);
                }
                self.take(4);
                // Shared, so that others who look at it stay.
                self.out.push(1);
                self.stage = Stage::Init;
                Ok(None)
            }
            Stage::Init => {
                if !self.has(24) {
                    return Ok(None);
                }
                let length = u32::from_be_bytes(self.taken[20..24].try_into().unwrap_or_default()) as usize;
                let Some(init) = self.take(24 + length) else { return Ok(None) };
                let (width, height) =
                    (u16::from_be_bytes([init[0], init[1]]), u16::from_be_bytes([init[2], init[3]]));
                let name = String::from_utf8_lossy(&init[24..]).into_owned();
                self.resize(width, height);
                self.out.extend_from_slice(&[0, 0, 0, 0]);
                self.out.extend_from_slice(&PIXEL_FORMAT);
                let encodings = [RAW, COPY, DESKTOP_SIZE];
                self.out.extend_from_slice(&[2, 0]);
                self.out.extend_from_slice(&(encodings.len() as u16).to_be_bytes());
                for it in encodings {
                    self.out.extend_from_slice(&it.to_be_bytes());
                }
                self.request(false);
                self.stage = Stage::Running;
                Ok(Some(Seen::Size { width, height, name }))
            }
            Stage::Running if self.rects > 0 => self.rect(),
            Stage::Running => self.message(),
            Stage::Over => Ok(None),
        }
    }

    /// A length and the words behind it, `skip` bytes in.
    fn reason(&mut self, skip: usize) -> Result<Option<Seen>, String> {
        if !self.has(skip + 4) {
            return Ok(None);
        }
        let length = u32::from_be_bytes(self.taken[skip..skip + 4].try_into().unwrap_or_default()) as usize;
        let Some(all) = self.take(skip + 4 + length) else { return Ok(None) };
        Err(String::from_utf8_lossy(&all[skip + 4..]).into_owned())
    }

    fn resize(&mut self, width: u16, height: u16) {
        (self.width, self.height) = (width, height);
        let mut black = vec![0; width as usize * height as usize * 4];
        black.iter_mut().skip(3).step_by(4).for_each(|it| *it = 255);
        self.pixels = black;
    }

    /// Asks for what changed, or for everything.
    fn request(&mut self, incremental: bool) {
        self.out.extend_from_slice(&[3, u8::from(incremental), 0, 0, 0, 0]);
        self.out.extend_from_slice(&self.width.to_be_bytes());
        self.out.extend_from_slice(&self.height.to_be_bytes());
    }

    fn message(&mut self) -> Result<Option<Seen>, String> {
        let Some(&kind) = self.taken.first() else { return Ok(None) };
        match kind {
            // An update: how many rectangles follow.
            0 => {
                let Some(head) = self.take(4) else { return Ok(None) };
                self.rects = u16::from_be_bytes([head[2], head[3]]);
                if self.rects == 0 {
                    self.request(true);
                }
                Ok(None)
            }
            // Colours for a palette this session did not ask for.
            1 => {
                if !self.has(6) {
                    return Ok(None);
                }
                let count = u16::from_be_bytes([self.taken[4], self.taken[5]]) as usize;
                self.take(6 + count * 6);
                Ok(None)
            }
            // A bell.
            2 => {
                self.take(1);
                Ok(None)
            }
            // Text that was copied there.
            3 => {
                if !self.has(8) {
                    return Ok(None);
                }
                let length = u32::from_be_bytes(self.taken[4..8].try_into().unwrap_or_default()) as usize;
                self.take(8 + length);
                Ok(None)
            }
            other => Err(format!("the screen sent message {other}, which Crucible does not know")),
        }
    }

    fn rect(&mut self) -> Result<Option<Seen>, String> {
        if !self.has(12) {
            return Ok(None);
        }
        let word = |at: usize| u16::from_be_bytes([self.taken[at], self.taken[at + 1]]) as usize;
        let (x, y, width, height) = (word(0), word(2), word(4), word(6));
        let encoding = i32::from_be_bytes(self.taken[8..12].try_into().unwrap_or_default());
        let fits = x + width <= self.width as usize && y + height <= self.height as usize;
        let seen = match encoding {
            RAW => {
                let Some(rect) = self.take(12 + width * height * 4) else { return Ok(None) };
                if !fits {
                    return Err("the screen sent pixels outside of itself".into());
                }
                for row in 0..height {
                    let from = &rect[12 + row * width * 4..12 + (row + 1) * width * 4];
                    let at = ((y + row) * self.width as usize + x) * 4;
                    let to = &mut self.pixels[at..at + width * 4];
                    for (to, from) in to.as_chunks_mut::<4>().0.iter_mut().zip(from.as_chunks::<4>().0) {
                        *to = [from[0], from[1], from[2], 255];
                    }
                }
                Seen::Changed
            }
            COPY => {
                let Some(rect) = self.take(16) else { return Ok(None) };
                let (from_x, from_y) = (
                    u16::from_be_bytes([rect[12], rect[13]]) as usize,
                    u16::from_be_bytes([rect[14], rect[15]]) as usize,
                );
                let from_fits =
                    from_x + width <= self.width as usize && from_y + height <= self.height as usize;
                if !fits || !from_fits {
                    return Err("the screen copied pixels outside of itself".into());
                }
                let stride = self.width as usize * 4;
                let copy: Vec<u8> = (0..height)
                    .flat_map(|row| {
                        let at = (from_y + row) * stride + from_x * 4;
                        self.pixels[at..at + width * 4].to_vec()
                    })
                    .collect();
                for (row, line) in copy.chunks_exact((width * 4).max(1)).enumerate() {
                    let at = (y + row) * stride + x * 4;
                    self.pixels[at..at + width * 4].copy_from_slice(line);
                }
                Seen::Changed
            }
            DESKTOP_SIZE => {
                self.take(12);
                self.resize(width as u16, height as u16);
                Seen::Size { width: width as u16, height: height as u16, name: String::new() }
            }
            other => {
                return Err(format!("the screen sent pixels as {other}, which Crucible did not ask for"));
            }
        };
        self.rects -= 1;
        if self.rects > 0 {
            // A picture is shown once all of its rectangles are there.
            return Ok(matches!(seen, Seen::Size { .. }).then_some(seen));
        }
        self.request(true);
        Ok(Some(seen))
    }

    /// Where the pointer is, and which buttons are held: 1 left, 2 middle, 4 right, 8 and 16 the wheel.
    pub fn pointer(&mut self, x: u16, y: u16, buttons: u8) {
        if self.stage == Stage::Running {
            self.out.push(5);
            self.out.push(buttons);
            self.out.extend_from_slice(&x.min(self.width.saturating_sub(1)).to_be_bytes());
            self.out.extend_from_slice(&y.min(self.height.saturating_sub(1)).to_be_bytes());
        }
    }

    /// A key as X11 names it, see [`keysym`].
    pub fn key(&mut self, keysym: u32, down: bool) {
        if self.stage == Stage::Running {
            self.out.extend_from_slice(&[4, u8::from(down), 0, 0]);
            self.out.extend_from_slice(&keysym.to_be_bytes());
        }
    }
}

/// The X11 name of a character: Latin-1 as it is, the rest of Unicode above `0x0100_0000`.
pub fn keysym(character: char) -> u32 {
    let code = character as u32;
    if (0x20..=0x7e).contains(&code) || (0xa0..=0xff).contains(&code) { code } else { 0x0100_0000 + code }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server that wants no password and shows a 4 × 2 screen called `vm`.
    fn greeted() -> Session {
        let mut session = Session::new();
        assert!(session.feed(b"RFB 003.008\n").is_empty());
        assert_eq!(session.take_out(), b"RFB 003.008\n");
        session.feed(&[2, 2, 1]);
        assert_eq!(session.take_out(), [1]);
        session.feed(&[0, 0, 0, 0]);
        assert_eq!(session.take_out(), [1]);
        let mut init = vec![0, 4, 0, 2];
        init.extend_from_slice(&[32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0]);
        init.extend_from_slice(&[0, 0, 0, 2]);
        init.extend_from_slice(b"vm");
        // In two parts, as it may come.
        assert!(session.feed(&init[..10]).is_empty());
        assert_eq!(session.feed(&init[10..]), [Seen::Size { width: 4, height: 2, name: "vm".into() }]);
        let out = session.take_out();
        assert_eq!(out[..4], [0, 0, 0, 0]);
        assert_eq!(out[4..20], PIXEL_FORMAT);
        assert_eq!(out[20..24], [2, 0, 0, 3]);
        assert_eq!(out[36..], [3, 0, 0, 0, 0, 0, 0, 4, 0, 2]);
        session
    }

    #[test]
    fn pixels_arrive_raw_and_copied() {
        let mut session = greeted();
        assert!(session.pixels().chunks(4).all(|it| it == [0, 0, 0, 255]));
        let mut update = vec![0, 0, 0, 2];
        // One red pixel at (1, 0).
        update.extend_from_slice(&[0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0]);
        update.extend_from_slice(&[255, 0, 0, 0]);
        // Copied to (2, 1).
        update.extend_from_slice(&[0, 2, 0, 1, 0, 1, 0, 1, 0, 0, 0, 1, 0, 1, 0, 0]);
        assert_eq!(session.feed(&update), [Seen::Changed]);
        let at = |x: usize, y: usize| session.pixels()[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4].to_vec();
        assert_eq!(at(1, 0), [255, 0, 0, 255]);
        assert_eq!(at(2, 1), [255, 0, 0, 255]);
        assert_eq!(at(0, 0), [0, 0, 0, 255]);
        // Then it asks for what changes next.
        assert_eq!(session.take_out(), [3, 1, 0, 0, 0, 0, 0, 4, 0, 2]);
        // One without a width changes nothing.
        let nothing = [0, 0, 0, 1, 0, 2, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0, 0];
        assert_eq!(session.feed(&nothing), [Seen::Changed]);
        assert_eq!(session.pixels()[24..28], [255, 0, 0, 255]);
    }

    #[test]
    fn the_screen_may_change_its_size() {
        let mut session = greeted();
        let update = [0, 0, 0, 1, 0, 0, 0, 0, 0, 8, 0, 6, 0xff, 0xff, 0xff, 0x21];
        assert_eq!(session.feed(&update), [Seen::Size { width: 8, height: 6, name: String::new() }]);
        assert_eq!(session.pixels().len(), 8 * 6 * 4);
        assert_eq!(session.take_out(), [3, 1, 0, 0, 0, 0, 0, 8, 0, 6]);
    }

    #[test]
    fn a_password_or_a_refusal_ends_it_in_words() {
        let mut session = Session::new();
        session.feed(b"RFB 003.008\n");
        assert!(matches!(&session.feed(&[1, 2])[..], [Seen::Refused(said)] if said.contains("password")));
        let mut session = Session::new();
        session.feed(b"RFB 003.008\n");
        let mut refused = vec![0, 0, 0, 0, 4];
        refused.extend_from_slice(b"busy");
        assert_eq!(session.feed(&refused), [Seen::Refused("busy".into())]);
        let mut session = Session::new();
        assert!(matches!(&session.feed(b"SSH-2.0-Open")[..], [Seen::Refused(_)]));
        let mut session = greeted();
        let outside = [0, 0, 0, 1, 0, 3, 0, 0, 0, 2, 0, 1, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        assert!(matches!(&session.feed(&outside)[..], [Seen::Refused(_)]));
    }

    #[test]
    fn the_pointer_and_keys_are_sent_once_it_runs() {
        let mut session = Session::new();
        session.pointer(1, 1, 1);
        assert!(session.take_out().is_empty());
        let mut session = greeted();
        session.pointer(9, 1, 1);
        session.key(keysym('a'), true);
        assert_eq!(session.take_out(), [5, 1, 0, 3, 0, 1, 4, 1, 0, 0, 0, 0, 0, 0x61]);
        assert_eq!(keysym('ä'), 0xe4);
        assert_eq!(keysym('€'), 0x0100_20ac);
    }
}
