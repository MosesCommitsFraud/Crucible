use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::worker::serve;
use crate::worker::tests::{Fake, speech};

/// How the fake process behaves.
#[derive(Clone, Copy, PartialEq)]
enum Gpu {
    Works,
    DoesNotLoad,
    Crashes,
    /// Loads, and breaks down with the first recording.
    Breaks,
    NothingWorks,
}

fn client(gpu: Gpu, idle: Duration) -> (Client, Receiver<Event>, Arc<AtomicUsize>) {
    let started = Arc::new(AtomicUsize::new(0));
    let count = started.clone();
    let start = move || {
        count.fetch_add(1, Ordering::SeqCst);
        let (requests, requests_out) = io::pipe()?;
        let (answers, mut answers_in) = io::pipe()?;
        std::thread::spawn(move || {
            serve(requests, &mut answers_in, |load, _| {
                let Request::Load { cpu, .. } = load else { panic!("nothing to load") };
                match gpu {
                    Gpu::NothingWorks => Err("no engine".to_owned()),
                    Gpu::DoesNotLoad if !cpu => Err("no driver".to_owned()),
                    Gpu::Crashes if !cpu => {
                        // As if the process was gone.
                        std::panic::resume_unwind(Box::new(()))
                    }
                    _ => Ok(Fake {
                        backend: if cpu { "cpu" } else { "vulkan" },
                        most: usize::MAX,
                        broken: gpu == Gpu::Breaks && !cpu,
                    }),
                }
            })
        });
        Ok(Link {
            requests: Box::new(requests_out),
            answers: Box::new(answers),
            end: Box::new(|| ()),
            last_words: Arc::default(),
        })
    };
    let (send, events) = mpsc::channel();
    let files = Files { library: "library".into(), model: "model".into() };
    let tell = Box::new(move |it| {
        let _ = send.send(it);
    });
    (Client::with(files, Box::new(start), idle, tell), events, started)
}

fn next(events: &Receiver<Event>) -> Event {
    events.recv_timeout(Duration::from_secs(20)).unwrap()
}

fn ready(backend: &str) -> Event {
    Event::Ready { backend: backend.into() }
}

fn text(event: Event) -> (u64, String) {
    let Event::Heard { id, text } = event else { panic!("{event:?}") };
    (id, text)
}

#[test]
fn hears_one_recording_after_the_other_with_one_process() {
    let (client, events, started) = client(Gpu::Works, IDLE);
    client.warm();
    assert_eq!(next(&events), ready("vulkan"));
    for id in 1..3 {
        client.hear(id, Some("en"), Arc::new(speech(2)));
        assert_eq!(text(next(&events)).0, id);
    }
    assert_eq!(started.load(Ordering::SeqCst), 1);
}

#[test]
fn goes_on_without_the_graphics_card() {
    for (gpu, before) in [(Gpu::DoesNotLoad, 0), (Gpu::Crashes, 0), (Gpu::Breaks, 1)] {
        let (client, events, started) = client(gpu, IDLE);
        client.hear(1, None, Arc::new(speech(2)));
        for _ in 0..before {
            assert_eq!(next(&events), ready("vulkan"));
        }
        assert_eq!(next(&events), ready("cpu"));
        assert_eq!(text(next(&events)).0, 1);
        assert_eq!(started.load(Ordering::SeqCst), 2);
    }
}

#[test]
fn gives_up_when_nothing_works_and_tries_again_with_the_next() {
    let (client, events, started) = client(Gpu::NothingWorks, IDLE);
    for id in 1..3 {
        client.hear(id, None, Arc::new(speech(1)));
        assert_eq!(next(&events), Event::Failed { id, reason: "no engine".into() });
        assert_eq!(started.load(Ordering::SeqCst), id as usize * 2);
    }
}

#[test]
fn lets_go_of_the_process_when_it_is_not_used() {
    let (client, events, started) = client(Gpu::Works, Duration::from_millis(20));
    client.hear(1, None, Arc::new(speech(1)));
    assert_eq!(next(&events), ready("vulkan"));
    text(next(&events));
    std::thread::sleep(Duration::from_millis(200));
    client.hear(2, None, Arc::new(speech(1)));
    assert_eq!(next(&events), ready("vulkan"));
    assert_eq!(text(next(&events)).0, 2);
    assert_eq!(started.load(Ordering::SeqCst), 2);
    client.rest();
}

#[test]
fn a_recording_that_was_left_says_nothing() {
    let (client, events, _) = client(Gpu::Works, IDLE);
    client.hear(1, None, Arc::new(speech(1)));
    client.leave(1);
    client.hear(2, None, Arc::new(speech(1)));
    assert_eq!(next(&events), ready("vulkan"));
    assert_eq!(text(next(&events)).0, 2);
    assert!(events.recv_timeout(Duration::from_millis(50)).is_err());
}
