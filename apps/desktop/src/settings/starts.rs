//! What new projects and new threads start with.

use crucible_kit::{Look, Sunk, field_after};
use crucible_proto::{Chosen, Defaults, Mode, Start};
use crucible_theme::{font, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover, TextInput};

use super::lines::{Pick, held, line_with, put_back};
use super::scope::Origin;
use super::{group, setting};
use crate::app::App;
use crate::modes;
use crate::picker::{Wish, model_field, picked, traits};

/// Of the field with the folder.
const FOLDER: f32 = 288.0;
const CHOICE: f32 = 160.0;
const MODE: &str = "start-mode";

impl App {
    /// Opens a small window of the settings below its button, or closes it. The keyboard goes to what is `chosen`.
    pub fn pop(&mut self, key: &'static str, chosen: String, tx: &mut Tx) {
        self.popped = (self.popped != Some(key)).then_some(key);
        if self.popped.is_some() {
            tx.focus_when_shown(chosen, tx.focus_visible());
        }
    }
}

pub fn projects(app: &App, look: &Look) -> El {
    let (texts, now) = (look.texts, &app.state.defaults);
    let back = |app: &mut App, _: &mut Tx| {
        app.set_defaults(|it| it.folder = String::new());
        app.folder = rune::TextEdit::new("");
    };
    let reset = (!now.folder.is_empty()).then(|| put_back(look, back));
    let field = TextInput::new(&app.folder)
        .label(texts.adds_in)
        .placeholder("~/")
        .on_edit(|app: &mut App| &mut app.folder)
        .on_submit(|app: &mut App, _| app.keep_folder())
        .build(&look.theme.kit)
        .key("folder")
        .w(FOLDER)
        .sunk_line(look);
    // What was typed counts as soon as one is somewhere else.
    let field =
        row().key("field").child(field).on_focus_within_change(|app: &mut App, within, _: &mut Tx| {
            if !within {
                app.keep_folder();
            }
        });
    let hosts = setting(
        look,
        "by-host",
        texts.clones_by_host,
        Some(texts.clones_by_host_detail),
        &[texts.off, texts.on],
        (Some(now.by_host.into()), Some(Defaults::default().by_host.into())),
        |app, at, _| app.set_defaults(|it| it.by_host = at == 1),
    );
    let folder = line_with(look, texts.adds_in, Some(texts.adds_in_detail), reset)
        .key("adds-in")
        .child(held(look, field));
    group(look, "new-projects", Some(texts.new_projects), vec![folder, hosts])
}

/// `fixed` is for what a project cannot do differently.
pub fn threads(app: &App, look: &Look, fixed: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let rows = vec![
        model(app, Wish::Start, look, layer),
        model(app, Wish::Fallback, fixed, layer),
        mode(app, look, layer),
        apart(app, look, layer),
    ];
    group(look, "new-threads", Some(texts.new_threads), rows)
}

/// Where new threads start.
pub fn apart(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, defaults) = (look.texts, &app.state.defaults);
    let choices = [texts.current_checkout, texts.new_worktree];
    let said = |it: Option<bool>| it.map(|it| choices[usize::from(it)].to_owned());
    let own = app.own_start();
    let origin = Origin {
        key: "origin-apart",
        own: said(own.as_ref().and_then(|it| it.apart)),
        all: said(defaults.start.apart),
        usual: choices[0].to_owned(),
        others: app.others_say(&defaults.projects, |it| said(it.apart)),
        clear: |app| each(app, |it| it.apart = None),
    };
    let set = own.as_ref().map_or(defaults.start.apart, |it| it.apart).is_some();
    let detail = if own.is_some() { texts.start_apart_here } else { texts.start_apart_detail };
    let field = Pick {
        key: "start-apart",
        name: texts.workspace,
        detail: None,
        choices: &choices,
        chosen: Some(defaults.start(app.scope()).apart.unwrap_or_default().into()),
        usual: 0,
        wide: CHOICE,
        picture: None,
    };
    let field = field.field(app, look, layer, |app: &mut App, at, _| {
        let own = app.scope().is_some();
        app.change_start(|it| it.apart = (own || at == 1).then_some(at == 1));
    });
    let signs = signs(app, look, layer, origin, set, |it| it.apart = None);
    line_with(look, texts.workspace, Some(detail), Some(signs)).key("start-apart").hover_group().child(field)
}

fn each(app: &mut App, change: fn(&mut Start)) {
    app.set_defaults(|it| it.projects.values_mut().for_each(change));
}

/// Where a value comes from, and the way back to the one that would be there without it.
fn signs(
    app: &App,
    look: &Look,
    layer: &mut Vec<El>,
    origin: Origin,
    set: bool,
    clear: fn(&mut Start),
) -> El {
    let reset = set.then(|| put_back(look, move |app, _| app.change_start(clear)));
    row().key("signs").gap(6.0).center_y().child(origin.sign(app, look, layer)).children(reset)
}

/// How a model is called, also one that is gone.
pub(super) fn called(app: &App, it: &Chosen) -> String {
    let all = app.accounts_here().iter().chain(&app.generators.accounts);
    let account = all.into_iter().find(|account| account.id == it.account);
    let model = account.and_then(|account| account.models.iter().find(|model| model.id == it.model));
    model.map_or_else(|| it.model.clone(), |it| it.name.clone())
}

/// The model for a wish, with what it is told.
pub fn model(app: &App, wish: Wish, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts, defaults) = (&look.theme.t, look.texts, &app.state.defaults);
    let set = app.default_model(wish).is_some();
    let (key, name, detail) = match wish {
        Wish::Writer => ("writer-model", texts.writer_model, texts.writer_model_detail),
        Wish::Fallback => ("fallback", texts.fallback_model, texts.fallback_model_detail),
        _ if app.scope().is_some() => ("start-model", texts.model, texts.start_model_here),
        _ if set => ("start-model", texts.model, texts.start_model_detail),
        _ => ("start-model", texts.model, texts.start_model_automatic),
    };
    let reset = if wish.writes() {
        Some(super::writing::model_signs(app, wish, look, layer))
    } else if wish == Wish::Fallback {
        set.then(|| put_back(look, move |app, _| app.choose_default(wish, None)))
    } else {
        let own = app.own_start();
        let set = own.as_ref().map_or(defaults.start.model.is_some(), |it| it.model.is_some());
        let origin = Origin {
            key: "origin-model",
            own: own.and_then(|it| it.model).map(|it| called(app, &it)),
            all: defaults.start.model.as_ref().map(|it| called(app, it)),
            usual: texts.chosen_by_itself.to_owned(),
            others: app.others_say(&defaults.projects, |it| it.model.as_ref().map(|it| called(app, it))),
            clear: |app| each(app, |it| it.model = None),
        };
        Some(signs(app, look, layer, origin, set, |it| it.model = None))
    };
    let said = if wish.writes() { texts.writer_gone } else { texts.start_model_gone };
    // The model is saved, but nobody is there to run it.
    let gone = app.default_model(wish).filter(|it| !stands(app, wish, it));
    let gone = gone.map(|_| text(said).font(font::SMALL).color(t.warning_foreground).key("gone"));
    let fields = held(look, fields(app, wish, name, look, layer).gap(6.0));
    let line = line_with(look, name, Some(detail), reset).hover_group().child(fields);
    match gone {
        Some(gone) => col().key(key).w_full().child(line).child(row().px(16.0).pb(12.0).child(gone.wrap())),
        None => line.key(key),
    }
}

/// The model for a wish and what it is told, each as a button that opens the choices.
pub(super) fn fields(app: &App, wish: Wish, name: &str, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let (button, told) = match wish {
        Wish::Fallback => ("fallback-model", "fallback-told"),
        Wish::Writer => ("writer-model-field", "writer-told"),
        Wish::ForgeWriter => ("forge-writer-field", "forge-writer-told"),
        Wish::GuideWriter => ("guide-writer-field", "guide-writer-told"),
        Wish::Message | Wish::Start => ("start-model-field", "start-told"),
    };
    let nobody = wish == Wish::Fallback || wish.writes() && app.writer(wish).is_none();
    let none = (nobody && app.default_model(wish).is_none()).then_some(texts.no_model);
    let field = model_field(app, wish, (button, name), none, look, layer).unwrap_or_else(|| {
        let nobody = if wish.writes() { texts.no_writers } else { texts.nobody_ready };
        text(nobody).key("nobody").font(font::UI).color(look.theme.t.muted_foreground).truncate()
    });
    let told = none.is_none().then(|| traits(app, wish, (told, name), look, layer)).flatten();
    row().key("fields").center_y().flex_wrap().justify_end().child(field).children(told)
}

/// Whether what was set for a wish can work.
fn stands(app: &App, wish: Wish, set: &Chosen) -> bool {
    if wish.writes() {
        return app.writer(wish).is_some_and(|it| (&it.account, &it.model) == (&set.account, &set.model));
    }
    picked(app, wish).is_some_and(|it| it.0.id == set.account && it.0.problem.is_none())
}

/// What agents may do in a new thread, each with what it means.
pub fn mode(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    /// Of the list, and of a line in it.
    const WIDE: f32 = 372.0;
    const HIGH: f32 = 46.0;
    let (t, texts) = (&look.theme.t, look.texts);
    let (defaults, own) = (&app.state.defaults, app.own_start());
    let now = defaults.start(app.scope()).mode.unwrap_or_default();
    let said = |it: Mode| modes::mode(it, texts).0.to_owned();
    let origin = Origin {
        key: "origin-mode",
        own: own.as_ref().and_then(|it| it.mode).map(said),
        all: defaults.start.mode.map(said),
        usual: said(Mode::default()),
        others: app.others_say(&defaults.projects, |it| it.mode.map(said)),
        clear: |app| each(app, |it| it.mode = None),
    };
    let set = own.as_ref().map_or(defaults.start.mode, |it| it.mode).is_some();
    let detail = if own.is_some() { texts.start_mode_here } else { texts.start_mode_detail };
    let signs = signs(app, look, layer, origin, set, |it| it.mode = None);
    let open = app.popped == Some(MODE);
    let key_of = |mode: Mode| format!("{MODE}-{mode:?}").to_lowercase();
    let sign = |mode| icon(modes::sign(mode), 14.0).color(t.muted_foreground).a11y_hidden();
    let name = modes::mode(now, texts).0;
    // What is beside the words, and how wide it gets at most.
    let words = rune::text::measure(name, &[], font::UI, None).0.ceil() + 60.0;
    let face = field_after(look, Some(sign(now)), name, words.clamp(CHOICE, 320.0), open)
        .key(MODE)
        .role("combobox")
        .label(format!("{}: {name}", texts.permissions))
        .expanded(open)
        .focusable(true)
        .on_press(move |app: &mut App, tx: &mut Tx| app.pop(MODE, key_of(now), tx));
    let mut popover = Popover::new("start-modes")
        .trigger(face)
        .label(texts.permissions)
        .open(open)
        .placement(Placement::BottomEnd)
        .padding(5.0)
        .width(WIDE)
        .on_close(|app: &mut App| app.popped = None);
    if open {
        let lines = modes::ALL.map(|mode| {
            let calm = &look.theme.calm;
            let near = if mode == now { calm.held } else { calm.rest };
            let (name, detail) = modes::mode(mode, texts);
            let name = text(name).font(font::UI_MEDIUM).color(t.foreground).truncate().shrink();
            let detail = text(detail).font(font::SMALL).color(t.muted_foreground).truncate();
            col()
                .key(key_of(mode))
                .w_full()
                .h(HIGH)
                .px(8.0)
                .justify_center()
                .radius(size::CONTROL_RADIUS)
                .fill(if mode == now { calm.rest } else { Color::TRANSPARENT })
                .hover_fill(near)
                .cursor(Cursor::Pointer)
                .role("option")
                .label(modes::mode(mode, texts).0)
                .a11y_selected(mode == now)
                .focusable(true)
                .no_focus_ring()
                .focus_highlight(near)
                .child(row().key("name").h(20.0).gap(6.0).center_y().child(sign(mode)).child(name))
                .child(detail)
                .on_press(move |app: &mut App| {
                    app.popped = None;
                    let own = app.scope().is_some();
                    app.change_start(|it| it.mode = (own || mode != Mode::default()).then_some(mode));
                })
        });
        let all = col().key("modes").w_full().role("listbox").label(texts.permissions).focus_group();
        popover =
            popover.child(all.focus_group_axis(FocusGroupAxis::Vertical).no_focus_follows().children(lines));
    }
    let field = popover.build(&look.theme.kit, layer);
    line_with(look, texts.permissions, Some(detail), Some(signs)).key("mode").hover_group().child(field)
}
