//! Many threads at once, and how long the window takes for what it does all the time. The numbers are only
//! printed, because they belong to the computer they were measured on:
//!
//! `cargo test -p crucible-desktop --config 'profile.dev.opt-level=3' -- --ignored measures --nocapture`

use super::*;

const THREADS: usize = 8;

/// Starts one thread for each text.
fn start(window: &mut Window, texts: impl Iterator<Item = String>) -> Vec<ThreadId> {
    let begin = |text: String| {
        let before = window.rt.state.state.threads.len();
        window.new_thread();
        window.send(&text);
        window.until(|app| app.state.threads.len() == before + 1 && app.thread().is_some());
        window.rt.state.open.unwrap()
    };
    texts.map(begin).collect()
}

fn asking(step: &str) -> impl Iterator<Item = String> {
    std::iter::repeat_n(format!("ask ls\n{step}"), THREADS)
}

fn allow_all(app: &App) {
    for request in app.state.requests.values() {
        app.run(Command::Answer { thread: request.thread, request: request.id, answer: Answer::Allow });
    }
}

fn ended(app: &App, state: TurnState) -> usize {
    app.state.turns.values().filter(|it| it.state == state).count()
}

#[test]
fn eight_threads_work_at_once_and_one_stops_alone() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let words = "word ".repeat(200);
        let threads = start(&mut window, asking(&format!("say {words}")));
        window.until(|app| app.state.requests.len() == THREADS);
        assert_eq!(window.rt.state.state.turns.values().filter(|it| it.state.is_active()).count(), THREADS);

        window.rt.state.stop();
        window.until(|app| ended(app, TurnState::Stopped) == 1);
        assert_eq!(window.rt.state.state.requests.len(), THREADS - 1);
        allow_all(&window.rt.state);
        window.until(|app| ended(app, TurnState::Finished) == THREADS - 1);

        // Each has its own answer, and all of it.
        for thread in &threads[..THREADS - 1] {
            window.rt.state.open(*thread);
            window.wait("the whole answer", |window| {
                window
                    .rt
                    .elements()
                    .iter()
                    .any(|it| it.text.as_deref().is_some_and(|it| it.trim() == words.trim()))
            });
        }
        assert_eq!(window.rt.state.problem, None);
    });
}

fn keys(window: &mut Window, what: &str) {
    window.click("/line/text/input");
    window.settle();
    let key = |_| {
        let start = Instant::now();
        window.rt.key(KeyEvent::from(Key::Text("a".into())));
        window.frame();
        start.elapsed()
    };
    print(what, (0..300).map(key).collect());
}

fn print(what: &str, mut times: Vec<Duration>) {
    times.sort();
    let part = |share: f64| times[((times.len() - 1) as f64 * share) as usize].as_secs_f64() * 1000.0;
    println!(
        "{what}: 50% {:.1} ms, 95% {:.1} ms, 99% {:.1} ms, {} times",
        part(0.5),
        part(0.95),
        part(0.99),
        times.len()
    );
}

#[test]
#[ignore = "takes its time and checks nothing, start it by hand"]
fn measures_what_the_window_does_all_the_time() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let long =
            (0..60).map(|it| format!("tool cargo test {it}\nsay part {it} of the answer with `code`\n"));
        let long: String = long.collect();
        let threads = start(&mut window, (0..10).map(|it| format!("{long}say the end of {it}")));
        window.until(|app| ended(app, TurnState::Finished) == threads.len());
        window.settle();

        // From the press until the conversation is there, with the way to the daemon and back.
        let mut switch = |index: usize| {
            let index = index % threads.len();
            let end = format!("the end of {index}");
            let start = Instant::now();
            window.rt.state.open(threads[index]);
            while !window.rt.elements().iter().any(|it| it.text.as_deref() == Some(end.as_str())) {
                window.frame();
            }
            start.elapsed()
        };
        print("another thread", (0..200).map(&mut switch).collect());

        keys(&mut window, "a key");

        let longer = start(&mut window, std::iter::once(format!("{}say the end", long.repeat(10)))).len();
        let all = threads.len() + longer;
        window.until(|app| ended(app, TurnState::Finished) == all);
        window.until_shown("the end");
        keys(&mut window, "a key in a conversation ten times as long");
        window.new_thread();

        // The window shows one of them while all of them write.
        let words = "word ".repeat(300);
        start(&mut window, asking(&format!("slowly {words}")));
        window.until(|app| app.state.requests.len() == THREADS);
        allow_all(&window.rt.state);
        let mut frames = Vec::new();
        while ended(&window.rt.state, TurnState::Finished) < all + THREADS {
            let start = Instant::now();
            window.frame();
            frames.push(start.elapsed());
            // As often as a screen shows one.
            std::thread::sleep(Duration::from_secs_f64(1.0 / 60.0).saturating_sub(start.elapsed()));
        }
        print("a frame while eight threads write", frames);
    });

    for (what, changes) in [("a small one", patch(1, 200)), ("one of 20,000 lines", patch(1, 20_000))] {
        let mut window = Window::new(|app| *app = scene("changes"));
        window.settle();
        window.rt.state.review.show(Some(Changes { patch: changes, cut: false, ..Changes::default() }));
        window.command('b');
        window.settle();
        let mut scroll = |_| {
            let start = Instant::now();
            window.rt.wheel(900.0, 500.0, -240.0);
            window.frame();
            start.elapsed()
        };
        print(&format!("scrolling in changes, {what}"), (0..300).map(&mut scroll).collect());
    }

    // The list builds, lays out and draws only the rows in sight. What still grows with every thread is sorting and
    // counting them.
    for threads in [0, 100, 400, 1600] {
        let mut window = Window::new(|app| {
            *app = scene("windows");
            let one = app.thread().expect("a thread is open").clone();
            for number in 0..threads {
                let id = ThreadId::new();
                let title = format!("thread {number}");
                app.state.threads.insert(id, Thread { id, title, pinned: false, ..one.clone() });
            }
        });
        window.settle();
        let mut still = |_| {
            let start = Instant::now();
            window.frame();
            start.elapsed()
        };
        print(&format!("a frame with {threads} threads in the list"), (0..100).map(&mut still).collect());
        // What a message of an agent does: the state is another, so the view is built anew.
        let mut changed = |_| {
            let start = Instant::now();
            window.rt.update(|app, _| app.now += 1);
            window.frame();
            start.elapsed()
        };
        print(
            &format!("a frame after a change, {threads} threads in the list"),
            (0..100).map(&mut changed).collect(),
        );
    }
}

/// Every message and every turn of any thread asks which rows the list has, before and after it.
#[test]
#[ignore = "takes its time and checks nothing, start it by hand"]
fn measures_the_list_by_projects() {
    for (projects, threads) in [(5, 100), (20, 500), (50, 2000)] {
        let mut window = Window::new(|app| {
            *app = scene("windows");
            app.list.grouping = Grouping::Project;
            let one = app.thread().expect("a thread is open").clone();
            let like = app.state.projects.values().next().expect("there is a project").clone();
            let folders: Vec<_> = (0..projects).map(|_| ProjectId::new()).collect();
            for (at, id) in folders.iter().enumerate() {
                let (name, root) = (format!("project {at}"), format!("/projects/{at}"));
                app.state.projects.insert(*id, Project { id: *id, name, root, ..like.clone() });
            }
            for number in 0..threads {
                let id = ThreadId::new();
                let (title, project) = (format!("thread {number}"), Some(folders[number % projects]));
                app.state.threads.insert(id, Thread { id, title, project, pinned: false, ..one.clone() });
            }
        });
        window.settle();
        let mut changed = |_| {
            let start = Instant::now();
            window.rt.update(|app, _| app.now += 1);
            window.frame();
            start.elapsed()
        };
        let what = format!("{threads} threads in {projects} projects");
        print(&format!("a frame after a change, {what}"), (0..100).map(&mut changed).collect());
        let all: Vec<Thread> = window.rt.state.state.threads.values().cloned().collect();
        let mut seq = 1_000_000;
        let mut heard = |at: usize| {
            seq += 1;
            let event = Event::Thread(all[at % all.len()].clone());
            let start = Instant::now();
            window.rt.update(|app, _| app.happened(seq, event));
            start.elapsed()
        };
        print(&format!("a thread that changed, {what}"), (0..200).map(&mut heard).collect());
    }
}

/// What is long in a conversation is mostly one answer or something that was pasted into a message.
#[test]
#[ignore = "takes its time and checks nothing, start it by hand"]
fn measures_a_long_text() {
    let report = "## What was found\n\nA paragraph with `code` and **words** in it, and more of them so that it wraps at \
        the end of the line as most do.\n\n- one of `src/main.rs`\n- two\n\n";
    let table = "| a row | with some | words |\n";
    let line = "2026-12-26 10:00:00 INFO a line of a log that somebody pasted\n";
    let shapes: [(&str, &str, &str, &str); 4] = [
        ("an answer", "", report, ""),
        ("a table", "| a | b | c |\n|---|---|---|\n", table, ""),
        ("a block of code", "```\n", line, "```\n"),
        ("a pasted log", "", line, ""),
    ];
    for (shape, begin, part, end) in shapes {
        for size in [2, 20, 50, 100] {
            let mut window = Window::new(|app| *app = scene("windows"));
            window.settle();
            let mut item = window.rt.state.chat.items().last().expect("something was said").clone();
            let text = format!("{begin}{}{end}", part.repeat(size * 1000 / part.len()));
            item.id = crucible_proto::ItemId::new();
            item.kind = match shape {
                "a pasted log" => ItemKind::User { text, attachments: Vec::new() },
                _ => ItemKind::Text { text },
            };
            let begin = Instant::now();
            let event = crucible_proto::Event::Item(item);
            window.rt.update(|app, _| assert!(app.chat.apply(1_000_000, &event)));
            window.frame();
            println!("{shape} of {size} kB, first: {:.1} ms", begin.elapsed().as_secs_f64() * 1000.0);
            window.settle();
            let mut frame = |what: &str, change: &dyn Fn(&mut Window)| {
                let one = |_| {
                    let start = Instant::now();
                    change(&mut window);
                    window.frame();
                    start.elapsed()
                };
                print(&format!("{shape} of {size} kB, {what}"), (0..100).map(one).collect());
            };
            frame("after a change", &|window| window.rt.update(|app, _| app.now += 1));
            frame("scrolling up", &|window| window.rt.wheel(700.0, 400.0, 40.0));
            frame("scrolling down", &|window| window.rt.wheel(700.0, 400.0, -40.0));
        }
    }
}

/// A file that is read as it looks, such as a list of all changes.
#[test]
#[ignore = "takes its time and checks nothing, start it by hand"]
fn measures_a_long_text_of_a_file() {
    let part = "## 1.2.3\n\nA paragraph with `code` and **words** in it, and more of them.\n\n- one of these\n- two\n\n";
    for size in [20, 100, 500, 2000] {
        let mut window = Window::new(|app| *app = scene("file-markdown"));
        window.settle();
        let text = part.repeat(size * 1000 / part.len());
        let begin = Instant::now();
        reading::opened(&mut window, text);
        window.frame();
        println!("a file of {size} kB, first: {:.1} ms", begin.elapsed().as_secs_f64() * 1000.0);
        window.settle();
        let place = window.rect("the text", |it| it.path.ends_with("/middle"));
        let (x, y) = (place[0] + place[2] / 2.0, 400.0);
        let mut frame = |what: &str, change: &dyn Fn(&mut Window)| {
            let one = |_| {
                let start = Instant::now();
                change(&mut window);
                window.frame();
                start.elapsed()
            };
            print(&format!("a file of {size} kB, {what}"), (0..60).map(one).collect());
        };
        frame("after a change", &|window| window.rt.update(|app, _| app.now += 1));
        frame("scrolling", &|window| window.rt.wheel(x, y, -40.0));
    }
}
