//! Where messages are written, with what the agent may do and which model it uses.

use crucible_kit::{Look, Texts, icon_button};
use crucible_proto::{Mode, Queued, RequestKind, Thread, TurnId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Key, KeyEvent, Tx, col, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, Placement, TextArea};

use crate::app::{App, Setup};
use crate::attach::{attached, blind, shown};
use crate::picker::picker;
use crate::settings::Page;
use crate::{mention, project, pull, rewind, slash, used_up};

/// A box for what is written and which model gets it, and below it a quiet line with where and how it is worked on.
/// `asks` is what the agent wants to know, in the same box.
/// `width` is that of the chat. Sending always has its place, what can also be looked up gives way.
pub fn composer(app: &App, look: &Look, width: f32, asks: Option<El>, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let working = app.open.is_some() && app.chat.working();
    let hint = match app.asked().map(|it| &it.kind) {
        Some(RequestKind::Question { .. }) => texts.own_answer,
        Some(_) => texts.instead,
        None if app.open.is_none() && app.can_mention() => texts.start,
        None if app.open.is_none() => texts.start_free,
        None => app.next_step(texts).unwrap_or(texts.message_hint),
    };
    let input = TextArea::new(app.draft())
        .plain()
        .label(texts.message)
        .placeholder(hint)
        .auto_grow(2, 10)
        .width(None)
        .on_edit(App::draft_mut)
        .on_submit(|app: &mut App, _| app.send())
        .on_input_paste(|app: &mut App, content, _| app.paste(content))
        .build(&theme.kit)
        .key("input")
        .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| {
            let takes = key.key == Key::Tab && !key.mods.shift && app.take_next_step(texts);
            // The field would take the keys that decide a permission for its own, so they are asked first.
            let decides = app.decides().is_some() && app.shortcut_key(key, tx);
            decides
                || takes
                || app.slash_key(key, texts, tx)
                || app.mention_key(key, tx)
                || app.choose_by_key(key)
                || app.recall_key(key)
        });
    let asleep = app.elsewhere().and_then(App::wakeable).is_some();
    let says = if asleep {
        texts.wake_and_send
    } else if working {
        texts.queue
    } else {
        texts.send
    };
    let send =
        round(&icons::ARROW_UP, says, app.can_send(), look).key("send").on_press(|app: &mut App| app.send());
    let stop = round(&icons::PLAYER_STOP_FILLED, texts.stop, true, look)
        .key("stop")
        .on_press(|app: &mut App| app.stop());
    let clip = icon_button(look, &icons::PAPERCLIP, texts.attach)
        .key("attach")
        .on_press(|app: &mut App, tx: &mut Tx| app.pick_files(tx));
    let controls = row()
        .key("controls")
        .gap(4.0)
        .center_y()
        .children((working && !app.can_send()).then_some(stop))
        .children((!working || app.can_send()).then_some(send));
    let actions = row()
        .key("actions")
        .w_full()
        .gap(2.0)
        .center_y()
        .child(clip)
        .child(spacer())
        .children(picker(app, look, width >= size::CHAT_TIGHTER, layer))
        .child(controls);
    let line = row().px(6.0).pt(4.0).child(row().key("text").grow(1.0).min_w(0.0).child(input));
    let field = col()
        .key("write")
        .w_full()
        .padding(8.0)
        .gap(6.0)
        .children(attached(app, look))
        .children(blind(app, look))
        .child(line.key("line").w_full().center_y())
        .child(actions);
    let field = col()
        .key("box")
        .w_full()
        .radius(size::MESSAGE_RADIUS)
        .fill(theme.field)
        .border(1.0, if app.dropping { theme.accent } else { theme.line })
        .children(used_up::bar(app, look))
        .children(rewind::bar(app, look))
        .children(crate::handing::bar(app, look))
        .children(asks)
        .children(slash::list(app, look))
        .children(mention::list(app, look))
        .child(field);
    col().key("composer").w_full().gap(4.0).child(field).child(around(app, look, width, layer))
}

/// Where the work is done and what the agent may do: the folder at the left, and at the right the computer, the pull
/// request, the branch and the mode. The words go before the signs do.
fn around(app: &App, look: &Look, width: f32, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let machine_said = match app.elsewhere() {
        Some(other) => other.address.to_string(),
        None => texts.this_machine.to_owned(),
    };
    // What does not fit with its words keeps only its sign, the computer first, then the folder, then the branch.
    let words = |said: &str| CHIP + rune::text::measure(said, &[], font::SMALL_MEDIUM, None).0.ceil();
    let thread = app.thread();
    let folder_said = thread.map(|it| folder_word(it, texts));
    let branch_said = thread.and_then(|it| branch_name(app, it));
    // A new thread's place: the project's name, and its worktree and branch, which may lose their words.
    let place = if thread.is_none() { project::place_words(app, look) } else { 0.0 };
    let project_room = if thread.is_none() { 120.0 } else { 0.0 };
    let mode_word = mode(app.setup().mode, texts).0;
    let mode_room = if width >= size::CHAT_TIGHTER { words(mode_word) } else { ICON_ONLY } + 16.0;
    let pull_room = if app.open.is_some() && app.shown_pull().is_some() { 70.0 } else { 0.0 };
    let mut need =
        [Some(machine_said.as_str()), folder_said, branch_said.as_deref()].map(|it| it.map_or(0.0, words));
    // A little to spare, since the words are measured before the line is laid out.
    let room = width - 8.0 - 8.0 - 4.0 * 2.0 - 16.0 - mode_room - pull_room - project_room;
    let mut short = [false; 3];
    for at in 0..3 {
        if need.iter().sum::<f32>() + place <= room {
            break;
        }
        short[at] = true;
        need[at] = need[at].min(ICON_ONLY);
    }
    let tight = need.iter().sum::<f32>() + place > room;
    let machine = match app.elsewhere() {
        Some(_) => quiet(&icons::SERVER, &machine_said, short[0], look),
        None => quiet(&icons::DEVICE_DESKTOP, &machine_said, short[0], look),
    }
    .key("machine")
    .help(format!("{machine_said}\n{}", texts.environments))
    .on_press(|app: &mut App| app.page = Some(Page::Environments));
    let machine = Some(machine);
    let (folder, branch) = match thread {
        Some(thread) => (Some(folder(app, thread, short[1], look)), branch(app, thread, short[2], look)),
        None => project::place(app, look, tight, layer),
    };
    let side = |key: &str| row().key(key.to_owned()).min_w(0.0).gap(2.0).center_y();
    let right = side("how")
        .shrink()
        .children(machine)
        .children(app.open.and_then(|_| pull::chip(app, look)))
        .children(branch)
        .child(modes(app, look, width >= size::CHAT_TIGHTER, layer));
    row()
        .key("around")
        .w_full()
        .h(size::ROW)
        .px(4.0)
        .gap(8.0)
        .center_y()
        .child(side("where").shrink().children(folder))
        .child(spacer())
        .child(right)
}

/// What a button in that line takes besides its words: room on both sides, its sign and the gap.
const CHIP: f32 = 8.0 + 14.0 + 6.0 + 8.0;
/// A button in that line with only its sign.
const ICON_ONLY: f32 = 8.0 + 14.0 + 8.0;

/// A button in that line. `short` leaves out its words, which it then says on hover.
fn quiet(glyph: &'static Icon, said: &str, short: bool, look: &Look) -> El {
    let theme = &look.theme;
    row()
        .h(size::AROUND)
        .px(8.0)
        .gap(6.0)
        .min_w(0.0)
        .shrink()
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.to_owned())
        .focusable(true)
        .child(icon(glyph, 14.0).key("sign").color(theme.muted).a11y_hidden())
        .children((!short).then(|| {
            text(said.to_owned()).key("said").font(font::SMALL_MEDIUM).color(theme.muted).truncate().shrink()
        }))
}

fn folder_word(thread: &Thread, texts: &crucible_kit::Texts) -> &'static str {
    if thread.branch.is_some() { texts.own_worktree } else { texts.project_folder }
}

fn branch_name(app: &App, thread: &Thread) -> Option<String> {
    let shared = || app.repositories.get(&thread.project?)?.as_ref()?.branch.clone();
    thread.branch.clone().or_else(shared)
}

/// Between its two places a thread moves with a click, once its agent rests.
fn folder(app: &App, thread: &Thread, short: bool, look: &Look) -> El {
    let texts = look.texts;
    let said = folder_word(thread, texts);
    let id = thread.id;
    let folder = quiet(&icons::FOLDER, said, short, look).key("folder");
    if app.can_move_thread(id) {
        folder
            .help(format!("{said}: {}\n{}", thread.workdir, texts.move_thread))
            .on_press(move |app: &mut App| app.ask_to_move(id))
    } else {
        folder.help(format!("{said}: {}", thread.workdir)).disabled(true).cursor(Cursor::Default)
    }
}

fn branch(app: &App, thread: &Thread, short: bool, look: &Look) -> Option<El> {
    let name = branch_name(app, thread)?;
    let help = format!("{name}\n{}", look.texts.copy_branch);
    let branch = quiet(&icons::GIT_BRANCH, &name, short, look).key("branch").help(help);
    Some(branch.on_press(move |_: &mut App, tx: &mut Tx| tx.copy(name.clone())))
}

impl App {
    /// A number answers a question, unless something is being written.
    fn choose_by_key(&mut self, key: &KeyEvent) -> bool {
        let Key::Text(text) = &key.key else { return false };
        let Some(number) = ('1'..='9').position(|it| text.as_str().eq(it.encode_utf8(&mut [0; 4]))) else {
            return false;
        };
        let Some(request) = self.asked().filter(|_| !self.written()).cloned() else { return false };
        self.chat.choose_number(&request, number)
    }
}

/// What the agent waits for, and the messages that wait for the running turn, where they will end up.
pub fn queue(app: &App, look: &Look) -> Vec<El> {
    let steer = app.account().is_some_and(|it| it.capabilities.steer);
    let queue = app.thread().map(|it| it.queue.as_slice()).unwrap_or_default();
    let waits = app.asked().map(|it| match it.kind {
        RequestKind::Question { .. } => look.texts.awaits_answer,
        _ => look.texts.awaits_permission,
    });
    let waits = waits.map(|it| text(it).key("waits").font(font::UI).color(look.theme.muted));
    waits.into_iter().chain(queue.iter().map(|it| queued(app, it, steer, look))).collect()
}

fn queued(app: &App, waiting: &Queued, steer: bool, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let turn = waiting.turn;
    let action = |label: &str, key: &str, act: fn(&mut App, TurnId)| {
        row()
            .key(key.to_owned())
            .h(24.0)
            .px(8.0)
            .center_y()
            .radius(6.0)
            .hover(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(label)
            .focusable(true)
            .child(text(label.to_owned()).font(font::SMALL).color(theme.text))
            .on_press(move |app: &mut App| act(app, turn))
    };
    let actions = row()
        .key("actions")
        .w_full()
        .center_y()
        .child(text(texts.queued).font(font::SMALL).color(theme.muted))
        .child(spacer())
        .children(steer.then(|| action(texts.send_now, "now", App::send_now)))
        .child(action(texts.edit, "edit", App::edit_queued))
        .child(action(texts.remove, "remove", |app, turn| app.unqueue(turn)));
    let bubble = col()
        .key("bubble")
        .max_w(look.chat * 0.85)
        .shrink()
        .pl(14.0)
        .pr(6.0)
        .pt(9.0)
        .pb(4.0)
        .gap(4.0)
        .radius(size::MESSAGE_RADIUS)
        .border(1.0, theme.muted.alpha(0.5))
        .border_dash(4.0, 3.0)
        .children((!waiting.attachments.is_empty()).then(|| {
            let files = waiting.attachments.iter();
            let files = files.map(|it| shown(app, look, it, size::ROW).key(it.path.clone()));
            row().key("attached").pr(8.0).gap(6.0).flex_wrap().children(files)
        }))
        .children((!waiting.text.is_empty()).then(|| {
            text(waiting.text.clone())
                .key("said")
                .font(font::CHAT)
                .color(theme.muted)
                .wrap()
                .wrap_anywhere()
                .pr(8.0)
        }))
        .child(actions);
    row().key(turn.to_string()).w_full().justify_end().child(bubble)
}

fn round(glyph: &'static Icon, label: &str, enabled: bool, look: &Look) -> El {
    let theme = &look.theme;
    let face = row().size(size::ROW, size::ROW).center().radius(size::ROW / 2.0);
    // It stands out only when there is something to send.
    let face = if enabled {
        face.fill(theme.primary).hover(theme.on_primary.alpha(0.10)).press_scale(0.96)
    } else {
        face.fill(theme.text.alpha(0.08))
    };
    face.role("button")
        .label(label)
        .help(label)
        .disabled(!enabled)
        .focusable(enabled)
        .cursor(if enabled { Cursor::Pointer } else { Cursor::Default })
        .child(
            icon(glyph, size::ICON).color(if enabled { theme.on_primary } else { theme.muted }).a11y_hidden(),
        )
}

fn modes(app: &App, look: &Look, worded: bool, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let current = app.setup().mode;
    let offers = app.account().map(|it| &it.capabilities);
    // Nothing holds the agent back, so this is to be noticed.
    let ink = if current == Mode::Full { theme.attention } else { theme.muted };
    let trigger = row()
        .h(size::AROUND)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", texts.mode, mode(current, texts).0))
        .focusable(true)
        .child(icon(sign(current), 14.0).color(ink).a11y_hidden())
        .children(
            worded.then(|| text(mode(current, texts).0).key("word").font(font::SMALL_MEDIUM).color(ink)),
        );
    let mut menu = Menu::new("modes")
        .label(texts.mode)
        .trigger(trigger)
        .placement(Placement::TopEnd)
        .boundary(crate::view::BELOW_BAR)
        .min_width(280.0)
        .open_state(&app.modes, |app: &mut App| &mut app.modes);
    for it in [Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full] {
        let (name, detail) = mode(it, texts);
        let offered = it == current || offers.is_some_and(|offers| offers.modes.contains(&it));
        menu = menu.item(
            MenuItem::new(name)
                .key(format!("mode-{it:?}").to_lowercase())
                .lead(icon(sign(it), size::ICON).color(if it == Mode::Full {
                    theme.attention
                } else {
                    theme.text
                }))
                .description(if offered { detail } else { texts.not_offered })
                .radio(it == current)
                .aria_disabled(!offered)
                .on_select(move |app: &mut App| app.configure(Setup { mode: it, ..app.setup() })),
        );
    }
    menu.build(&theme.kit, layer)
}

/// Stands for the mode where its name has no room.
fn sign(mode: Mode) -> &'static Icon {
    match mode {
        Mode::ReadOnly => &icons::EYE,
        Mode::Supervised => &icons::SHIELD,
        Mode::AcceptEdits => &icons::PENCIL,
        Mode::Automatic => &icons::BOLT,
        Mode::Full => &icons::ALERT_TRIANGLE,
    }
}

/// What a mode is called and what it means.
fn mode(mode: Mode, texts: &Texts) -> (&'static str, &'static str) {
    match mode {
        Mode::ReadOnly => (texts.read_only, texts.read_only_detail),
        Mode::Supervised => (texts.supervised, texts.supervised_detail),
        Mode::AcceptEdits => (texts.accept_edits, texts.accept_edits_detail),
        Mode::Automatic => (texts.automatic, texts.automatic_detail),
        Mode::Full => (texts.full_access, texts.full_access_detail),
    }
}
