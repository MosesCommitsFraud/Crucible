//! Turns recordings into text the way the window does, to see how good and how fast it is:
//! `cargo run -p crucible-voice --example transcribe -- FOLDER LANGUAGE FILE.wav…`. FOLDER is the `voice` folder of a
//! data folder that already has everything in it, LANGUAGE a code or `auto`. Files have one channel of 16 bit at 16 kHz.

use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use crucible_voice::client::{Client, Event, Files};
use crucible_voice::store::Store;
use crucible_voice::{RATE, catalog, worker};

fn main() {
    let given: Vec<String> = std::env::args().skip(1).collect();
    if given.first().is_some_and(|it| it == worker::ARGUMENT) {
        worker::main();
    }
    let [folder, language, files @ ..] = &given[..] else { panic!("FOLDER LANGUAGE FILE.wav…") };
    let store = Store::new(folder.into(), catalog::here().expect("there is an engine for this computer"));
    assert!(store.ready(), "nothing is installed there");
    let (send, events) = mpsc::channel();
    let files_of = Files { library: store.library(), model: store.model() };
    let client = Client::new(files_of, move |event| {
        let _ = send.send(event);
    });
    let begun = Instant::now();
    client.warm();
    let language = Some(language.as_str()).filter(|it| *it != "auto");
    for (id, file) in (1..).zip(files) {
        let samples = Arc::new(samples(Path::new(file)));
        let long = samples.len() as f32 / RATE as f32;
        let mut asked = Instant::now();
        client.hear(id, language, samples);
        loop {
            match events.recv().expect("it answers") {
                Event::Ready { backend } => {
                    println!("runs on {backend}, loaded in {:.2} s", begun.elapsed().as_secs_f32());
                    asked = Instant::now();
                }
                Event::Heard { text, .. } => {
                    let took = asked.elapsed().as_secs_f32();
                    println!("{file}: {long:.1} s in {took:.2} s, {:.3} s for each second", took / long);
                    println!("  {text}");
                    break;
                }
                Event::Failed { reason, .. } => {
                    println!("{file}: {reason}");
                    break;
                }
            }
        }
    }
    client.rest();
}

fn samples(file: &Path) -> Vec<f32> {
    let wav = std::fs::read(file).expect("the file can be read");
    let number = |at: usize| u32::from_le_bytes(wav[at..at + 4].try_into().expect("four bytes"));
    let mut at = 12;
    while &wav[at..at + 4] != b"data" {
        if &wav[at..at + 4] == b"fmt " {
            let sixteen = u16::from_le_bytes([wav[at + 22], wav[at + 23]]) == 16;
            assert!(
                wav[at + 10] == 1 && number(at + 12) == RATE as u32 && sixteen,
                "16 bit, 16 kHz, one channel"
            );
        }
        at += 8 + number(at + 4) as usize;
    }
    let sound = &wav[at + 8..wav.len().min(at + 8 + number(at + 4) as usize)];
    sound.as_chunks::<2>().0.iter().map(|it| f32::from(i16::from_le_bytes(*it)) / 32_768.0).collect()
}
