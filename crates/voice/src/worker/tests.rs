use super::*;

/// Says how long each piece was, in tenths of a second, and does not get to the end of long ones.
pub struct Fake {
    pub backend: &'static str,
    pub most: usize,
    pub broken: bool,
}

impl Recognize for Fake {
    fn longest(&self) -> usize {
        35 * RATE
    }

    fn backend(&self) -> &str {
        self.backend
    }

    fn run(&mut self, samples: &[f32], language: Option<&str>) -> Result<Heard, RunError> {
        if self.broken {
            return Err(RunError::Broken("no memory".into()));
        }
        let text = format!("Um, {}", samples.len() * 10 / RATE);
        Ok(Heard { text, language: language.map(str::to_owned), whole: samples.len() <= self.most })
    }
}

/// Something that counts as speech.
pub fn speech(seconds: usize) -> Vec<f32> {
    let at = |it: usize| it as f32 / RATE as f32;
    (0..seconds * RATE).map(|it| (at(it) * 1_300.0).sin() * 0.3 * (at(it) * 12.0).sin().max(0.0)).collect()
}

fn text(engine: &mut Fake, samples: &[f32]) -> Result<String, RunError> {
    transcribe(engine, samples, Some("en"), &AtomicBool::new(false))
}

#[test]
fn long_recordings_go_in_pieces_and_silence_not_at_all() {
    let mut fake = Fake { backend: "cpu", most: usize::MAX, broken: false };
    let whole = text(&mut fake, &speech(70)).unwrap();
    let pieces: Vec<usize> = whole.split(' ').map(|it| it.parse().unwrap()).collect();
    assert!(pieces.len() == 3 && pieces.iter().all(|it| (100..=300).contains(it)), "{whole}");
    assert_eq!(text(&mut fake, &vec![0.0; RATE * 60]), Ok(String::new()));

    // What was too much is tried again in halves.
    fake.most = 12 * RATE;
    let halves = text(&mut fake, &speech(20)).unwrap();
    assert!(halves.split(' ').all(|it| it.parse::<usize>().unwrap() <= 120), "{halves}");
    // And taken as it is when it is short.
    fake.most = 0;
    assert_eq!(text(&mut fake, &speech(2)).unwrap().split(' ').count(), 1);
}

#[test]
fn answers_are_found_between_what_others_print() {
    let mut out = b"driver: hello ".to_vec();
    let answer = Answer::Text { id: 3, text: "Zwei\nZeilen".into() };
    answer.write(&mut out).unwrap();
    let out = String::from_utf8(out).unwrap();
    let read: Vec<Answer> = out.lines().filter_map(Answer::read).collect();
    assert_eq!(read, [answer]);
}

#[test]
fn a_recording_nobody_waits_for_is_left() {
    let mut requests = Vec::new();
    let load = Request::Load { library: "a".into(), model: "b".into(), cpu: true, threads: 1 };
    load.write(&mut requests).unwrap();
    for id in [1, 2] {
        let samples = speech(2);
        Request::Hear { id, language: None, samples: samples.len() }.write(&mut requests).unwrap();
        write_samples(&samples, &mut requests).unwrap();
        if id == 1 {
            Request::Stop { id }.write(&mut requests).unwrap();
        }
    }
    let mut out = Vec::new();
    // Loading takes until all of it was read.
    serve(io::Cursor::new(requests), &mut out, |_, stop| {
        while !stop.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        Ok(Fake { backend: "cpu", most: usize::MAX, broken: false })
    })
    .unwrap();
    let out = String::from_utf8(out).unwrap();
    let ids: Vec<u64> = out
        .lines()
        .filter_map(Answer::read)
        .filter_map(|it| if let Answer::Text { id, .. } = it { Some(id) } else { None })
        .collect();
    assert_eq!(ids, [2]);
}
