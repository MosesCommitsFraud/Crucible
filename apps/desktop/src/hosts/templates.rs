//! A template on the page of its machine: how up to date it is, and the buttons for a new copy and for an update.

use crucible_kit::{Look, Texts, working};
use crucible_proto::Time;
use crucible_proto::machine::{MachineAct, RenewStep, Template};
use crucible_theme::{font, icons};
use rune::{El, col, row, text};

use super::Making;
use super::overview::{This, small};
use crate::app::App;
use crate::overview::ago;

/// After this time the daemon updates a template by itself, once its machine is on.
const OLD: Time = 7 * 24 * 60 * 60 * 1000;

fn named(step: RenewStep, texts: &Texts) -> &'static str {
    match step {
        RenewStep::Waiting => texts.renew_waiting,
        RenewStep::Waking => texts.renew_waking,
        RenewStep::Copying => texts.renew_copying,
        RenewStep::Programs => texts.renew_programs,
        RenewStep::System => texts.renew_system,
        RenewStep::Checking => texts.renew_checking,
        RenewStep::Keeping => texts.renew_keeping,
        RenewStep::Copies => texts.renew_copies,
    }
}

/// How the last update went, and whether the next one only waits for the machine.
fn age(it: &Template, online: bool, now: Time, texts: &Texts) -> String {
    let Some(last) = &it.renewed else { return texts.template_never.to_owned() };
    let said = if last.why.is_some() { texts.template_failed } else { texts.template_updated };
    let said = said.replacen("{}", &ago(last.at, now, texts), 1);
    let waits = !online && it.renews && now.saturating_sub(last.at) >= OLD;
    if waits { format!("{said} · {}", texts.template_waits) } else { said }
}

/// `free` says that the machine itself does nothing else right now.
pub fn line(this: &This, it: &Template, online: bool, free: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let step = this.now.renewing.get(&it.id).copied();
    let machine = &this.now.machine;
    let small_text = |key: &str, said: String| {
        text(said).key(key.to_owned()).font(font::SMALL).color(t.muted_foreground).w_full()
    };
    let make = online.then(|| {
        let (of, id, template) = (this.home.clone(), machine.id.clone(), it.id.clone());
        small(&texts.copy_new.replacen("{}", &it.name, 1))
            .glyph(&icons::PLUS)
            .enabled(free)
            .build(look, move |app: &mut App| {
                let machine = app.host(&of, &id).map(|it| it.machine.clone());
                app.hosts.making = machine.and_then(|it| Making::new(of.clone(), &it, &template));
            })
            .key("copy")
    });
    // One that is off is woken for it.
    let update = (it.guest.windows && (online || machine.wake.is_some())).then(|| {
        small(texts.template_update)
            .said(&texts.template_update_of.replacen("{}", &it.name, 1))
            .enabled(free && step.is_none())
            .build(look, this.act(MachineAct::Renew { template: it.id.clone() }))
            .key("update")
    });
    let state = match step {
        Some(step) => row()
            .key("step")
            .w_full()
            .gap(6.0)
            .center_y()
            .child(working(look, t.muted_foreground).key("mark").a11y_hidden())
            .child(small_text("said", named(step, texts).to_owned()).w(0.0).grow(1.0).wrap()),
        None => small_text("age", age(it, online, (this.app.clock)(), texts)).wrap(),
    };
    let last = it.renewed.as_ref().filter(|_| step.is_none());
    let list = |key: &str, said: &str, all: &[String]| {
        (!all.is_empty()).then(|| small_text(key, said.replacen("{}", &all.join(" · "), 1)).truncate())
    };
    let why = last.and_then(|it| it.why.clone()).map(|it| {
        let said = small_text("why", it).color(t.destructive_foreground);
        said.wrap().wrap_anywhere().selectable(true)
    });
    let wakes = (update.is_some() && !online && step.is_none())
        .then(|| small_text("wakes", texts.template_wakes.to_owned()).wrap());
    let name = text(it.name.clone()).key("name").w(0.0).grow(1.0).font(font::UI).color(t.foreground);
    let head = row().key("head").w_full().min_h(24.0).gap(8.0).center_y().child(name.truncate());
    col()
        .key(format!("template-{}", it.id))
        .w_full()
        .gap(2.0)
        .role("group")
        .label(it.name.clone())
        .child(head.children(make).children(update))
        .child(state)
        .children(last.and_then(|it| list("news", texts.template_news, &it.news)))
        .children(last.and_then(|it| list("left", texts.template_left, &it.failed)))
        .children(why)
        .children(wakes)
}
