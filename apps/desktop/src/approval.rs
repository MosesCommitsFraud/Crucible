//! What the agent asks to be allowed, on the pill above the field.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, Texts};
use crucible_proto::{Answer, Request, RequestId, RequestKind, ThreadId, ToolClass};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, ScrollSpec, col, row, text};
use rune_kit::{Menu, MenuItem, Placement};

use crate::app::App;
use crate::plan;
use crate::shortcuts::Shortcut;
use crate::wishes;

/// How high a button that answers is.
const HIGH: f32 = 28.0;

/// The plans that wait, in the order they were made. All else is above the field.
pub fn plans(app: &App, look: &Look, thread: ThreadId) -> impl Iterator<Item = El> {
    app.to_decide(thread).filter_map(|it| match &it.kind {
        RequestKind::Plan { plan } => Some(plan::card(app, look, it.id, plan)),
        _ => None,
    })
}

/// The menus of those cards. The rows they are in cannot put anything above the window themselves.
pub fn menus(app: &App, look: &Look, thread: ThreadId, layer: &mut Vec<El>) {
    for it in app.to_decide(thread) {
        if let RequestKind::Plan { plan } = &it.kind {
            drop(plan::menu(app, look, it.id, plan, layer));
        }
    }
}

/// All that wait in a chat beside the main one, which has no pill.
pub fn cards(app: &App, look: &Look, thread: ThreadId) -> impl Iterator<Item = El> {
    let t = &look.theme.t;
    app.to_decide(thread).map(|it| match &it.kind {
        RequestKind::Plan { plan } => plan::card(app, look, it.id, plan),
        RequestKind::Secret(_) => boxed(t.card, t.border, wishes::card(app, look, it)),
        _ => boxed(t.card, t.border, body(app, look, it, &mut Vec::new())),
    })
}

fn boxed(ground: Color, line: Color, body: El) -> El {
    col().w_full().radius(12.0).fill(ground).border(1.0, line.alpha(line.a * 0.6)).child(body)
}

/// The menus of those.
pub fn menus_beside(app: &App, look: &Look, thread: ThreadId, layer: &mut Vec<El>) {
    menus(app, look, thread, layer);
    for it in app.to_decide(thread) {
        match &it.kind {
            RequestKind::Permission { .. } => drop(more(app, look, it, layer)),
            RequestKind::Secret(_) => wishes::menus(app, look, it, layer),
            _ => {}
        }
    }
}

/// What the agent asks to do.
pub fn title(request: &Request, texts: &Texts) -> &'static str {
    match &request.kind {
        RequestKind::Permission { class: ToolClass::Command, .. } => texts.command_approval,
        RequestKind::Permission { class: ToolClass::Edit, .. } => texts.edit_approval,
        RequestKind::Permission { class: ToolClass::Read | ToolClass::Search, .. } => texts.read_approval,
        _ => texts.other_approval,
    }
}

/// What it is about, and below that what can be said to it.
pub fn body(app: &App, look: &Look, request: &Request, above: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let RequestKind::Permission { tool, class, title: what, input, .. } = &request.kind else { return col() };
    let command = matches!(class, ToolClass::Command);
    // Why and where, as far as the agent says so.
    let said = |key: &str| input[key].as_str().map(str::trim).filter(|it| !it.is_empty() && it != what);
    let place = said("cwd")
        .filter(|it| app.state.threads.get(&request.thread).is_none_or(|thread| thread.workdir != *it));
    let named = matches!(class, ToolClass::Command | ToolClass::Edit | ToolClass::Read | ToolClass::Search);
    let about = if named { place } else { Some(tool.as_str()) };
    let quiet = |it: &str| {
        let it = text(it.to_owned()).font(font::SMALL).color(t.muted_foreground);
        it.wrap().wrap_anywhere().selectable(true)
    };
    let detail = text(what.clone())
        .key("what")
        .font(if command { font::CODE } else { font::UI })
        .color(t.foreground)
        .wrap()
        .wrap_anywhere()
        .selectable(true);
    let detail = col().key("detail").w_full().max_h(200.0).scroll(ScrollSpec::default()).child(detail);
    let reason = said("reason").or_else(|| said("description"));
    // The keys only reach the first one.
    let first = app.asked().is_some_and(|it| it.id == request.id);
    let no = choice(app, look, (texts.decline, t.foreground), (Shortcut::Deny, first))
        .fill(t.foreground.alpha(0.07));
    let no = no.hover(t.foreground.alpha(0.05)).key("no");
    let yes = choice(app, look, (texts.approve, t.primary_foreground), (Shortcut::Allow, first))
        .hover(Color::WHITE.alpha(0.1));
    let yes = look.theme.strong(yes).key("yes");
    let id = request.id;
    let press = |it: El, answer: Answer| it.on_press(move |app: &mut App| app.answer(id, answer.clone()));
    let actions = row()
        .key("actions")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(press(no, Answer::Deny { reason: String::new() }))
        .child(press(yes, Answer::Allow))
        .child(more(app, look, request, above));
    col()
        .key(format!("request-{id}"))
        .role("group")
        .label(title(request, texts))
        .w_full()
        .gap(6.0)
        .px(12.0)
        .pt(12.0)
        .pb(10.0)
        .child(detail)
        .children(about.map(|it| quiet(it).key("about")))
        .children(reason.map(|it| quiet(it).key("reason")))
        .child(actions.mt(4.0))
}

/// One of the ways to answer, as wide as the others.
fn choice(
    app: &App,
    look: &Look,
    (words, ink): (&'static str, Color),
    (shortcut, first): (Shortcut, bool),
) -> El {
    let choice = row()
        .h(HIGH)
        .w(0.0)
        .grow(1.0)
        .center()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(words)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .keeps_focus()
        .child(text(words).font(font::SMALL_MEDIUM).color(ink));
    match app.shortcuts.said(shortcut, look.texts).filter(|_| first) {
        Some(keys) => choice.help(keys),
        None => choice,
    }
}

/// The two buttons that decide it, which say no and yes.
pub fn decision(app: &App, look: &Look, id: RequestId, [no, yes]: [&str; 2]) -> El {
    // The keys only reach the first one.
    let first = app.asked().is_some_and(|it| it.id == id);
    let button = |key, words, kind, shortcut, answer: Answer| {
        let button = Button::new(words).kind(kind).size(Size::Sm);
        let button = button.build(look, move |app: &mut App| app.answer(id, answer.clone())).key(key);
        match app.shortcuts.said(shortcut, look.texts).filter(|_| first) {
            Some(keys) => button.help(keys),
            None => button,
        }
    };
    let deny = Answer::Deny { reason: String::new() };
    row()
        .key("actions")
        .w_full()
        .gap(8.0)
        .justify_end()
        .center_y()
        .child(button("no", no, Kind::Outline, Shortcut::Deny, deny))
        .child(button("yes", yes, Kind::Main, Shortcut::Allow, Answer::Allow))
}

fn more(app: &App, look: &Look, request: &Request, layer: &mut Vec<El>) -> El {
    let (texts, id, thread) = (look.texts, request.id, request.thread);
    let trigger = Button::sign(&icons::DOTS, texts.more_approvals).kind(Kind::Outline).size(Size::Sm);
    let mut menu = Menu::new(format!("more-{id}"))
        .label(texts.more_approvals)
        .trigger(trigger.face(look))
        .placement(Placement::TopEnd)
        .open_state(app.asks.menu(id), move |app: &mut App| app.asks.menu_mut(id))
        .item(
            MenuItem::new(texts.cancel).key("cancel").on_select(move |app: &mut App| app.stop_thread(thread)),
        );
    let (lasting, own) = match &request.kind {
        RequestKind::Permission { lasting, always, .. } => (*lasting, always.is_some()),
        _ => (false, false),
    };
    if lasting {
        let always = MenuItem::new(texts.approve_always).key("always");
        menu = menu.item(always.on_select(move |app: &mut App| app.answer(id, Answer::AllowSession)));
    }
    if own && app.state.threads.get(&thread).is_some_and(|it| it.project.is_some()) {
        let always = MenuItem::new(texts.approve_in_project).key("project");
        menu = menu.item(always.on_select(move |app: &mut App| app.answer(id, Answer::AllowAlways)));
    }
    menu.build(&look.theme.kit, layer)
}
