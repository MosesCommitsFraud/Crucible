//! What the bar of an account says while the pointer rests on it: who it is, and all of its windows.

use super::*;

pub const WIDE: f32 = 336.0;
/// What a line is about.
const ABOUT: f32 = 96.0;

pub fn details(account: &Reported, limit: &Limit, (now, used): (Time, bool), look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let small = |words: String, color| text(words).font(font::even(font::SMALL)).color(color);
    let edge = || t.border.alpha(t.border.a * 0.6);
    let part = |key: &str, lines: Vec<El>| {
        let it = col().key(key.to_owned()).w_full().gap(4.0).pt(11.0);
        it.border_sides([1.0, 0.0, 0.0, 0.0], edge()).children(lines)
    };
    let line = |key: String, name: String| {
        let name = small(name, t.muted_foreground).truncate().w(ABOUT);
        row().key(key).w_full().gap(10.0).items_start().child(name)
    };
    let name = text(account.name.to_owned()).key("name").font(font::UI_MEDIUM).color(t.foreground);
    let plan = account.plan.filter(|it| *it != account.name);
    let plan = plan.map(|it| small(it.to_owned(), t.muted_foreground).key("plan").truncate().shrink());
    let place = account.home.unwrap_or(texts.this_machine).to_owned();
    let names = col()
        .key("names")
        .w(0.0)
        .grow(1.0)
        .gap(2.0)
        .child(row().w_full().gap(8.0).items_end().child(name.truncate().shrink()).children(plan))
        .child(small(place, t.muted_foreground).key("place").truncate());
    let who = row()
        .key("who")
        .w_full()
        .gap(8.0)
        .items_start()
        .child(row().size(20.0, 20.0).center().child(emblem::agent(account.provider, look, size::ICON)))
        .child(names);
    let mut windows: Vec<_> = account.limits.iter().collect();
    windows.sort_by_key(|it| length(it).unwrap_or(Time::MAX));
    let rest = |it: &Limit| {
        let said = if used { texts.limit_used } else { texts.limit_left };
        said.replacen("{}", &whole_percent(shown(left(it, now), used), texts), 1)
    };
    let wide = |it: &&Limit| rune::text::measure(&rest(it), &[], font::even(font::SMALL), None).0.ceil();
    let widest = windows.iter().map(wide).fold(0.0, f32::max);
    let mut lines: Vec<_> = windows
        .into_iter()
        .enumerate()
        .map(|(at, it)| {
            let color = tone(left(it, now), look).map_or(t.foreground, |it| it.0);
            let again = it.resets.map(|it| {
                if it > now { crucible_kit::clock(texts, it, now) } else { texts.limit_old.to_owned() }
            });
            let again = small(again.unwrap_or_default(), t.muted_foreground).wrap().w(0.0).grow(1.0);
            line(format!("window-{at}"), named(it, texts))
                .child(small(rest(it), color).w(widest))
                .child(again)
        })
        .collect();
    lines.extend(elapsed(limit, now).map(|it| {
        let even = whole_percent(shown((1.0 - it) * 100.0, used), texts);
        let said = if used { texts.used_by_now } else { texts.left_by_now };
        let said = small(said.replacen("{}", &even, 1), t.foreground).wrap().w(0.0).grow(1.0);
        line("even".into(), texts.even_pace.to_owned()).child(said)
    }));
    col().w_full().padding(16.0).gap(10.0).child(who).child(part("windows", lines))
}
