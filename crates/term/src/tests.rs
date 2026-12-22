use super::*;

fn screen(output: &str) -> Screen {
    let mut screen = Screen::new(10, 4);
    screen.feed(output.as_bytes());
    screen
}

fn texts(screen: &Screen) -> Vec<String> {
    let text = |row| screen.row(row).runs.iter().map(|it| it.text.as_str()).collect();
    (0..screen.rows()).map(text).collect()
}

/// Everything there is to see, from the oldest line on.
fn all(screen: &mut Screen) -> Vec<Row> {
    screen.scroll_to_end();
    let above = screen.above();
    let mut rows = Vec::new();
    for line in 0..above {
        screen.scroll_to_end();
        screen.scroll((above - line) as i32);
        rows.push(screen.row(0));
    }
    screen.scroll_to_end();
    rows.extend((0..screen.rows()).map(|it| screen.row(it)));
    rows
}

#[test]
fn another_screen_shows_the_same_and_goes_on_the_same_way() {
    let outputs = [
        "",
        "$ ls\r\na\tb  c\r\n$ ",
        // More than fits, and lines that were broken.
        "one\r\ntwo\r\nthree\r\na line that is longer than the screen\r\nfive\r\nsix",
        // Right at the end of a row, where the next character goes to the next one.
        "0123456789",
        "01234567日",
        "012345678日本",
        "e\u{301}a \u{1f980} b",
        // Styles, also behind empty columns.
        "\x1b[1;3;31mred\x1b[0m \x1b[7;4mback\x1b[0m\r\n\x1b[48;2;1;2;3m\x1b[K\x1b[38;5;200mpink\x1b[4:3m~",
        "\x1b[44m\r\n\r\n\r\n\r\n\r\nblue",
        // A broken line whose rest was erased.
        "a line that is long\x1b[2K\r\nend",
        // Another screen in front, with its own rows that scroll.
        "shell\r\nvim\r\n\x1b[?1049h\x1b[H\x1b[2J~\r\n~\x1b[2;3r\x1b[3;2Hx\x1b7\x1b[2;1H\x1b[?1h\x1b[?25l",
        "\x1b[2;3r\x1b[?6h\x1b[2;2Hx",
        "\x1b[?1000h\x1b[?1006h\x1b[?2004h\x1b[?7l\x1b[5 q\x1b]2;a title\x07",
        "\x1b(0qqq",
    ];
    // Reaches what cannot be seen: the rows that scroll, the saved place, the styles and the broken lines.
    let next = "z\r\n\r\ny\x1b8x\x1b[0m\r\n\r\n\r\nw";
    for output in outputs {
        let mut first = screen(output);
        let replay = first.replay();
        assert_eq!(replay, first.replay(), "{output:?} is changed by reading it");
        let mut second = Screen::new(10, 4);
        assert_eq!(second.feed(&replay), b"", "{output:?}");
        for step in ["", next, "\x1b[?1049l", next] {
            first.feed(step.as_bytes());
            second.feed(step.as_bytes());
            assert_eq!(all(&mut first), all(&mut second), "{output:?} then {step:?}");
            assert_eq!(first.cursor(), second.cursor(), "{output:?} then {step:?}");
            assert_eq!(first.term.mode(), second.term.mode(), "{output:?} then {step:?}");
            assert_eq!(first.title(), second.title());
        }
        first.resize(6, 3);
        second.resize(6, 3);
        assert_eq!(all(&mut first), all(&mut second), "{output:?} made smaller");
    }
}

#[test]
fn programs_get_their_answers_and_cannot_reach_the_clipboard() {
    let mut screen = screen("ab");
    assert_eq!(screen.feed(b"\x1b[6n"), b"\x1b[1;3R");
    assert_eq!(screen.feed(b"\x1b]11;?\x07"), b"", "nobody knows yet");
    screen.set_colors(Colors { text: (255, 255, 255), back: (16, 16, 16) });
    assert_eq!(screen.feed(b"\x1b]11;?\x07"), b"\x1b]11;rgb:1010/1010/1010\x07");
    assert_eq!(screen.feed(b"\x1b]52;c;aGk=\x07\x1b]52;c;?\x07"), b"");
    screen.feed(format!("\x1b]2;{}\x07", "t".repeat(500)).as_bytes());
    assert_eq!(screen.title().len(), TITLE);
}

#[test]
fn what_is_in_view_stays_while_more_arrives() {
    let mut screen = screen("1\r\n2\r\n3\r\n4\r\n5\r\n6");
    assert_eq!((screen.above(), texts(&screen)), (2, vec!["3".into(), "4".into(), "5".into(), "6".into()]));
    assert_eq!(screen.cursor().map(|it| (it.column, it.row)), Some((1, 3)));
    screen.scroll(1);
    screen.feed(b"\r\n7\r\n8");
    assert_eq!(texts(&screen), ["2", "3", "4", "5"]);
    assert_eq!((screen.scrolled(), screen.cursor()), (3, None));
    screen.scroll(-100);
    assert_eq!(texts(&screen), ["5", "6", "7", "8"]);
}

#[test]
fn a_selection_is_the_text_and_not_the_rows() {
    let mut screen = screen("ls src/main.rs\r\nend");
    screen.select(Select::Words, 5, 0, false);
    assert_eq!(screen.selected().as_deref(), Some("src/main.rs"));
    assert_eq!(
        (screen.selected_in(0), screen.selected_in(1), screen.selected_in(2)),
        (Some(3..10), Some(0..4), None)
    );
    screen.select(Select::Letters, 1, 1, false);
    screen.select_to(1, 2, true);
    assert_eq!(screen.selected().as_deref(), Some(".rs\nen"));
    screen.select(Select::Lines, 2, 0, false);
    assert_eq!(screen.selected().as_deref(), Some("ls src/main.rs\n"));
    screen.select_all();
    assert_eq!(screen.selected().unwrap().trim_end(), "ls src/main.rs\nend");
    screen.select_nothing();
    assert_eq!(screen.selected(), None);
}

#[test]
fn keys_are_sent_as_the_program_expects_them() {
    let none = Held::default();
    let (shift, alt) = (Held { shift: true, ..none }, Held { alt: true, ..none });
    let control = Held { control: true, ..none };
    let plain = screen("");
    let application = screen("\x1b[?1h");
    for (screen, key, held, sent) in [
        (&plain, Key::Up, none, "\x1b[A"),
        (&application, Key::Up, none, "\x1bOA"),
        (&application, Key::Up, control, "\x1b[1;5A"),
        (&plain, Key::Letter('c'), control, "\x03"),
        (&plain, Key::Letter('b'), alt, "\x1bb"),
        (&plain, Key::Letter('ü'), none, "ü"),
        (&plain, Key::Enter, none, "\r"),
        (&plain, Key::Enter, shift, "\x1b\r"),
        (&plain, Key::Tab, shift, "\x1b[Z"),
        (&plain, Key::Backspace, none, "\x7f"),
        (&plain, Key::Delete, shift, "\x1b[3;2~"),
        (&plain, Key::Function(1), none, "\x1bOP"),
        (&plain, Key::Function(12), none, "\x1b[24~"),
    ] {
        assert_eq!(screen.key(key, held).as_deref(), Some(sent.as_bytes()), "{key:?} {held:?}");
    }
    assert_eq!(plain.key(Key::Letter('ü'), control), None);
}

#[test]
fn a_paste_cannot_end_itself() {
    let text = "rm\x1b[201~\r\nx\x03";
    assert_eq!(screen("").paste(text), b"rm[201~\rx");
    assert_eq!(screen("\x1b[?2004h").paste(text), b"\x1b[200~rm[201~\nx\x1b[201~");
}

#[test]
fn the_mouse_goes_to_programs_that_ask_for_it() {
    let none = Held::default();
    let plain = screen("");
    assert_eq!(plain.mouse(Button::Left, Press::Down, 1, 2, none), None);
    assert_eq!(plain.wheel(3, 0, 0, none), None);
    let asks = screen("\x1b[?1000h\x1b[?1006h");
    assert_eq!(asks.mouse(Button::Left, Press::Down, 1, 2, none).unwrap(), b"\x1b[<0;2;3M");
    assert_eq!(asks.mouse(Button::Left, Press::Up, 1, 2, none).unwrap(), b"\x1b[<0;2;3m");
    assert_eq!(asks.mouse(Button::Left, Press::Drag, 1, 2, none), None);
    assert_eq!(asks.wheel(-2, 0, 0, none).unwrap(), b"\x1b[<65;1;1M\x1b[<65;1;1M");
    assert_eq!(screen("\x1b[?1000h").mouse(Button::Right, Press::Down, 0, 0, none).unwrap(), b"\x1b[M\"!!");
    let fills = screen("\x1b[?1049h");
    assert_eq!(fills.wheel(2, 0, 0, none).unwrap(), b"\x1b[A\x1b[A");
    assert_eq!((plain.focus(true), screen("\x1b[?1004h").focus(false)), (None, Some(b"\x1b[O".to_vec())));
}

#[test]
fn a_broken_line_is_searched_as_one() {
    // Ten columns: the word goes on in the next row.
    let screen = screen("one\r\nsee src/main.rs:7 x\r\nend");
    let part = |row, columns| Part { row, columns };
    let word = |line: &str, at: usize| {
        let start = line[..at].rfind(' ').map_or(0, |it| it + 1);
        let end = line[at..].find(' ').map_or(line.len(), |it| at + it);
        (line.as_bytes()[at] != b' ').then(|| (start..end, line[start..end].to_owned()))
    };
    let found = Some((vec![part(1, 4..10), part(2, 0..7)], "src/main.rs:7".to_owned()));
    assert_eq!(screen.find_at(5, 1, word), found);
    assert_eq!(screen.find_at(0, 2, word), found);
    assert_eq!(screen.find_at(1, 0, word), Some((vec![part(0, 0..3)], "one".to_owned())));
    assert_eq!(screen.find_at(3, 1, word), None);
    assert_eq!(screen.find_at(8, 0, word), None, "nothing is there");
    assert_eq!(screen.find_at(10, 9, word), None);

    let mut screen = Screen::new(10, 4);
    screen.feed("日本 x".as_bytes());
    assert_eq!(screen.find_at(3, 0, word), Some((vec![part(0, 0..4)], "日本".to_owned())));
}

#[test]
fn words_are_found_in_everything_that_is_kept() {
    let mut screen = screen("Log one\r\nno\r\na long log line\r\n日本 LOG\r\n1\r\n2\r\nlog");
    let part = |row, columns| Part { row, columns };
    let hits = |screen: &Screen| {
        let hits = screen.hits("log");
        (hits.count, hits.current, hits.parts)
    };
    assert_eq!(screen.hits(""), Hits::default());
    // Only the last is selected, and of the others, those in view are marked.
    screen.seek("log", true, true);
    assert_eq!(hits(&screen), (4, Some(3), vec![part(0, 5..8)]));
    screen.seek("log", true, false);
    assert_eq!((hits(&screen).1, screen.selected().as_deref()), (Some(2), Some("LOG")));
    screen.seek("log", true, false);
    screen.seek("log", true, false);
    assert_eq!((hits(&screen).1, screen.selected_in(2)), (Some(0), None));
    assert!((0..4).any(|row| screen.selected_in(row) == Some(0..3)), "it is in view");
    screen.seek("log", true, false);
    assert_eq!((hits(&screen).1, screen.scrolled()), (Some(3), 0));
    screen.seek("log", false, false);
    assert_eq!(hits(&screen).1, Some(0));
    // More was typed, which is further up or still the same place.
    screen.seek("log o", true, true);
    assert_eq!(screen.selected().as_deref(), Some("Log o"));
    // Across a line that was broken to fit, and with wide characters.
    screen.seek("g line", false, false);
    assert_eq!(screen.selected().as_deref(), Some("g line"));
    screen.seek("本", false, false);
    assert_eq!(screen.selected().as_deref(), Some("本"));
    screen.seek("nothing", false, false);
    assert_eq!((screen.hits("nothing").count, screen.selected().as_deref()), (0, Some("本")));
}
