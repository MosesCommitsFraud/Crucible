//! The signs of programs that a folder is opened in, and of GitHub. After DevBench, see THIRD_PARTY_NOTICES.md.

use rune::{Color, El, Icon, el, icon};

/// A sign in several colours, one shape above the other.
type Painted = &'static [(&'static Icon, u32)];

macro_rules! painted {
    ($($name:ident $id:literal $view:literal [$($color:literal $body:literal)+])*) => {$(
        static $name: Painted = &[$((&Icon { name: concat!($id, $color), view: $view, body: $body }, hex($color))),+];
    )*};
}

/// `0x1879b9` from `1879b9`.
const fn hex(said: &str) -> u32 {
    let (said, mut at, mut color) = (said.as_bytes(), 0, 0);
    while at < said.len() {
        let digit = match said[at] {
            it @ b'0'..=b'9' => it - b'0',
            it => it - b'a' + 10,
        };
        color = color * 16 + digit as u32;
        at += 1;
    }
    color
}

#[rustfmt::skip]
painted! {
    EXPLORER "file-explorer-" 24.0 [
        "d99a16" r#"<path fill="currentColor" d="M2 5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2Z"/>"#
        "ffce45" r#"<path fill="currentColor" d="M2 9h20v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2Z"/>"#
        "58b8e8" r#"<path fill="currentColor" d="M8 14h8v7H8Z"/>"#
        "1879b9" r#"<path fill="currentColor" d="M10 16h4v2h-4Z"/>"#
    ]
    FINDER "finder-" 24.0 [
        "36a9f5" r#"<rect fill="currentColor" x="2" y="2" width="20" height="20" rx="4"/>"#
        "d9f1ff" r#"<path fill="currentColor" d="M13 2h5a4 4 0 0 1 4 4v12a4 4 0 0 1-4 4h-6c-1-4-1-7 0-10H9c0-4 2-8 4-10Z"/>"#
        "163a59" r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" d="M7 7v2m10-2v2M6 15c3 3 9 3 12 0"/>"#
    ]
    CODE "visual-studio-code-" 100.0 [
        "0065a9" r#"<path fill="currentColor" d="M96.461 10.796 75.857.876a6.23 6.23 0 0 0-7.107 1.207l-67.451 61.5a4.167 4.167 0 0 0 .004 6.162l5.51 5.009a4.167 4.167 0 0 0 5.32.236l81.228-61.62c2.725-2.067 6.639-.124 6.639 3.297v-.24a6.25 6.25 0 0 0-3.539-5.63Z"/>"#
        "007acc" r#"<path fill="currentColor" d="m96.461 89.204-20.604 9.92a6.229 6.229 0 0 1-7.107-1.207l-67.451-61.5a4.167 4.167 0 0 1 .004-6.162l5.51-5.009a4.167 4.167 0 0 1 5.32-.236l81.228 61.62c2.725 2.067 6.639.124 6.639-3.297v.24a6.25 6.25 0 0 1-3.539 5.63Z"/>"#
        "1f9cf0" r#"<path fill="currentColor" d="M75.858 99.126a6.232 6.232 0 0 1-7.108-1.21c2.306 2.307 6.25.674 6.25-2.588V4.672c0-3.262-3.944-4.895-6.25-2.589a6.232 6.232 0 0 1 7.108-1.21l20.6 9.908A6.25 6.25 0 0 1 100 16.413v67.174a6.25 6.25 0 0 1-3.541 5.633l-20.601 9.906Z"/>"#
    ]
}

/// The mark of 1Password.
#[rustfmt::skip]
pub static ONE_PASSWORD: Icon = Icon {
    name: "one-password",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M12 0c6.627 0 12 5.373 12 12 0 6.628-5.373 12-12 12S0 18.628 0 12C0 5.373 5.373 0 12 0m-.893 4.86c-.485 0-.727.001-.913.095a.87.87 0 0 0-.378.379c-.094.185-.095.428-.095.912v2.747c0 .12 0 .182.016.238q.02.075.065.138a1 1 0 0 0 .175.162l.695.564c.113.092.17.139.19.194a.22.22 0 0 1 0 .15c-.02.056-.077.102-.19.194l-.695.564a1 1 0 0 0-.175.162.4.4 0 0 0-.065.138 1 1 0 0 0-.016.238v6.019c0 .485 0 .728.095.913a.87.87 0 0 0 .378.378c.186.094.428.094.913.094h1.786c.485 0 .727 0 .913-.094a.87.87 0 0 0 .378-.378c.095-.185.095-.428.095-.913v-2.747c0-.12 0-.182-.016-.238a.4.4 0 0 0-.065-.138 1 1 0 0 0-.175-.162l-.695-.564c-.113-.092-.17-.138-.191-.193a.22.22 0 0 1 0-.152c.02-.055.078-.1.19-.193l.696-.564a1 1 0 0 0 .175-.162.4.4 0 0 0 .065-.138 1 1 0 0 0 .016-.238V6.246c0-.484 0-.727-.095-.912a.87.87 0 0 0-.378-.379c-.186-.094-.428-.094-.913-.094Z"/>"#,
};

/// The mark of GitHub.
#[rustfmt::skip]
pub static GITHUB: Icon = Icon {
    name: "github",
    view: 16.0,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M8 0C3.58 0 0 3.58 0 8C0 11.54 2.29 14.53 5.47 15.59C5.87 15.66 6.02 15.42 6.02 15.21C6.02 15.02 6.01 14.39 6.01 13.72C4 14.09 3.48 13.23 3.32 12.78C3.23 12.55 2.84 11.84 2.5 11.65C2.22 11.5 1.82 11.13 2.49 11.12C3.12 11.11 3.57 11.7 3.72 11.94C4.44 13.15 5.59 12.81 6.05 12.6C6.12 12.08 6.33 11.73 6.56 11.53C4.78 11.33 2.92 10.64 2.92 7.58C2.92 6.71 3.23 5.99 3.74 5.43C3.66 5.23 3.38 4.41 3.82 3.31C3.82 3.31 4.49 3.1 6.02 4.13C6.66 3.95 7.34 3.86 8.02 3.86C8.7 3.86 9.38 3.95 10.02 4.13C11.55 3.09 12.22 3.31 12.22 3.31C12.66 4.41 12.38 5.23 12.3 5.43C12.81 5.99 13.12 6.7 13.12 7.58C13.12 10.65 11.25 11.33 9.47 11.53C9.76 11.78 10.01 12.26 10.01 13.01C10.01 14.08 10 14.94 10 15.21C10 15.42 10.15 15.67 10.55 15.59C13.71 14.53 16 11.53 16 8C16 3.58 12.42 0 8 0Z"/>"#,
};

#[rustfmt::skip]
static ZED: Icon = Icon {
    name: "zed",
    view: 96.0,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M9 6a3 3 0 0 0-3 3v66H0V9a9 9 0 0 1 9-9h80.379c4.009 0 6.016 4.847 3.182 7.682L43.055 57.187H57V51h6v7.688a4.5 4.5 0 0 1-4.5 4.5H37.055L26.743 73.5H73.5V36h6v37.5a6 6 0 0 1-6 6H20.743L10.243 90H87a3 3 0 0 0 3-3V21h6v66a9 9 0 0 1-9 9H6.621c-4.009 0-6.016-4.847-3.182-7.682L52.757 39H39v6h-6v-7.5a4.5 4.5 0 0 1 4.5-4.5h21.257l10.5-10.5H22.5V60h-6V22.5a6 6 0 0 1 6-6h52.757L85.757 6H9Z"/>"#,
};

/// Higher than wide, so it stands in the middle of a square.
#[rustfmt::skip]
static CURSOR: Icon = Icon {
    name: "cursor",
    view: 532.09,
    body: r#"<path fill="currentColor" d="M490.11 125.94L277.1 2.96c-6.84-3.95-15.28-3.95-22.12,0L41.98 125.94c-5.75,3.32-9.3,9.46-9.3,16.11v247.99c0,6.65,3.55,12.79,9.3,16.11l213.01,122.98c6.84,3.95,15.28,3.95,22.12,0l213.01-122.98c5.75-3.32,9.3-9.46,9.3-16.11v-247.99c0-6.65-3.55-12.79-9.3-16.11h-.01ZM476.73 151.99l-205.63,356.16c-1.39,2.4-5.06,1.42-5.06-1.36v-233.21c0-4.66-2.49-8.97-6.53-11.31L57.55 145.67c-2.4-1.39-1.42-5.06,1.36-5.06h411.26c5.84,0,9.49,6.33,6.57,11.39h-.01Z"/>"#,
};

fn painted(layers: Painted, side: f32) -> El {
    let layer = |(glyph, color): &(&'static Icon, u32)| {
        icon(glyph, side).color(Color::srgb(*color)).absolute(0.0, 0.0)
    };
    el().size(side, side).children(layers.iter().map(layer)).a11y_hidden()
}

pub fn explorer(side: f32) -> El {
    painted(EXPLORER, side)
}

pub fn finder(side: f32) -> El {
    painted(FINDER, side)
}

pub fn code(side: f32) -> El {
    painted(CODE, side)
}

pub fn cursor(side: f32, dark: bool) -> El {
    icon(&CURSOR, side).color(Color::srgb(if dark { 0xedecec } else { 0x26251e })).a11y_hidden()
}

pub fn zed(side: f32, ink: Color) -> El {
    icon(&ZED, side).color(ink).a11y_hidden()
}
