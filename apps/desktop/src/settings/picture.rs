//! The dialog in which a project gets another picture: an icon, an emoji or letters. The measures are those of
//! DevBench, see tools/licenses.toml.

use crucible_kit::{Button, Kind, Look, Sunk};
use crucible_proto::{Command, ProjectIcon, ProjectId};
use crucible_theme::{HUES, font, hue_of, icon_named, icons_with, size};
use rune::{Color, Cursor, El, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{SegmentedControl, TextInput};

use super::projects::rim;
use crate::app::App;
use crate::emblem::{lettered, letters};
use crate::sheet::Sheet;

const WIDTH: f32 = 512.0;
const COLUMNS: usize = 10;
const CELL: f32 = 42.0;
/// How many icons are shown at most for what is searched.
const MOST: usize = 60;
/// Of the place with the icons, whether there are many or few.
const HIGH: f32 = 256.0;

/// Shown before something is searched.
const POPULAR: [&str; 24] = [
    "folder-code",
    "code-2",
    "terminal",
    "globe-2",
    "server",
    "database",
    "bot",
    "sparkles",
    "smartphone",
    "monitor",
    "cloud-cog",
    "package",
    "book-open",
    "flask-conical",
    "shield-check",
    "rocket",
    "gamepad-2",
    "music",
    "image",
    "shopping-bag",
    "git-branch",
    "workflow",
    "wrench",
    "layers-3",
];

/// In the order of their names in the texts.
const EMOJI: [&str; 30] = [
    "💻", "🛠️", "🚀", "🤖", "✨", "⚡", "🌐", "📱", "🖥️", "⌨️", "⚙️", "🗄️", "☁️", "📦", "📚", "🧪", "🔒",
    "🎮", "🎵", "🎬", "🖼️", "🛍️", "🔥", "💡", "🧩", "📊", "🧠", "🦄", "🐙", "🌱",
];

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Icon,
    Emoji,
    Letters,
}

const WAYS: [Way; 3] = [Way::Icon, Way::Emoji, Way::Letters];

/// What is chosen so far.
pub struct Picturing {
    project: ProjectId,
    way: Way,
    name: String,
    color: String,
    letters: TextEdit,
    emoji: String,
    search: TextEdit,
    /// Where one can put in any other emoji.
    other: TextEdit,
}

impl Picturing {
    fn new(project: ProjectId, name: &str, now: Option<&ProjectIcon>) -> Self {
        let mut it = Self {
            project,
            way: Way::Icon,
            name: POPULAR[0].into(),
            color: hue_of(name).into(),
            letters: TextEdit::new(letters(name)),
            emoji: EMOJI[0].into(),
            search: TextEdit::new(""),
            other: TextEdit::new(""),
        };
        match now {
            Some(ProjectIcon::Icon { name, color }) => (it.name, it.color) = (name.clone(), color.clone()),
            Some(ProjectIcon::Letters { text, color }) => {
                (it.way, it.letters, it.color) = (Way::Letters, TextEdit::new(text.clone()), color.clone());
            }
            Some(ProjectIcon::Emoji { emoji }) => (it.way, it.emoji) = (Way::Emoji, emoji.clone()),
            Some(ProjectIcon::File { .. }) | None => {}
        }
        it
    }

    fn signs(&self) -> Option<String> {
        let text = self.letters.text.trim().to_uppercase();
        let fits = (1..=2).contains(&text.chars().count()) && text.chars().all(char::is_alphanumeric);
        fits.then_some(text)
    }

    /// One that was put in goes before those that are offered.
    fn chosen(&self) -> String {
        first_emoji(&self.other.text).unwrap_or_else(|| self.emoji.clone())
    }

    fn made(&self) -> Option<ProjectIcon> {
        let color = self.color.clone();
        Some(match self.way {
            Way::Icon => ProjectIcon::Icon { name: self.name.clone(), color },
            Way::Letters => ProjectIcon::Letters { text: self.signs()?, color },
            Way::Emoji => ProjectIcon::Emoji { emoji: self.chosen() },
        })
    }
}

impl App {
    pub fn pick_icon(&mut self, tx: &mut Tx) {
        let Some(project) = self.scope().and_then(|it| self.state.projects.get(&it)) else { return };
        let picturing = Picturing::new(project.id, &project.name, project.icon.as_ref());
        let first = match picturing.way {
            Way::Icon => "picture-search",
            Way::Letters => "picture-letters",
            Way::Emoji => "picture-other",
        };
        self.picturing = Some(picturing);
        tx.focus_when_shown(first, false);
    }

    fn save_icon(&mut self) {
        let Some(it) = self.picturing.take_if(|it| it.made().is_some()) else { return };
        self.run(Command::SetIcon { project: it.project, icon: it.made() });
    }
}

/// Changes what is chosen, as long as the dialog is open.
fn change(app: &mut App, change: impl FnOnce(&mut Picturing)) {
    if let Some(it) = &mut app.picturing {
        change(it);
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(it) = &app.picturing else { return };
    let texts = look.texts;
    let ways = [texts.icons, "Emoji", texts.monogram];
    let ways = SegmentedControl::new(&ways, WAYS.iter().position(|way| *way == it.way))
        .key("ways")
        .label(texts.icon_type)
        .fit()
        .look(look.theme.segmented())
        .on_pick(|app: &mut App, at, _| change(app, |it| it.way = WAYS[at]))
        .build(&look.theme.kit);
    let body = col().w_full().gap(16.0).child(row().w_full().child(ways));
    let body = match it.way {
        Way::Icon => body.child(colors(it, look)).child(found(it, look)),
        Way::Letters => body.child(colors(it, look)).child(lettering(it, look)),
        Way::Emoji => body.child(emoji(it, look)),
    };
    let back = |app: &mut App| app.picturing = None;
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel");
    let save = Button::new(texts.save_icon).kind(Kind::Main).enabled(it.made().is_some());
    Sheet {
        key: "project-icon",
        title: texts.choose_project_icon,
        why: texts.choose_project_icon_detail,
        width: WIDTH,
        body: Some(body),
        buttons: vec![cancel, save.build(look, App::save_icon).key("save")],
        back,
    }
    .fill(|_, _, _| false, look, layer);
}

fn small(said: &str, look: &Look) -> El {
    let style = TextStyle { weight: font::UI_MEDIUM.weight, ..font::SMALL };
    text(said.to_owned()).font(style).color(look.theme.t.muted_foreground)
}

/// One of several things, of which one is chosen.
fn choice(key: String, name: &str, on: bool, look: &Look) -> El {
    row()
        .key(key)
        .center()
        .cursor(Cursor::Pointer)
        .role("radio")
        .label(name.to_owned())
        .checked(on)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
}

fn colors(it: &Picturing, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let hues = HUES.iter().zip(texts.hue_names.split(',')).map(|((id, color), name)| {
        let on = it.color == *id;
        let ball = el().size(16.0, 16.0).radius(8.0).fill(Color::srgb(*color));
        choice(format!("hue-{id}"), name, on, look)
            .size(24.0, 24.0)
            .radius(12.0)
            .border(1.0, if on { rim(t.foreground) } else { Color::TRANSPARENT })
            .child(ball)
            .on_press(move |app: &mut App| change(app, |it| it.color = (*id).into()))
    });
    let hues = row()
        .key("hues")
        .w_full()
        .gap(6.0)
        .flex_wrap()
        .role("radiogroup")
        .label(texts.icon_color)
        .children(hues);
    col().key("colors").w_full().gap(8.0).child(small(texts.hue, look)).child(hues)
}

fn input(edit: &TextEdit, label: &str, hint: &str, part: fn(&mut Picturing) -> &mut TextEdit) -> TextInput {
    TextInput::new(edit).label(label).placeholder(hint).width(None).on_edit(move |app: &mut App| {
        match app.picturing.as_mut() {
            Some(it) => part(it),
            None => &mut app.list.search,
        }
    })
}

/// Squares in rows of the same length.
fn squares(cells: Vec<El>) -> El {
    let mut rows = Vec::new();
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        rows.push(row().gap(4.0).children(cells.by_ref().take(COLUMNS)));
    }
    col().key("grid").w_full().padding(2.0).gap(4.0).role("radiogroup").children(rows)
}

fn square(key: String, name: &str, on: bool, look: &Look) -> El {
    let (t, calm) = (&look.theme.t, &look.theme.calm);
    choice(key, name, on, look)
        .size(CELL, CELL)
        .radius(size::SMALL_RADIUS)
        .fill(if on { calm.held } else { Color::TRANSPARENT })
        .border(1.0, if on { t.border } else { Color::TRANSPARENT })
        .hover_fill(if on { calm.held } else { calm.rest })
}

fn found(it: &Picturing, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let search = input(&it.search, texts.search_icons, texts.search_all_icons, |it| &mut it.search)
        .build(&look.theme.kit)
        .sunk_line(look)
        .key("picture-search");
    let sought = it.search.text.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-");
    let names: Vec<_> =
        if sought.is_empty() { POPULAR.to_vec() } else { icons_with(&sought).take(MOST).collect() };
    let color = look.theme.hue(&it.color);
    let cells = names.iter().filter_map(|name| {
        let glyph = icon_named(name)?;
        let picture = icon(glyph, 20.0).color(color).a11y_hidden();
        let cell = square(format!("icon-{name}"), &name.replace('-', " "), it.name == **name, look);
        let name: &'static str = name;
        Some(cell.child(picture).on_press(move |app: &mut App| change(app, |it| it.name = name.into())))
    });
    let cells: Vec<_> = cells.collect();
    let shown = if cells.is_empty() {
        let said = text(texts.no_icons).font(font::UI).color(t.muted_foreground);
        row().key("nothing").w_full().py(32.0).justify_center().child(said)
    } else {
        squares(cells)
    };
    let place = col().key("icons").w_full().h(HIGH).scroll(ScrollSpec::default()).child(shown);
    col().key("found").w_full().gap(16.0).child(search).child(place)
}

fn lettering(it: &Picturing, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let field = input(&it.letters, texts.letters, "", |it| &mut it.letters)
        .on_submit(|app: &mut App, _| app.save_icon())
        .build(&look.theme.kit)
        .sunk_line(look)
        .key("picture-letters");
    let fits = it.signs();
    let ink = if fits.is_some() { t.muted_foreground } else { t.destructive_foreground };
    let hint = text(texts.letters_hint).font(font::SMALL).color(ink);
    let shown = fits.unwrap_or_else(|| "?".into());
    let name = text(texts.letters).font(font::UI_MEDIUM).color(t.foreground);
    row()
        .key("lettering")
        .w_full()
        .py(8.0)
        .gap(16.0)
        .center_y()
        .child(lettered(shown, look.theme.hue(&it.color), 48.0))
        .child(col().grow(1.0).min_w(0.0).gap(8.0).child(name).child(field).child(hint))
}

fn emoji(it: &Picturing, look: &Look) -> El {
    let (texts, chosen) = (look.texts, it.chosen());
    let cells = EMOJI.iter().zip(texts.emoji_names.split(',')).enumerate().map(|(at, (sign, name))| {
        let picture = text(*sign).font(TextStyle::new(20.0, 400.0).lh(28.0)).a11y_hidden();
        square(format!("emoji-{at}"), name, chosen == **sign, look).child(picture).on_press(
            move |app: &mut App| change(app, |it| (it.emoji, it.other) = ((*sign).into(), TextEdit::new(""))),
        )
    });
    let other = input(&it.other, texts.other_emoji, texts.paste_emoji, |it| &mut it.other)
        .build(&look.theme.kit)
        .sunk_line(look)
        .key("picture-other");
    let other = col().key("other").w_full().gap(8.0).child(small(texts.any_emoji, look)).child(other);
    col().key("emoji").w_full().gap(16.0).child(squares(cells.collect())).child(other)
}

/// The first sign, if it is an emoji, with everything that belongs to it.
fn first_emoji(said: &str) -> Option<String> {
    let mut signs = said.trim().chars().peekable();
    let first = signs.next()?;
    let mut whole = String::from(first);
    let flag = |it: char| ('\u{1f1e6}'..='\u{1f1ff}').contains(&it);
    if flag(first) {
        whole.push(signs.next().filter(|it| flag(*it))?);
        return Some(whole);
    }
    if first.is_ascii_digit() || first == '#' || first == '*' {
        whole.extend(signs.next_if_eq(&'\u{fe0f}'));
        whole.push(signs.next_if_eq(&'\u{20e3}')?);
        return Some(whole);
    }
    if !is_emoji(first) {
        return None;
    }
    while let Some(next) = signs.next() {
        match next {
            '\u{200d}' => {
                whole.push(next);
                whole.extend(signs.next());
            }
            '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}' => whole.push(next),
            _ => break,
        }
    }
    Some(whole)
}

fn is_emoji(sign: char) -> bool {
    matches!(sign,
        '\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}' | '\u{2300}'..='\u{23ff}' | '\u{2b00}'..='\u{2bff}'
        | '\u{2190}'..='\u{21ff}' | '\u{25a0}'..='\u{25ff}' | '\u{2934}' | '\u{2935}' | '\u{a9}' | '\u{ae}'
        | '\u{203c}' | '\u{2049}' | '\u{2122}' | '\u{2139}' | '\u{3030}' | '\u{303d}' | '\u{3297}' | '\u{3299}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_emoji_is_taken_whole() {
        for whole in EMOJI.into_iter().chain(["👩🏽‍💻", "🇩🇪", "3️⃣", "🏴󠁧󠁢󠁥󠁮󠁧󠁿"])
        {
            assert_eq!(first_emoji(&format!(" {whole} more")).as_deref(), Some(whole));
        }
        for none in ["", "a🚀", "7", "ß"] {
            assert_eq!(first_emoji(none), None);
        }
    }

    #[test]
    fn everything_offered_can_be_drawn() {
        assert!(POPULAR.iter().all(|it| icon_named(it).is_some()));
        let texts = crucible_kit::Texts::of(Some("de"));
        for names in [texts.hue_names, crucible_kit::Texts::of(None).hue_names] {
            assert_eq!(names.split(',').count(), HUES.len());
        }
        for names in [texts.emoji_names, crucible_kit::Texts::of(None).emoji_names] {
            assert_eq!(names.split(',').count(), EMOJI.len());
        }
    }
}
