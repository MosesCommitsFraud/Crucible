//! Dictating into a message, with a microphone and an engine that only write down what they are asked for.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crucible_voice::microphone::Trouble;

use super::*;
use crate::voice::{Failure, Hitch, Reach, Seen, Stage, Step, Works};

#[derive(Default)]
struct Fake {
    missing: AtomicBool,
    asked: Mutex<Vec<String>>,
    /// What there is to read the next time.
    reach: Mutex<Option<Reach>>,
}

impl Fake {
    fn note(&self, what: String) {
        self.asked.lock().unwrap().push(what);
    }

    /// What was asked for since the last time.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

impl Works for Fake {
    fn installed(&self) -> bool {
        !self.missing.load(Ordering::Relaxed)
    }

    fn bytes(&self) -> u64 {
        2_400_000_000
    }

    fn download(&self, number: u64) {
        self.note(format!("download {number}"));
    }

    fn warm(&self) {}

    fn cancel(&self) {
        self.note("cancel".into());
    }

    fn record(&self, number: u64, microphone: Option<String>) {
        self.note(format!("record {number} {}", microphone.unwrap_or_default()));
    }

    fn stop(&self) {
        self.note("stop".into());
    }

    fn discard(&self) {
        self.note("discard".into());
    }

    fn hear(&self, number: u64, language: Option<&str>, samples: Arc<Vec<f32>>) {
        self.note(format!("hear {number} {} {}", language.unwrap_or("any"), samples.len()));
    }

    fn read(&self, number: u64, _: Option<&str>, from: usize) -> Option<Reach> {
        let reach = self.reach.lock().unwrap().take()?;
        self.note(format!("read {number} {from}"));
        Some(reach)
    }

    fn leave(&self, number: u64) {
        self.note(format!("leave {number}"));
    }

    fn remove(&self) {
        self.note("remove".into());
    }

    fn look(&self) {}
}

fn begin(name: &str) -> (Window, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    let works = fake.clone();
    let mut window = Window::new(|app| {
        *app = scene(name);
        app.await_voice(works);
    });
    window.settle();
    (window, fake)
}

fn step(window: &mut Window, number: u64, step: Step) {
    window.rt.update(move |app, tx| app.voice_heard(number, step, tx));
    window.settle();
}

/// Presses the button and speaks. Gives the number under which the text is awaited.
fn speak_up(window: &mut Window, fake: &Fake) -> u64 {
    window.click("/trail/voice");
    let asked = fake.asked().pop().unwrap();
    let number = asked.split(' ').nth(1).unwrap().parse().unwrap();
    assert!(asked.starts_with("record "), "{asked}");
    step(window, number, Step::Began);
    step(window, number, Step::Level(0.3));
    number
}

/// What follows once the recording was stopped.
fn hand_over(window: &mut Window, fake: &Fake, number: u64) -> u64 {
    assert_eq!(fake.asked(), ["stop"]);
    step(window, number, Step::Recorded(Arc::new(vec![0.1; 160])));
    let asked = fake.asked().pop().unwrap();
    assert!(asked.starts_with("hear ") && asked.ends_with(" 160"), "{asked}");
    asked.split(' ').nth(1).unwrap().parse().unwrap()
}

/// What the line stands for is told to those who cannot see it.
fn says(window: &Window, words: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.label.as_deref() == Some(words))
}

/// Whether the line of the loudness is there, away from the message that is dictated.
fn speaks(window: &Window) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/voice/levels"))
}

/// Whether the wave is in the message.
fn waves(window: &Window) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/composer-field/voice-wave"))
}

fn written(window: &Window) -> String {
    window.rt.state.written_text()
}

#[test]
fn what_is_said_stands_where_the_caret_is() {
    let (mut window, fake) = begin("harbor");
    window.rt.update(|app, _| {
        app.draft_mut().insert("Before.After");
        app.draft_mut().set_caret(7);
    });
    let number = speak_up(&mut window, &fake);
    assert!(waves(&window) && !speaks(&window));
    window.click("/trail/voice");
    assert!(says(&window, texts().voice_transcribing));
    let number = hand_over(&mut window, &fake, number);
    // Writing goes on meanwhile.
    window.press(Key::Text("!".into()));
    step(&mut window, number, Step::Heard(" Said this. ".into()));
    assert_eq!(written(&window), "Before.! Said this. After");
    assert_eq!(window.rt.state.voice.stage, Stage::Idle);
}

thread_local! {
    /// The clock of a test that reads. Each test has a thread of its own.
    static NOW: std::cell::Cell<u64> = const { std::cell::Cell::new(1 << 41) };
}

/// Says something more, up to that sample, and what is read of it. Gives where the reading began.
fn read(window: &mut Window, fake: &Fake, (to, last): (usize, bool), text: &str) -> String {
    let voice = window.rt.state.voice_number();
    // A reading waits a while after the one before it.
    NOW.set(NOW.get() + 10_000);
    window.rt.state.clock = || NOW.get();
    *fake.reach.lock().unwrap() = Some(Reach { to, last });
    step(window, voice, Step::Level(0.3));
    let asked = fake.asked().pop().expect("it is read");
    let (number, from) = asked.strip_prefix("read ").unwrap().split_once(' ').unwrap();
    step(window, number.parse().unwrap(), Step::Heard(text.into()));
    from.to_owned()
}

#[test]
fn words_stand_there_while_they_are_said() {
    let (mut window, fake) = begin("harbor");
    window.rt.update(|app, _| {
        app.draft_mut().insert("Before. After");
        app.draft_mut().set_caret(7);
    });
    let number = speak_up(&mut window, &fake);
    read(&mut window, &fake, (20, false), "Said dis.");
    assert_eq!(written(&window), "Before. Said dis After");
    // The next reading knows better. What was written before and after it stays.
    window.rt.update(|app, _| {
        app.draft_mut().set_caret(0);
        app.draft_mut().insert("Well: ");
    });
    read(&mut window, &fake, (40, false), "Said this, and");
    assert_eq!(written(&window), "Well: Before. Said this, and After");
    // Silence is no reason to take it away.
    read(&mut window, &fake, (50, false), "");
    assert_eq!(written(&window), "Well: Before. Said this, and After");
    window.click("/trail/voice");
    let number = hand_over(&mut window, &fake, number);
    step(&mut window, number, Step::Heard("Said this, and that.".into()));
    assert_eq!(written(&window), "Well: Before. Said this, and that. After");
    assert_eq!(window.rt.state.voice.stage, Stage::Idle);
}

#[test]
fn new_words_come_out_of_the_wave() {
    let (mut window, fake) = begin("harbor");
    let high = |window: &Window| window.rect("the field", |it| it.path.ends_with("/composer-field"))[3];
    let low = high(&window);
    let hidden = |window: &Window| {
        let app = &window.rt.state;
        app.voice.wave.hides(app.draft(), rune::Color::WHITE).len()
    };
    let number = speak_up(&mut window, &fake);
    assert!(high(&window) > low, "it has room");
    let say = |window: &mut Window, to: usize, text: &str| {
        let voice = window.rt.state.voice_number();
        NOW.set(NOW.get() + 10_000);
        window.rt.state.clock = || NOW.get();
        *fake.reach.lock().unwrap() = Some(Reach { to, last: false });
        step(window, voice, Step::Level(0.3));
        let asked = fake.asked().pop().expect("it is read");
        let number = asked.split(' ').nth(1).unwrap().parse().unwrap();
        let text = text.to_owned();
        window.rt.update(move |app, tx| app.voice_heard(number, Step::Heard(text), tx));
        window.frame();
    };
    say(&mut window, 20, "Open the");
    assert_eq!((written(&window).as_str(), hidden(&window)), ("Open the", 2));
    window.settle();
    window.settle();
    assert_eq!(hidden(&window), 0);
    // What stands there stays, whatever else is found out about it.
    say(&mut window, 40, "Open, the file");
    assert_eq!(hidden(&window), 1);
    window.settle();
    window.settle();
    assert_eq!(hidden(&window), 0);
    // It goes down after the last word, and the field is as before.
    window.click("/trail/voice");
    let number = hand_over(&mut window, &fake, number);
    step(&mut window, number, Step::Heard("Open the file now.".into()));
    window.settle();
    window.settle();
    assert!(!waves(&window) && !window.rt.state.waves());
    assert_eq!((written(&window).as_str(), high(&window)), ("Open the file now.", low));
}

#[test]
fn the_newest_word_stays_in_sight() {
    let (mut window, fake) = begin("harbor");
    speak_up(&mut window, &fake);
    let long = "One more word and then the next ".repeat(40);
    for part in [200, 600, 900, long.len()] {
        read(&mut window, &fake, (part, false), long[..part].trim());
        window.settle();
        let field = window.rect("the field", |it| it.path.ends_with("/input/scroll"));
        let words = window.rect("the words", |it| it.path.ends_with("/input/scroll/input"));
        let below = (words[1] + words[3]) - (field[1] + field[3]);
        assert!(below < 2.0, "{below} of {part} letters are below");
    }
}

#[test]
fn the_wave_moves_without_the_rest_of_the_window() {
    let mut window = Window::new(|app| *app = scene("voice-recording"));
    window.settle();
    let before = window.rt.stats.rebuilds;
    let start = Instant::now();
    window.settle();
    let built = window.rt.stats.rebuilds - before;
    println!("{built} times built, {:?} for each frame", start.elapsed() / 60);
    // The clock of the window may come round meanwhile.
    assert!(built <= 3, "{built}");
}

#[test]
fn it_is_one_step_to_undo_and_none_when_discarded() {
    let (mut window, fake) = begin("harbor");
    window.rt.update(|app, _| app.draft_mut().insert("Mine"));
    let number = speak_up(&mut window, &fake);
    read(&mut window, &fake, (20, false), "One");
    read(&mut window, &fake, (40, false), "One two");
    window.click("/trail/voice");
    let number = hand_over(&mut window, &fake, number);
    step(&mut window, number, Step::Heard("One two three.".into()));
    assert_eq!(written(&window), "Mine One two three.");
    window.rt.update(|app, _| {
        app.draft_mut().undo();
    });
    assert_eq!(written(&window), "Mine");

    speak_up(&mut window, &fake);
    read(&mut window, &fake, (20, false), "Not this");
    assert_eq!(written(&window), "Mine Not this");
    // It is a long one by the clock of the test, so it is asked first.
    window.press(Key::Escape);
    assert_eq!(written(&window), "Mine Not this");
    window.press(Key::Escape);
    window.settle();
    assert_eq!(written(&window), "Mine");
    assert_eq!(fake.asked(), ["discard"]);
}

#[test]
fn what_the_user_changes_is_not_replaced() {
    let (mut window, fake) = begin("harbor");
    let number = speak_up(&mut window, &fake);
    read(&mut window, &fake, (60, false), "Open the fiel");
    window.rt.update(|app, _| {
        let draft = app.draft_mut();
        draft.set_selection(9, 13);
        draft.insert("file");
    });
    // That was read before anybody knew. The next one begins where the words that were changed end.
    assert_eq!(read(&mut window, &fake, (80, false), "Open the fiel now"), "0");
    assert_eq!(written(&window), "Open the file");
    assert_eq!(read(&mut window, &fake, (90, false), "now"), "60");
    assert_eq!(written(&window), "Open the file now");
    // Also when it was changed just before the end.
    window.press(Key::Text("!".into()));
    window.click("/trail/voice");
    assert_eq!(fake.asked(), ["stop"]);
    step(&mut window, number, Step::Recorded(Arc::new(vec![0.1; 160])));
    let asked = fake.asked().pop().unwrap();
    assert!(asked.ends_with(" 100"), "{asked}");
    let number = asked.split(' ').nth(1).unwrap().parse().unwrap();
    step(&mut window, number, Step::Heard("now please".into()));
    let asked = fake.asked().pop().unwrap();
    assert!(asked.ends_with(" 70"), "{asked}");
    let number = asked.split(' ').nth(1).unwrap().parse().unwrap();
    step(&mut window, number, Step::Heard("Please.".into()));
    assert_eq!(written(&window), "Open the file now! Please.");
}

#[test]
fn a_long_one_is_read_piece_by_piece() {
    let (mut window, fake) = begin("harbor");
    let first = window.rt.state.open.unwrap();
    let number = speak_up(&mut window, &fake);
    read(&mut window, &fake, (100, false), "One. Two");
    // The first piece is done. What stands after it stays until it is read again.
    read(&mut window, &fake, (50, true), "One.");
    assert_eq!(written(&window), "One. Two");
    // It goes on in its thread when another one is open.
    let other = demo::voice::other(&window.rt.state);
    window.rt.update(move |app, _| app.open(other));
    window.settle();
    assert_eq!(read(&mut window, &fake, (120, false), "Two. Three"), "50");
    assert_eq!(written(&window), "");
    assert_eq!(window.rt.state.draft_of(Some(first)).unwrap(), "One. Two. Three");
    window.click("/trail/voice");
    assert_eq!(fake.asked(), ["stop"]);
    step(&mut window, number, Step::Recorded(Arc::new(vec![0.1; 160])));
    let asked = fake.asked().pop().unwrap();
    assert!(asked.ends_with(" 110"), "{asked}");
    let number = asked.split(' ').nth(1).unwrap().parse().unwrap();
    // When that fails, the words that are there stay, and it can be tried again.
    step(&mut window, number, Step::NotHeard(Failure::Text));
    assert_eq!(window.rt.state.draft_of(Some(first)).unwrap(), "One. Two. Three");
    window.click("/voice/acts/again");
    let number = fake.asked()[0].split(' ').nth(1).unwrap().parse().unwrap();
    step(&mut window, number, Step::Heard("Two. Three. Four.".into()));
    assert_eq!(window.rt.state.draft_of(Some(first)).unwrap(), "One. Two. Three. Four.");
}

#[test]
fn a_new_thread_that_was_left_fills_as_well() {
    let (mut window, fake) = begin("harbor");
    let open = window.rt.state.open.unwrap();
    window.rt.update(|app, _| app.new_thread(None));
    window.settle();
    speak_up(&mut window, &fake);
    read(&mut window, &fake, (20, false), "A new");
    window.rt.update(move |app, _| app.open(open));
    window.settle();
    read(&mut window, &fake, (40, false), "A new idea");
    assert_eq!(window.rt.state.kept_unsent()[0].text, "A new idea");
    window.rt.update(|app, _| app.leave_voice());
    assert!(window.rt.state.kept_unsent().is_empty());
}

fn loaded(part: &str) -> String {
    let size = crate::storage::bytes(2_400_000_000, texts());
    texts().voice_part.replacen("{part}", part, 1).replacen("{size}", &size, 1)
}

#[test]
fn the_first_press_downloads_and_a_second_one_records() {
    let (mut window, fake) = begin("harbor");
    fake.missing.store(true, Ordering::Relaxed);
    window.click("/trail/voice");
    window.settle();
    assert_eq!(fake.asked(), ["download 1"]);
    // At once it says what is loaded, and how much.
    assert!(window.shows(texts().voice_loading) && window.shows(&loaded("0")));
    step(&mut window, 1, Step::Came { done: 600_000_000, total: 2_400_000_000 });
    assert!(window.shows(&loaded("25")));
    window.click("/voice/acts/cancel");
    window.settle();
    assert_eq!(fake.asked(), ["cancel"]);
    assert!(!window.shows(texts().voice_loading));

    window.click("/trail/voice");
    // What is left of the first one does not count.
    step(&mut window, 1, Step::Came { done: 1, total: 2 });
    step(&mut window, 3, Step::NotInstalled(Hitch::Space(1_300_000_000)));
    assert!(window.shows(&crate::storage::bytes(1_300_000_000, texts())));
    window.click("/voice/acts/again");
    step(&mut window, 4, Step::Checking);
    assert!(window.shows(texts().voice_checking));
    fake.missing.store(false, Ordering::Relaxed);
    step(&mut window, 4, Step::Installed);
    assert!(window.shows(texts().voice_ready));
    // Nobody is recorded without a press.
    assert_eq!(fake.asked(), ["download 3", "download 4"]);
    speak_up(&mut window, &fake);
}

#[test]
fn a_long_recording_is_not_thrown_away_without_a_question() {
    let (mut window, fake) = begin("harbor");
    speak_up(&mut window, &fake);
    let Stage::Recording { since } = window.rt.state.voice.stage else { panic!("it records") };
    NOW.set(since + 12_000);
    window.rt.state.clock = || NOW.get();
    window.press(Key::Escape);
    window.settle();
    assert!(window.shows(texts().voice_discard_ask) && fake.asked().is_empty());
    window.click("/voice/acts/keep");
    window.settle();
    assert!(!window.shows(texts().voice_discard_ask) && fake.asked().is_empty());
    window.press(Key::Escape);
    window.press(Key::Escape);
    window.settle();
    assert_eq!(fake.asked(), ["discard"]);
}

#[test]
fn escape_discards_and_only_that() {
    let (mut window, fake) = begin("harbor");
    speak_up(&mut window, &fake);
    window.press(Key::Escape);
    window.settle();
    assert_eq!(fake.asked(), ["discard"]);
    assert_eq!(window.rt.state.voice.stage, Stage::Idle);

    let number = speak_up(&mut window, &fake);
    window.click("/trail/voice");
    let number = hand_over(&mut window, &fake, number);
    window.press(Key::Escape);
    assert_eq!(fake.asked(), [format!("leave {number}")]);
    step(&mut window, number, Step::Heard("Too late".into()));
    assert_eq!(written(&window), "");
}

#[test]
fn sending_waits_for_what_is_being_said() {
    let (mut window, fake) = begin("harbor");
    let number = speak_up(&mut window, &fake);
    window.press(Key::Enter);
    window.settle();
    assert!(says(&window, texts().voice_sends));
    let number = hand_over(&mut window, &fake, number);
    step(&mut window, number, Step::Heard("Go on".into()));
    // It went out: nothing is left in the field.
    assert_eq!(written(&window), "");

    // What cannot be understood sends nothing.
    window.rt.update(|app, _| app.draft_mut().insert("Half"));
    let number = speak_up(&mut window, &fake);
    window.click("/controls/send");
    let number = hand_over(&mut window, &fake, number);
    step(&mut window, number, Step::Heard(String::new()));
    assert!(window.shows(texts().voice_nothing));
    assert_eq!(written(&window), "Half");
}

#[test]
fn it_belongs_to_the_draft_it_was_begun_in() {
    let (mut window, fake) = begin("harbor");
    let first = window.rt.state.open.unwrap();
    let title = window.rt.state.state.threads[&first].title.clone();
    let number = speak_up(&mut window, &fake);
    let other = demo::voice::other(&window.rt.state);
    window.rt.update(move |app, _| app.open(other));
    window.settle();
    assert!(says(&window, &texts().voice_for.replacen("{}", &title, 1)));
    window.click("/trail/voice");
    let number = hand_over(&mut window, &fake, number);
    step(&mut window, number, Step::Heard("For the first".into()));
    assert_eq!(written(&window), "");
    assert_eq!(window.rt.state.draft_of(Some(first)).unwrap(), "For the first");
}

#[test]
fn a_new_thread_keeps_its_row_while_something_is_said_for_it() {
    let (mut window, fake) = begin("harbor");
    let open = window.rt.state.open.unwrap();
    window.rt.update(|app, _| app.new_thread(None));
    window.settle();
    let number = speak_up(&mut window, &fake);
    window.rt.update(move |app, _| app.open(open));
    window.settle();
    assert_eq!(window.rt.state.listed_unsent().len(), 1);
    // Nothing without words is kept for the next window.
    assert!(window.rt.state.kept_unsent().is_empty());
    window.click("/trail/voice");
    let number = hand_over(&mut window, &fake, number);
    step(&mut window, number, Step::Heard("A new idea".into()));
    assert_eq!(window.rt.state.kept_unsent()[0].text, "A new idea");

    // And goes when nothing comes of it.
    window.rt.update(|app, _| app.new_thread(None));
    window.settle();
    speak_up(&mut window, &fake);
    window.rt.update(move |app, _| app.open(open));
    window.rt.update(|app, _| app.leave_voice());
    window.settle();
    assert_eq!(window.rt.state.listed_unsent().len(), 1);
}

#[test]
fn a_recording_that_failed_is_tried_again_and_a_microphone_too() {
    let (mut window, fake) = begin("harbor");
    let number = speak_up(&mut window, &fake);
    window.click("/trail/voice");
    let number = hand_over(&mut window, &fake, number);
    step(&mut window, number, Step::NotHeard(Failure::Text));
    assert_eq!(window.rt.state.voice.stage, Stage::Failed(Failure::Text));
    window.click("/voice/acts/again");
    let asked = fake.asked();
    assert!(asked[0].starts_with("hear ") && asked[0].ends_with(" 160"), "{asked:?}");
    let number = asked[0].split(' ').nth(1).unwrap().parse().unwrap();
    step(&mut window, number, Step::Heard("Again".into()));
    assert_eq!(written(&window), "Again");

    window.click("/trail/voice");
    let number = fake.asked()[0].split(' ').nth(1).unwrap().parse().unwrap();
    step(&mut window, number, Step::Silent(Trouble::Blocked));
    assert!(window.shows(texts().voice_blocked) && window.shows(texts().voice_blocked_why));
    window.click("/voice/acts/again");
    assert!(fake.asked()[0].starts_with("record "));
}

#[test]
fn the_page_sets_what_is_used() {
    let (mut window, fake) = begin("harbor");
    window.rt.update(|app, tx| {
        app.show_page(Page::Voice);
        let seen = Seen { microphones: vec!["One".into(), "Two".into()], installed: true, ..Seen::default() };
        app.voice_heard(0, Step::Seen(seen), tx);
    });
    window.settle();
    window.choose("voice-microphone", 2);
    window.choose("voice-language", 2);
    let wanted = window.rt.state.kept().voice;
    let both = (Some("Two".to_owned()), Some("de".to_owned()));
    assert_eq!((wanted.microphone, wanted.language), both);
    window.click("/voice-files/act/remove");
    assert_eq!(fake.asked(), ["remove"]);
    window.rt.update(|app, _| app.close_settings());
    window.settle();
    window.click("/trail/voice");
    assert_eq!(fake.asked().pop().unwrap().split(' ').next_back(), Some("Two"));

    // Turned off, it lets go of everything and there is no button.
    window.rt.update(|app, _| app.turn_voice(false));
    window.settle();
    assert_eq!(fake.asked(), ["discard"]);
    assert!(!window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/trail/voice")));
    assert!(!window.rt.state.can_dictate());
}

#[test]
fn its_keys_begin_and_end_it() {
    let (mut window, fake) = begin("harbor");
    let mods = Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), shift: true, ..Default::default() };
    let press = |window: &mut Window| {
        window.rt.key(KeyEvent { mods, key: Key::Text("d".into()) });
        window.settle();
    };
    press(&mut window);
    let number = fake.asked()[0].split(' ').nth(1).unwrap().parse().unwrap();
    step(&mut window, number, Step::Began);
    press(&mut window);
    assert_eq!(fake.asked(), ["stop"]);
}

#[test]
fn what_is_dictated_has_a_place_of_its_own() {
    // Whatever the agent does, and what it wants to know moves up for it.
    for (name, asks) in [("voice-recording-working", false), ("voice-recording-asked", true)] {
        let mut window = Window::new(|app| *app = scene(name));
        window.settle();
        assert!(speaks(&window), "{name}");
        let rect = |end: &str| window.rect(end, |it| it.path.ends_with(end));
        let (voice, field) = (rect("/voice-line/voice-pill"), rect("/line/text/input"));
        assert!(voice[1] + voice[3] < field[1], "{name}: {voice:?} {field:?}");
        if asks {
            let question = rect("/pill-line/pill");
            assert!(question[1] + question[3] < voice[1], "{question:?} {voice:?}");
        }
        window.click("/trail/voice");
        window.settle();
        assert!(says(&window, texts().voice_transcribing), "{name}");
    }
    // It leads to the thread that it is for.
    let mut window = Window::new(|app| *app = scene("voice-recording-asked"));
    window.settle();
    let here = window.rt.state.open;
    window.click("/voice-pill/whose");
    window.settle();
    assert!(
        window.rt.state.open != here && window.rt.state.dictates_here() && waves(&window) && !speaks(&window)
    );
}

#[test]
fn a_page_without_a_field_still_says_that_somebody_listens() {
    let mut window = Window::new(|app| *app = scene("voice-recording"));
    window.settle();
    let thread = window.rt.state.open;
    let there = |window: &Window, end: &str| {
        window
            .rt
            .elements()
            .iter()
            .any(|it| !it.exiting && it.path.contains("/voice-far/") && it.path.ends_with(end))
    };
    assert!(!there(&window, "/whose"));
    window.rt.update(|app, _| app.show_page(Page::Appearance));
    window.settle();
    assert!(there(&window, "/whose") && there(&window, "/stop"));
    window.click("/voice-pill/line/whose");
    window.settle();
    assert_eq!((window.rt.state.page, window.rt.state.open), (None, thread));
    assert!(!there(&window, "/whose") && waves(&window));
    // Its end stops it, and there is nothing more to stop then.
    window.rt.update(|app, _| app.show_page(Page::Appearance));
    window.settle();
    window.click("/voice-pill/line/stop");
    window.settle();
    assert!(!there(&window, "/stop"));
}
