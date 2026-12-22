//! The question where a project goes and what goes with it. Its looks are those of T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Segments, Size, Texts, ground};
use crucible_proto::IgnoredFile;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, ScrollSpec, TextStyle, col, el, icon, row, text};
use rune_kit::{Checkbox, TextInput};

use super::address::{Way, way_of};
use super::{Placing, further};
use crate::app::App;
use crate::handing::Home;
use crate::others::Thing;
use crate::reason;
use crate::settings::List;
use crate::sheet::Sheet;

pub const FOLDER: &str = "place-folder";
const WIDTH: f32 = 576.0;
const TARGETS: f32 = 200.0;
/// The list of files scrolls when it is higher.
pub(super) const HIGH: f32 = 208.0;
pub(super) const PATH: TextStyle = TextStyle { size: 12.0, line_height: 16.0, ..font::CODE };

fn size_of(bytes: u64, texts: &Texts) -> String {
    let point = texts.decimal_point;
    match bytes {
        ..1000 => format!("{bytes} B"),
        // Whole ones from ten on.
        1000..9950 => format!("{}{point}{} KB", (bytes + 50) / 1000, (bytes + 50) % 1000 / 100),
        9950..999_500 => format!("{} KB", (bytes + 500) / 1000),
        _ => format!("{}{point}{} MB", (bytes + 50_000) / 1_000_000, (bytes + 50_000) % 1_000_000 / 100_000),
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(placing) = &app.placing else { return };
    let Some(project) = app.state.projects.get(&placing.project) else { return };
    let Some((address, choice)) = app.place_from() else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let name = app.name_of(&placing.to);
    let label = |said: &str| text(said.to_owned()).key("label").font(font::UI_MEDIUM).color(t.foreground);
    let ways = choice.then(|| {
        let chosen = way_of(&address).map(|it| usize::from(it == Way::Https));
        Segments::new("way", texts.place_way, &["SSH", "HTTPS"], chosen).build(
            look,
            |app: &mut App, at, _| {
                if let Some(placing) = &mut app.placing {
                    placing.way = Some(if at == 1 { Way::Https } else { Way::Shell });
                    placing.problem = None;
                }
            },
        )
    });
    let address = text(address.clone()).key("address").font(PATH).color(t.muted_foreground).truncate();
    let over = col()
        .key("over")
        .w_full()
        .gap(6.0)
        .items_start()
        .child(label(texts.place_over))
        .children(ways)
        .child(address.max_w(WIDTH - 48.0));
    let folder = TextInput::new(&placing.folder)
        .label(texts.place_folder)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.placing {
            Some(placing) => &mut placing.folder,
            None => &mut app.list.search,
        })
        .on_change(|app: &mut App, _| {
            if let Some(placing) = &mut app.placing {
                (placing.written, placing.problem) = (true, None);
            }
        })
        .on_submit(|app: &mut App, _| app.clone_there())
        .build(&look.theme.kit)
        .key(FOLDER)
        .w_full()
        .h(32.0)
        .fill(ground(look))
        .border(1.0, t.input);
    let folder = col()
        .key("folder")
        .w_full()
        .gap(6.0)
        .child(label(&texts.place_folder_on.replacen("{}", &name, 1)))
        .child(folder);
    let problem = placing.problem.as_ref().map(|it| {
        text(it.clone()).key("problem").font(font::UI).color(t.destructive_foreground).wrap().wrap_anywhere()
    });
    let body = col()
        .w_full()
        .gap(16.0)
        .child(sides(app, placing, &project.root, look, layer))
        .child(over)
        .child(folder)
        .children(further::list(app, placing, look))
        .child(files(placing, look))
        .children(problem.map(|it| it.role("alert")));
    let back = |app: &mut App| app.placing = None;
    let act = texts.place_act.replacen("{}", &name, 1);
    // In a low window the list may be out of sight, and nothing is copied that the user does not see.
    let taken = placing.taken().into_keys().collect::<Vec<_>>();
    let cloned = app.further().into_iter().filter(|it| placing.takes(it)).map(|it| it.name);
    let cloned = cloned.collect::<Vec<_>>();
    let along = [("copies", texts.place_copies, taken), ("clones", texts.place_clones, cloned)];
    let along = along.into_iter().filter(|it| !it.2.is_empty()).map(|(key, said, all)| {
        text(said.replacen("{}", &all.join(", "), 1))
            .key(key)
            .w_full()
            .font(font::SMALL)
            .color(t.muted_foreground)
            .truncate()
            .help(all.join("\n"))
    });
    Sheet {
        key: "place-project",
        title: texts.place_title,
        why: &texts.place_why.replacen("{}", &project.name, 1),
        width: WIDTH,
        body: Some(body),
        buttons: vec![
            col().key("along").w(0.0).grow(1.0).min_w(0.0).children(along),
            Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel"),
            // Nobody agrees to files that were not listed yet.
            Button::new(&act)
                .kind(Kind::Main)
                .enabled(placing.is_listed())
                .build(look, App::clone_there)
                .key("act"),
        ],
        back,
    }
    .long(look, layer);
}

/// The two computers, with what goes from one to the other between them.
fn sides(app: &App, placing: &Placing, root: &str, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let picture = |glyph: &'static Icon| icon(glyph, 14.0).color(t.muted_foreground).a11y_hidden();
    let named = |home: &Home| {
        let name = text(app.name_of(home)).font(font::UI_MEDIUM).color(t.foreground).truncate().shrink();
        row()
            .key("name")
            .w_full()
            .h(28.0)
            .gap(6.0)
            .center_y()
            .child(picture(app.picture_of(home)))
            .child(name)
    };
    let path = |it: &str| {
        text(it.to_owned()).key("path").font(PATH).color(t.muted_foreground).truncate_middle().shrink()
    };
    let side = |key: &str, name: El, at: &str| {
        let at = row().w_full().min_w(0.0).child(path(at));
        col().key(key.to_owned()).w(0.0).grow(1.0).min_w(0.0).gap(4.0).child(name).child(at)
    };
    let source = app.home_of(Thing::Project(placing.project));
    let targets = app.could_place(placing.project);
    let target = if targets.len() > 1 {
        let names: Vec<_> = targets.iter().map(|it| app.name_of(it)).collect();
        let list = List {
            key: "place-target".into(),
            name: texts.place_target,
            choices: &names.iter().map(String::as_str).collect::<Vec<_>>(),
            chosen: targets.iter().position(|it| *it == placing.to),
            wide: TARGETS,
            picture: Some(picture(app.picture_of(&placing.to))),
        };
        list.build(app, look, layer, move |app, at, _| {
            if let Some(to) = targets.get(at) {
                app.place_on(to.clone());
            }
        })
    } else {
        named(&placing.to)
    };
    let small =
        |key: &str, it: String| text(it).key(key.to_owned()).font(font::SMALL).color(t.muted_foreground);
    let count = placing.taken().len();
    let count = if count == 0 { texts.place_no_files.to_owned() } else { (texts.place_files)(count) };
    let line = row()
        .key("arrow")
        .w_full()
        .center_y()
        .child(el().h(1.0).grow(1.0).fill(t.border))
        .child(picture(&icons::ARROW_RIGHT).ml(-4.0))
        .a11y_hidden();
    let between = col()
        .key("between")
        .w(112.0)
        .gap(2.0)
        .items_center()
        .child(small("clone", "git clone".into()))
        .child(line)
        .child(small("count", count));
    row()
        .key("sides")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(side("source", named(&source), root))
        .child(between)
        .child(side("target", target, &placing.folder.text))
}

/// Names and sizes only. What is in them is not read before the user wants them copied.
fn files(placing: &Placing, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let small = |key: &str, it: &str, ink| {
        text(it.to_owned()).key(key.to_owned()).font(font::SMALL).color(ink).wrap()
    };
    let (shown, taken) = (placing.shown(), placing.taken());
    let listed = shown.as_ref().and_then(|it| it.as_ref().ok());
    let could: Vec<_> =
        listed.iter().flat_map(|it| &it.0).filter(|it| it.bytes <= IgnoredFile::LARGEST).collect();
    let all = !could.is_empty() && could.iter().all(|it| taken.contains_key(&it.path));
    let sum: u64 = taken.values().sum();
    let count = texts.place_count.replacen("{}", &taken.len().to_string(), 1);
    let count = count.replacen("{}", &placing.total().to_string(), 1);
    let count = if sum > 0 { format!("{count} · {}", size_of(sum, texts)) } else { count };
    let every = (!could.is_empty()).then(|| {
        let words = if all { texts.place_none } else { texts.place_all };
        let button = Button::new(words).kind(Kind::Ghost).size(Size::Xs);
        let button = button.build(look, |app: &mut App| {
            if let Some(placing) = &mut app.placing {
                placing.take_all();
            }
        });
        row().gap(8.0).center_y().child(small("count", &count, t.muted_foreground)).child(button.key("every"))
    });
    let head = text(texts.place_ignored).font(font::UI_MEDIUM).color(t.foreground).grow(1.0);
    let head = row().key("head").w_full().min_h(24.0).gap(8.0).center_y().child(head).children(every);
    let search = (placing.cut() || !placing.words.text.is_empty()).then(|| {
        TextInput::new(&placing.words)
            .label(texts.place_search)
            .placeholder(texts.place_search)
            .width(None)
            .on_edit(|app: &mut App| match &mut app.placing {
                Some(placing) => &mut placing.words,
                None => &mut app.list.search,
            })
            .on_change(|app: &mut App, _| app.look_for_ignored())
            .build(&look.theme.kit)
            .key("words")
            .w_full()
            .h(28.0)
            .fill(ground(look))
            .border(1.0, t.input)
    });
    let searched = !placing.words.text.trim().is_empty();
    let list = match &shown {
        None => small("state", texts.place_looking, t.muted_foreground).role("status"),
        Some(Err(why)) => small("state", &reason::said(why, texts), t.destructive_foreground),
        Some(Ok((files, _))) if files.is_empty() => {
            let said = if searched { texts.place_no_match } else { texts.place_nothing };
            small("state", said, t.muted_foreground)
        }
        Some(Ok((files, _))) => {
            let full = taken.len() >= IgnoredFile::MOST;
            let lines = files.iter().enumerate().map(|(at, it)| {
                let on = taken.contains_key(&it.path);
                file(it, on, full && !on, at > 0, look)
            });
            col()
                .key("files")
                .w_full()
                .max_h(HIGH)
                .radius(size::CONTROL_RADIUS)
                .border(1.0, t.border)
                .padding(1.0)
                .scroll(ScrollSpec::default())
                .children(lines)
        }
    };
    let more = listed.filter(|it| it.1).map(|it| {
        small("more", &texts.place_more.replacen("{}", &it.0.len().to_string(), 1), t.muted_foreground)
    });
    col()
        .key("ignored")
        .w_full()
        .gap(6.0)
        .child(head)
        .children(search)
        .child(list)
        .children(more)
        .child(small("why", texts.place_ignored_why, t.muted_foreground))
}

fn file(file: &IgnoredFile, on: bool, full: bool, below: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let large = file.bytes > IgnoredFile::LARGEST;
    let off = large || full;
    let (path, bytes) = (file.path.clone(), file.bytes);
    let take = move |app: &mut App| {
        if let Some(placing) = &mut app.placing {
            placing.take(&path, bytes);
        }
    };
    let check = Checkbox::new(on)
        .label(file.path.clone())
        .hide_label()
        .disabled(off)
        .on_toggle(take.clone())
        .build(&look.theme.kit)
        .key("take")
        .padding(4.0)
        .mx(-4.0)
        .my(-4.0);
    let much = if large { texts.place_too_large.to_owned() } else { size_of(bytes, texts) };
    let line = row()
        .key(file.path.clone())
        .w_full()
        .min_h(size::TARGET + 4.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .border_sides([if below { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0], t.border)
        .child(check)
        .child(
            text(file.path.clone()).key("path").font(PATH).color(t.foreground).truncate().grow(1.0).shrink(),
        )
        .child(text(much).key("size").font(font::SMALL).color(t.muted_foreground));
    if off { line.opacity(0.64) } else { line.cursor(Cursor::Pointer).on_press(take) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_said_in_short() {
        let texts = &crucible_kit::ENGLISH;
        let said = [0, 999, 1000, 1449, 9949, 9950, 999_499, 999_500, 1_048_576].map(|it| size_of(it, texts));
        assert_eq!(
            said,
            ["0 B", "999 B", "1.0 KB", "1.4 KB", "9.9 KB", "10 KB", "999 KB", "1.0 MB", "1.0 MB"]
        );
    }
}
