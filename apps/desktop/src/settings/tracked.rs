//! The repositories of a project in its settings. The measures are those of DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size, Sunk, Tone, badge};
use crucible_proto::{FolderState, Project, ProjectFolder, TrackedFolder};
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, Tx, col, icon, row, text};
use rune_kit::TextInput;

use super::{group, line};
use crate::app::App;
use crate::others::{Thing, below};
use crate::reason::said;
use crate::sheet::Sheet;
use crate::tracked::{PATH, short};

const PLACE: TextStyle = TextStyle { size: 12.0, line_height: 18.0, ..font::CODE };
/// More folders than these are not listed.
const MOST: usize = 100;
/// The list of folders is at least and at most so high.
const HEIGHTS: (f32, f32) = (160.0, 320.0);

/// What a folder in the list does.
type Press = Box<dyn Fn(&mut App, &mut Tx)>;

pub fn section(app: &App, project: &Project, look: &Look) -> El {
    let (t, texts, id) = (&look.theme.t, look.texts, project.id);
    let listed = app.tracked.of(id);
    // What was added is known before the folders were looked at.
    let added = project.tracked.iter().map(|it| (it.clone(), None, false));
    let known = |it: &ProjectFolder| {
        (TrackedFolder { path: it.path.clone(), name: it.name.clone() }, Some(it.state), it.found)
    };
    let folders: Vec<_> = listed.map_or_else(|| added.collect(), |it| it.folders.iter().map(known).collect());
    let add = Button::new(texts.add_folder)
        .kind(Kind::Outline)
        .size(Size::Xs)
        .glyph(&icons::PLUS)
        .enabled(project.tracked.len() < TrackedFolder::MOST)
        .build(look, move |app: &mut App, tx: &mut Tx| app.add_tracked(id, tx))
        .key("add-folder");
    let machine = app.name_of(&app.others.homes.of(Thing::Project(id)));
    let head = line(look, &machine, Some(&project.root)).key("head").child(add);
    let none = folders.is_empty().then(|| {
        let said = text(texts.repositories_none).font(font::UI).color(t.muted_foreground).wrap();
        row().key("none").w_full().px(16.0).py(8.0).child(said.grow(1.0).shrink())
    });
    let rows = folders.into_iter().map(|(folder, state, found)| {
        let state = state.map(|it| match it {
            FolderState::Git => badge(look, Tone::Outline, texts.folder_git, true),
            FolderState::Plain => badge(look, Tone::Outline, texts.folder_plain, true),
            FolderState::Missing => badge(look, Tone::Warning, texts.folder_missing, true),
        });
        // One inside the project's folder is there for as long as it is on disk.
        let remove = (!found).then(|| {
            let label = texts.folder_remove_named.replacen("{}", &folder.name, 1);
            let path = folder.path.clone();
            Button::new(texts.folder_remove)
                .kind(Kind::Ghost)
                .size(Size::Xs)
                .build(look, move |app: &mut App| app.untrack(id, &path))
                .label(label)
                .key("remove")
        });
        one(&folder, project, state, remove, false, look)
    });
    let offered = listed.into_iter().flat_map(|it| &it.offered).map(|folder| {
        let label = texts.folder_add_named.replacen("{}", &folder.name, 1);
        let taken = folder.clone();
        let add = Button::new(texts.folder_add)
            .kind(Kind::Ghost)
            .size(Size::Xs)
            .build(look, move |app: &mut App| app.track(id, taken.clone()))
            .label(label)
            .key("add");
        let state = badge(look, Tone::Outline, texts.folder_listed, true);
        one(folder, project, Some(state), Some(add), true, look)
    });
    let rows = [head].into_iter().chain(none).chain(rows).chain(offered);
    group(look, "repositories", Some(texts.repositories), rows.collect())
}

fn one(
    folder: &TrackedFolder,
    project: &Project,
    state: Option<El>,
    act: Option<El>,
    faint: bool,
    look: &Look,
) -> El {
    let t = &look.theme.t;
    let ink = if faint { t.muted_foreground } else { t.foreground };
    let name = text(folder.name.clone()).font(font::UI_MEDIUM).color(ink).truncate().min_w(0.0).shrink();
    let name = row().w_full().gap(8.0).center_y().child(name).children(state);
    let place = short(&folder.path, project).to_owned();
    let place = text(place).font(PLACE).color(t.muted_foreground).truncate();
    row()
        // Parts of a key are told apart by this sign.
        .key(format!("folder-{}", folder.path.replace('/', "|")))
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .child(col().grow(1.0).min_w(0.0).gap(4.0).child(name).child(place))
        .children(act)
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(adding) = &app.tracked.adding else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let back = |app: &mut App| app.tracked.adding = None;
    let field = TextInput::new(&adding.path)
        .label(texts.folder_path)
        .placeholder("/path/to/repository")
        .width(None)
        .on_edit(|app: &mut App| match app.tracked.adding.as_mut() {
            Some(adding) => &mut adding.path,
            None => &mut app.list.search,
        })
        .on_change(|app: &mut App, _: &mut Tx| app.look_for_tracked())
        .on_submit(|app: &mut App, _| app.take_tracked())
        .build(&look.theme.kit)
        .sunk_line(look)
        .key(PATH);
    let label = text(texts.folder_path).font(font::UI_MEDIUM).color(t.foreground);
    let entry = |name: &str, press: Press| {
        row()
            .key(format!("in-{name}"))
            .w_full()
            .min_h(32.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(size::SMALL_RADIUS)
            .hover(t.muted.alpha(t.muted.a * 0.5))
            .role("button")
            .label(name.to_owned())
            .focusable(true)
            .child(icon(&icons::FOLDER, size::ICON).color(t.muted_foreground).a11y_hidden())
            .child(text(name.to_owned()).font(font::UI).color(t.foreground).truncate().min_w(0.0).shrink())
            .on_press(move |app: &mut App, tx: &mut Tx| press(app, tx))
    };
    let into = |path: String| below(&path, "");
    let known = adding.folder().and_then(|it| it.as_ref().ok());
    let up = known
        .and_then(|it| it.above.clone())
        .map(|above| entry("..", Box::new(move |app, tx| app.write_tracked(into(above.clone()), tx))));
    let names = adding.folders();
    let hidden = names.len().saturating_sub(MOST);
    let inside = names.into_iter().take(MOST).filter_map(|name| {
        let path = below(&known?.path, name);
        Some(entry(name, Box::new(move |app, tx| app.write_tracked(into(path.clone()), tx))))
    });
    let note = |words: String| {
        text(words).key("note").font(font::UI).color(t.muted_foreground).wrap().px(8.0).py(6.0)
    };
    let note = match adding.folder() {
        Some(Err(failure)) => Some(note(said(failure, texts)).role("alert")),
        None if !adding.path.text.trim().is_empty() => Some(note(texts.loading_folders.to_owned())),
        _ if hidden > 0 => Some(note(texts.folders_more.replacen("{}", &hidden.to_string(), 1))),
        _ => None,
    };
    let list = col()
        .key("folders")
        .w_full()
        .min_h(HEIGHTS.0)
        .max_h(HEIGHTS.1)
        .scroll(rune::ScrollSpec::default())
        .children(up)
        .children(inside)
        .children(note);
    let field = col().key("path").w_full().gap(6.0).child(label).child(field);
    let buttons = vec![
        Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel"),
        Button::new(texts.add_folder)
            .kind(Kind::Main)
            .enabled(adding.chosen().is_some())
            .build(look, App::take_tracked)
            .key("act"),
    ];
    Sheet {
        key: "track-folder",
        title: texts.add_folder,
        why: texts.add_folder_detail,
        width: 512.0,
        body: Some(col().w_full().gap(12.0).child(field).child(list)),
        buttons,
        back,
    }
    .bare(look, layer);
}
