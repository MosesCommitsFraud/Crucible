//! What the agent waits for, as a card at the end of the conversation.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Answer, Request, RequestId, RequestKind, ThreadId, ToolClass};
use crucible_theme::{font, icons, size};
use rune::{El, ScrollSpec, col, icon, row, text};
use rune_kit::{Menu, MenuItem, Placement};

use crate::app::App;
use crate::plan;
use crate::shortcuts::Shortcut;
use crate::wishes;

/// All that wait, in the order they were asked.
pub fn cards(app: &App, look: &Look, thread: ThreadId) -> impl Iterator<Item = El> {
    app.to_decide(thread).map(|it| match &it.kind {
        RequestKind::Plan { plan } => plan::card(app, look, it.id, plan),
        RequestKind::Secret(_) => wishes::card(app, look, it),
        _ => card(app, look, it),
    })
}

/// The menus of those cards. The rows they are in cannot put anything above the window themselves.
pub fn menus(app: &App, look: &Look, thread: ThreadId, layer: &mut Vec<El>) {
    for it in app.to_decide(thread) {
        match &it.kind {
            RequestKind::Plan { plan } => drop(plan::menu(app, look, it.id, plan, layer)),
            RequestKind::Permission { .. } => drop(more(app, look, it, layer)),
            RequestKind::Secret(_) => wishes::menus(app, look, it, layer),
            RequestKind::Question { .. } => {}
        }
    }
}

fn card(app: &App, look: &Look, request: &Request) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let RequestKind::Permission { tool, class, title, input, .. } = &request.kind else { return col() };
    let command = matches!(class, ToolClass::Command);
    // Why and where, as far as the agent says so.
    let said = |key: &str| input[key].as_str().map(str::trim).filter(|it| !it.is_empty() && it != title);
    let place = said("cwd")
        .filter(|it| app.state.threads.get(&request.thread).is_none_or(|thread| thread.workdir != *it));
    let (what, about) = match class {
        ToolClass::Command => (texts.command_approval, place),
        ToolClass::Edit => (texts.edit_approval, place),
        ToolClass::Read | ToolClass::Search => (texts.read_approval, place),
        _ => (texts.other_approval, Some(tool.as_str())),
    };
    let quiet = |it: &str| text(it.to_owned()).font(font::SMALL).color(t.muted_foreground);
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(icon(&icons::SHIELD, size::ICON).color(t.warning).a11y_hidden())
        .child(text(what).key("title").font(font::UI_MEDIUM).color(t.foreground))
        .children(about.map(|it| quiet(it).key("about").truncate().shrink()));
    let detail = text(title.clone())
        .key("what")
        .font(if command { font::CODE } else { font::SMALL })
        .color(if command { t.foreground } else { t.muted_foreground })
        .wrap()
        .wrap_anywhere()
        .selectable(true);
    let detail = col()
        .key("detail")
        .w_full()
        .max_h(200.0)
        .scroll(ScrollSpec::default())
        .radius(size::CONTROL_RADIUS)
        .fill(t.background)
        .border(1.0, t.border)
        .child(col().w_full().px(10.0).py(8.0).child(detail));
    let reason = said("reason").or_else(|| said("description"));
    let reason = reason.map(|it| quiet(it).key("reason").wrap().wrap_anywhere().selectable(true));
    let more = more(app, look, request, &mut Vec::new());
    col()
        .key(format!("request-{}", request.id))
        .role("group")
        .label(what)
        .w_full()
        .gap(10.0)
        .padding(12.0)
        .radius(12.0)
        .fill(t.card)
        .border(1.0, t.border.alpha(t.border.a * 0.6))
        .child(head)
        .child(detail)
        .children(reason)
        .child(decision(app, look, request.id, [texts.decline, texts.approve]).child(more))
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
