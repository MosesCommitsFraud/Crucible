//! What new projects and new threads start with.

use crucible_kit::{Look, field_after, ground};
use crucible_proto::{Account, Defaults, Mode};
use crucible_theme::font;
use rune::{Color, Cursor, El, FocusGroupAxis, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover, TextInput};

use super::lines::{Pick, line_with, put_back};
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
            tx.focus_when_shown(chosen, true);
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
        .h(28.0)
        .fill(ground(look))
        .border(1.0, look.theme.t.input);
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
    let folder =
        line_with(look, texts.adds_in, Some(texts.adds_in_detail), reset).key("adds-in").child(field);
    group(look, "new-projects", Some(texts.new_projects), vec![folder, hosts])
}

pub fn threads(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, start) = (look.texts, &app.state.defaults.start);
    let detail = if start.model.is_some() { texts.start_model_detail } else { texts.start_model_automatic };
    let apart = Pick {
        key: "start-apart",
        name: texts.workspace,
        detail: Some(texts.start_apart_detail),
        choices: &[texts.current_checkout, texts.new_worktree],
        chosen: Some(start.apart.unwrap_or_default().into()),
        usual: 0,
        wide: CHOICE,
        picture: None,
    };
    let apart = apart.build(app, look, layer, |app, at, _| {
        app.set_defaults(|it| it.start.apart = (at == 1).then_some(true));
    });
    let rows = vec![
        model(app, Wish::Start, ("start-model", texts.model, detail), look, layer),
        model(
            app,
            Wish::Fallback,
            ("fallback", texts.fallback_model, texts.fallback_model_detail),
            look,
            layer,
        ),
        mode(app, look, layer),
        apart,
    ];
    group(look, "new-threads", Some(texts.new_threads), rows)
}

fn model(
    app: &App,
    wish: Wish,
    (key, name, detail): (&'static str, &str, &str),
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let set = app.default_model(wish).is_some();
    let reset = set.then(|| put_back(look, move |app, _| app.choose_default(wish, None)));
    let (button, told) = match wish {
        Wish::Fallback => ("fallback-model", "fallback-told"),
        _ => ("start-model-field", "start-told"),
    };
    let none = (wish == Wish::Fallback && !set).then_some(texts.no_model);
    let field = model_field(app, wish, (button, name), none, look, layer);
    let field = field.unwrap_or_else(|| {
        text(texts.nobody_ready).key("nobody").font(font::UI).color(t.muted_foreground).truncate()
    });
    let told = none.is_none().then(|| traits(app, wish, (told, name), look, layer)).flatten();
    // The model is saved, but nobody is there to run it.
    let gone =
        app.default_model(wish).filter(|_| picked(app, wish).is_none_or(|it| !stands(app, wish, it.0)));
    let gone =
        gone.map(|_| text(texts.start_model_gone).font(font::SMALL).color(t.warning_foreground).key("gone"));
    let line = line_with(look, name, Some(detail), reset)
        .child(row().key("fields").gap(6.0).center_y().flex_wrap().justify_end().child(field).children(told));
    match gone {
        Some(gone) => col().key(key).w_full().child(line).child(row().px(16.0).pb(12.0).child(gone.wrap())),
        None => line.key(key),
    }
}

/// Whether what is shown for a wish is what was set, and can work.
fn stands(app: &App, wish: Wish, account: &Account) -> bool {
    app.default_model(wish).is_some_and(|it| it.account == account.id) && account.problem.is_none()
}

/// What agents may do in a new thread, each with what it means.
fn mode(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    /// Of the list, and of a line in it.
    const WIDE: f32 = 372.0;
    const HIGH: f32 = 46.0;
    let (t, texts) = (&look.theme.t, look.texts);
    let now = app.state.defaults.start.mode.unwrap_or_default();
    let reset = (now != Mode::default())
        .then(|| put_back(look, |app, _| app.set_defaults(|it| it.start.mode = None)));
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
            let (name, detail) = modes::mode(mode, texts);
            let name = text(name).font(font::UI_MEDIUM).color(t.foreground).truncate().shrink();
            let detail = text(detail).font(font::SMALL).color(t.muted_foreground).truncate();
            col()
                .key(key_of(mode))
                .w_full()
                .h(HIGH)
                .px(8.0)
                .justify_center()
                .radius(4.0)
                .fill(if mode == now { t.accent } else { Color::TRANSPARENT })
                .hover(t.accent)
                .cursor(Cursor::Pointer)
                .role("option")
                .label(modes::mode(mode, texts).0)
                .a11y_selected(mode == now)
                .focusable(true)
                .no_focus_ring()
                .focus_highlight(t.accent)
                .child(row().key("name").h(20.0).gap(6.0).center_y().child(sign(mode)).child(name))
                .child(detail)
                .on_press(move |app: &mut App| {
                    app.popped = None;
                    app.set_defaults(|it| it.start.mode = (mode != Mode::default()).then_some(mode));
                })
        });
        let all = col().key("modes").w_full().role("listbox").label(texts.permissions).focus_group();
        popover =
            popover.child(all.focus_group_axis(FocusGroupAxis::Vertical).no_focus_follows().children(lines));
    }
    let field = popover.build(&look.theme.kit, layer);
    line_with(look, texts.permissions, Some(texts.start_mode_detail), reset).key("mode").child(field)
}
