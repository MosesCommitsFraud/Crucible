//! Where messages are written, with what the agent may do and which model it uses.

use crucible_kit::{Look, Texts};
use crucible_proto::{Mode, Queued};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, col, icon, row, spacer, text};
use rune_kit::{Select, SelectOption, TextArea};

use crate::app::App;
use crate::sidebar::project_name;

const MODES: [(Mode, &str); 5] = [
    (Mode::Supervised, "supervised"),
    (Mode::AcceptEdits, "accept_edits"),
    (Mode::ReadOnly, "read_only"),
    (Mode::Automatic, "automatic"),
    (Mode::Full, "full"),
];

pub fn composer(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let working = app.open.is_some() && app.chat.working();
    let input = TextArea::new(app.draft())
        .plain()
        .label(texts.message)
        .placeholder(texts.message)
        .auto_grow(1, 10)
        .width(None)
        .on_edit(App::draft_mut)
        .on_submit(|app: &mut App, _| app.send())
        .build(&theme.kit)
        .key("input");
    let send = round(&icons::ARROW_UP, if working { texts.queue } else { texts.send }, app.can_send(), look)
        .key("send")
        .on_press(|app: &mut App| app.send());
    let stop = round(&icons::PLAYER_STOP_FILLED, texts.stop, true, look)
        .key("stop")
        .on_press(|app: &mut App| app.stop());
    let place = match app.open {
        None => project_name(app, app.project()).or(Some(texts.add_project)),
        Some(_) => None,
    };
    let actions = row()
        .key("actions")
        .w_full()
        .gap(4.0)
        .center_y()
        .child(modes(app, look, layer))
        .children(models(app, look, layer))
        .child(spacer())
        .children(place.map(|it| {
            row()
                .key("place")
                .gap(5.0)
                .px(6.0)
                .center_y()
                .child(icon(&icons::FOLDER, 14.0).color(theme.muted).a11y_hidden())
                .child(text(it.to_owned()).font(font::SMALL).color(theme.muted))
        }))
        .children((working && !app.can_send()).then_some(stop))
        .children((!working || app.can_send()).then_some(send));
    let queue = app.thread().map(|it| it.queue.as_slice()).unwrap_or_default();
    col().key("composer").w_full().gap(6.0).children(queue.iter().map(|it| queued(it, look))).child(
        col()
            .key("box")
            .w_full()
            .px(8.0)
            .pt(6.0)
            .pb(8.0)
            .gap(4.0)
            .radius(size::MESSAGE_RADIUS)
            .fill(theme.card)
            .border(1.0, theme.line)
            .child(input)
            .child(actions),
    )
}

fn queued(waiting: &Queued, look: &Look) -> El {
    let theme = &look.theme;
    let turn = waiting.turn;
    row()
        .key(turn.to_string())
        .w_full()
        .h(size::ROW)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(theme.code)
        .child(text(look.texts.queued).font(font::SMALL).color(theme.muted))
        .child(
            text(waiting.text.lines().next().unwrap_or_default().to_owned())
                .font(font::UI)
                .color(theme.text)
                .truncate()
                .grow(1.0)
                .shrink(),
        )
        .child(
            row()
                .key("remove")
                .size(20.0, 20.0)
                .center()
                .radius(4.0)
                .hover(theme.raised)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(look.texts.remove)
                .help(look.texts.remove)
                .focusable(true)
                .child(icon(&icons::X, 14.0).color(theme.muted).a11y_hidden())
                .on_press(move |app: &mut App| app.unqueue(turn)),
        )
}

fn round(glyph: &'static Icon, label: &str, enabled: bool, look: &Look) -> El {
    let theme = &look.theme;
    row()
        .size(size::ROW, size::ROW)
        .center()
        .radius(size::CONTROL_RADIUS)
        .fill(if enabled { theme.primary } else { theme.raised })
        .role("button")
        .label(label)
        .help(label)
        .disabled(!enabled)
        .focusable(enabled)
        .cursor(if enabled { Cursor::Pointer } else { Cursor::Default })
        .child(
            icon(glyph, size::ICON).color(if enabled { theme.on_primary } else { theme.muted }).a11y_hidden(),
        )
}

fn modes(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let offered = app.account().map(|it| it.capabilities.modes.clone()).unwrap_or_default();
    let current = app.current_mode();
    let options: Vec<_> = MODES
        .iter()
        .filter(|(mode, _)| offered.contains(mode) || *mode == current)
        .map(|(mode, id)| SelectOption::new(*id, mode_name(*mode, look.texts)))
        .collect();
    let chosen = MODES.iter().find(|it| it.0 == current).map(|it| it.1);
    Select::options("mode", options)
        .label(look.texts.mode)
        .current(chosen)
        .open_state(&app.picker, |app: &mut App| &mut app.picker)
        .on_choose(|app: &mut App, id, _| {
            if let Some((mode, _)) = MODES.iter().find(|it| it.1 == id) {
                app.configure(*mode, app.current_model().map(str::to_owned));
            }
        })
        .build(&look.theme.kit, layer)
}

fn models(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let account = app.account()?;
    let first = account.models.first()?;
    let current = app.current_model().unwrap_or(&first.id);
    let options: Vec<_> =
        account.models.iter().map(|it| SelectOption::new(it.id.clone(), it.name.clone())).collect();
    let select = Select::options("model", options)
        .label(look.texts.model)
        .current(Some(current))
        .open_state(&app.model_picker, |app: &mut App| &mut app.model_picker)
        .on_choose(|app: &mut App, id, _| app.configure(app.current_mode(), Some(id.to_owned())))
        .build(&look.theme.kit, layer);
    Some(select)
}

fn mode_name(mode: Mode, texts: &Texts) -> &'static str {
    match mode {
        Mode::ReadOnly => texts.read_only,
        Mode::Supervised => texts.ask,
        Mode::AcceptEdits => texts.accept_edits,
        Mode::Automatic => texts.automatic,
        Mode::Full => texts.full_access,
    }
}
