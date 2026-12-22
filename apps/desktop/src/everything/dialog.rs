//! The question before everything is updated: what each computer gets, what is left out, and what ends by it.

use crucible_kit::{Button, Kind, Look, Texts};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, col, el, icon, row, text};

use super::plan::{Part, Plan, Row};
use crate::app::App;
use crate::sheet::Sheet;

const WIDTH: f32 = 576.0;
const NAME: f32 = 128.0;
const PART: f32 = 116.0;
const HIGHEST: f32 = 280.0;

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    if !app.everything.asked {
        return;
    }
    let texts = look.texts;
    let plan = app.plan(texts);
    let updating: Vec<&Row> = plan.rows.iter().filter(|it| it.updates()).collect();
    let back = |app: &mut App| app.everything.asked = false;
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel").autofocus();
    let act = Button::new(texts.update).kind(Kind::Main).enabled(!updating.is_empty());
    let act = act.build(look, App::update_everything).key("act");
    let mut body = col().w_full().gap(12.0);
    if !updating.is_empty() {
        body = body.child(table(&updating, look));
    }
    body = body.children(skipped(app, &plan, look));
    let body = col().key("rows").w_full().max_h(HIGHEST).scroll(ScrollSpec::default()).child(body);
    Sheet {
        key: "update-everything",
        title: &(texts.newer_all_asked)(updating.len()),
        why: &about(app, &plan, texts),
        width: WIDTH,
        body: Some(body),
        buttons: breaks(&updating, look).into_iter().chain([cancel, act]).collect(),
        back,
    }
    .ask(look, layer);
}

fn about(app: &App, plan: &Plan, texts: &Texts) -> String {
    let version = plan.version().map(|it| format!("Crucible {it}"));
    let programs = Some(plan.programs()).filter(|it| *it > 0).map(|it| (texts.newer_all_brings)(it));
    let more = app.looks_for_programs().then(|| texts.newer_all_more.to_owned());
    [version, programs, more].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// What ends with the daemons that are replaced.
fn breaks(updating: &[&Row], look: &Look) -> Option<El> {
    let texts = look.texts;
    let threads: usize = updating.iter().map(|it| it.breaks.0).sum();
    let terminals: usize = updating.iter().map(|it| it.breaks.1).sum();
    let threads = (threads > 0).then(|| (texts.newer_all_breaks)(threads));
    let terminals = (terminals > 0).then(|| (texts.terminals_end)(terminals));
    let said: Vec<String> = threads.into_iter().chain(terminals).collect();
    if said.is_empty() {
        return None;
    }
    let said = text(said.join(" ")).font(font::UI).color(look.theme.t.muted_foreground).wrap();
    Some(row().key("breaks").grow(1.0).min_w(0.0).center_y().child(said))
}

/// The columns stand below each other in every line.
fn line(key: String, name: El, part: El, programs: El, running: Option<El>) -> El {
    row()
        .key(key)
        .w_full()
        .py(6.0)
        .gap(16.0)
        .items_start()
        .child(row().key("name").w(NAME).child(name))
        .child(col().key("part").w(PART).child(part))
        .child(row().key("programs").grow(1.0).min_w(0.0).child(programs))
        .children(running)
}

fn table(updating: &[&Row], look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let small = |it: &str| text(it.to_owned()).font(font::SMALL).color(t.muted_foreground);
    let rule = |alpha: f32| el().w_full().h(1.0).fill(t.border.alpha(t.border.a * alpha)).a11y_hidden();
    let head =
        line("head".into(), small(texts.tools_machine), small("Crucible"), small(texts.providers), None);
    let mut all = col().key("table").w_full().child(head).child(rule(1.0));
    for (at, it) in updating.iter().enumerate() {
        if at > 0 {
            all = all.child(rule(0.5));
        }
        all = all.child(machine(it, look));
    }
    all
}

fn machine(it: &Row, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let words = |said: &str| text(said.to_owned()).font(font::UI).color(t.foreground);
    let (part, then) = match it.part {
        Some(Part::App) => (words(texts.this_app), Some(texts.newer_all_restarts)),
        Some(Part::Daemon) => (words(texts.shape_server), None),
        Some(Part::DaemonAfter) => (words(texts.shape_server), Some(texts.newer_all_after)),
        None => (words(""), None),
    };
    let then = then.map(|it| text(it).key("then").font(font::SMALL).color(t.muted_foreground));
    let programs: Vec<&str> = it.programs.iter().map(|it| it.name.as_str()).collect();
    let (threads, terminals) = it.breaks;
    let running = (threads > 0).then(|| (texts.newer_all_running)(threads));
    let open = (terminals > 0).then(|| (texts.terminals_open)(terminals));
    let running: Vec<String> = running.into_iter().chain(open).collect();
    let running = (!running.is_empty())
        .then(|| text(running.join(", ")).key("running").font(font::UI).color(t.warning_foreground));
    let key = format!("of-{}", it.home.as_deref().unwrap_or("here"));
    let name = words(&it.name).truncate_middle().help(it.name.clone());
    line(key, name, col().child(part).children(then), words(&programs.join(", ")).wrap(), running)
}

/// How many are left out, and why once that is wanted.
fn skipped(app: &App, plan: &Plan, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let all: Vec<(&str, &str)> = plan
        .rows
        .iter()
        .flat_map(|it| it.skipped.iter().map(|why| (it.name.as_str(), why.as_str())))
        .collect();
    if all.is_empty() {
        return None;
    }
    let open = app.everything.unfolded;
    let glyph = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let said = (texts.newer_all_left_out)(all.len());
    let head = row()
        .key("skipped")
        .self_start()
        .h(size::TARGET)
        .gap(4.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .hover_group()
        .role("button")
        .label(said.clone())
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .on_press(|app: &mut App| app.everything.unfolded = !app.everything.unfolded)
        .child(icon(glyph, 14.0).color(t.muted_foreground).a11y_hidden())
        .child(text(said).font(font::SMALL).color(t.muted_foreground).group_color(t.foreground));
    let small = |it: &str| text(it.to_owned()).font(font::SMALL).color(t.muted_foreground);
    let reasons = open.then(|| {
        let lines = all.iter().enumerate().map(|(at, (name, why))| {
            let name = row().w(NAME).child(small(name).truncate_middle());
            let why = row().grow(1.0).min_w(0.0).child(small(why).wrap().wrap_anywhere());
            row().key(format!("why-{at}")).w_full().gap(12.0).items_start().child(name).child(why)
        });
        col().key("reasons").w_full().pl(18.0).gap(2.0).children(lines)
    });
    Some(col().w_full().gap(2.0).child(head).children(reasons))
}
