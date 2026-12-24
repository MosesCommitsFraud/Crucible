//! The list of what is offered, on a card that stands on the field and is as wide.

use crucible_kit::{Look, file_sign, split_path};
use crucible_proto::{Skill, SkillSource};
use crucible_theme::{font, icons, size};
use rune::{Align, Cursor, El, Icon, ScrollSpec, Side, Tx, col, icon, row, text};

use super::{Offer, Sign, Word};
use crate::app::App;
use crate::{emblem, issue_list, pull};

/// How much of the list shows without scrolling.
const HEIGHT: f32 = 288.0;
const PAD: f32 = 6.0;
const LINE: f32 = 32.0;
/// From the edge of a line to what is on it, and between that.
const EDGE: f32 = 10.0;

pub fn line_key(line: usize) -> String {
    format!("offer-{line}")
}

/// Above the field with the key `field`, which is `width` wide. `None` as long as nothing is asked for.
pub fn card(app: &App, look: &Look, field: &str, width: f32) -> Option<El> {
    let asked = app.asked_for()?;
    let offers = app.offers(asked, look.texts);
    let inside = if offers.is_empty() {
        let said = text(none(app, look, asked)).key("none").font(font::SMALL).wrap().w_full();
        col().w_full().px(20.0).pt(14.0).pb(12.0).child(said.color(look.theme.t.muted_foreground))
    } else {
        let pointed = app.menu_line(asked.word).min(offers.len() - 1);
        let lines = offers.into_iter().enumerate();
        let lines = lines.map(|(at, offer)| line(app, look, asked.sign, offer, at, (at == pointed, width)));
        col()
            .key("lines")
            .w_full()
            .max_h(HEIGHT)
            .min_h(0.0)
            .shrink()
            .padding(PAD)
            .role("listbox")
            .label(match asked.sign {
                Sign::Command => look.texts.list_of_commands,
                Sign::File => look.texts.files_and_folders,
                Sign::Skill => look.texts.skills,
                Sign::Pull => look.texts.issues_and_pulls,
            })
            .scroll(ScrollSpec::default())
            .scroll_edge_fade(24.0)
            .children(lines)
    };
    Some(on_top(look, field, width, inside))
}

/// A card of this width that stands on the field. The upper edge of the field, which has no round corners as long as
/// the card is there, lies between both.
pub fn on_top(look: &Look, field: &str, width: f32, inside: El) -> El {
    let t = &look.theme.t;
    let round = size::MESSAGE_RADIUS;
    let card = col()
        .key("menu")
        .w(width)
        .min_h(0.0)
        .corners([round, round, 0.0, 0.0])
        .fill(t.card.alpha(0.8))
        .backdrop_blur(16.0)
        .border_sides([1.0, 1.0, 0.0, 1.0], t.composer_edge)
        .child(inside);
    card.anchored_fit(field, Side::Top, Align::Center, 0.0).anchored_flip(false)
}

/// Why nothing is offered.
fn none(app: &App, look: &Look, asked: Word) -> String {
    let texts = look.texts;
    let forge = &app.menus.forge;
    let said = match asked.sign {
        Sign::Command => texts.no_command,
        Sign::Skill => texts.no_skill,
        Sign::File if app.menus.files.is_none() && app.link.is_some() => texts.searching_files,
        Sign::File => texts.no_file,
        Sign::Pull if app.named_project().is_none() => texts.no_pulls_here,
        Sign::Pull if forge.is_awaited() => texts.searching_pulls,
        Sign::Pull if forge.is_unreadable() => texts.pulls_unreadable,
        Sign::Pull if asked.word.is_empty() => texts.no_pulls_in_repo,
        Sign::Pull => return texts.no_pull_like.replacen("{}", asked.word, 1),
    };
    said.to_owned()
}

fn line(app: &App, look: &Look, sign: Sign, offer: Offer, at: usize, (pointed, width): (bool, f32)) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let skill = |at: &usize| app.known_skills().get(*at);
    let first = |skill: &Skill| skill.detail.lines().next().unwrap_or_default().trim().to_owned();
    let mut waits = false;
    let mut badge = None;
    let (picture, before, name, detail) = match &offer {
        Offer::Own(own) => {
            waits = app.waits(*own);
            let detail = if waits { texts.once_done } else { own.detail(app, texts) };
            (None, "", format!("/{}", own.name()), detail.to_owned())
        }
        Offer::Command(it) => {
            let (name, detail) = skill(it).map(|it| (it.text.clone(), first(it))).unwrap_or_default();
            let detail = if detail.is_empty() { texts.runs_command.to_owned() } else { detail };
            (None, "", name, detail)
        }
        Offer::Skill(it) => {
            let (name, detail) = skill(it).map(|it| (it.name.clone(), first(it))).unwrap_or_default();
            badge = skill(it).and_then(|it| it.source).map(|it| whose(look, it, sign == Sign::Skill));
            let detail =
                if detail.is_empty() && sign == Sign::Skill { texts.runs_skill.to_owned() } else { detail };
            (None, if sign == Sign::Command { "/skill:" } else { "" }, name, detail)
        }
        Offer::File(path) => {
            let (folder, name) = split_path(path);
            (Some(file_sign(look, path, size::ICON)), "", name.to_owned(), folder.to_owned())
        }
        Offer::Folder(path) => {
            let (folder, name) = split_path(path.trim_end_matches('/'));
            let sign = icon(&icons::FOLDER, size::ICON).key("sign").color(t.muted_foreground).a11y_hidden();
            (Some(sign), "", name.to_owned(), folder.to_owned())
        }
        Offer::Thread(id) => {
            let thread = app.state.threads.get(id);
            let sign = icon(&icons::MESSAGES_SQUARE, size::ICON).key("sign");
            let sign = sign.color(t.muted_foreground).a11y_hidden();
            let side = thread.is_some_and(|it| it.side.is_some());
            let detail = if side { texts.side_chat } else { texts.thread };
            let title = thread.map(|it| it.title.clone()).unwrap_or_default();
            (Some(sign), "", title, detail.to_owned())
        }
        Offer::Machine(id) => {
            let sign = icon(&icons::SERVER, size::ICON).key("sign").color(t.muted_foreground).a11y_hidden();
            let name = app.machine_named(id).map(|it| it.name.clone()).unwrap_or_default();
            (Some(sign), "", name, texts.kind_machine.to_owned())
        }
        Offer::Model(account, model) => {
            let found = app.model_named(account, model);
            let sign = found.map(|it| emblem::agent(&it.0.provider, look, size::ICON));
            let (name, detail) = found.map(|it| (it.1.name.clone(), it.0.name.clone())).unwrap_or_default();
            (sign, "", name, detail)
        }
        Offer::Project(id) => {
            let project = app.state.projects.get(id);
            let sign = icon(&icons::FOLDER, size::ICON).key("sign").color(t.muted_foreground).a11y_hidden();
            let (name, root) = project.map(|it| (it.name.clone(), it.root.clone())).unwrap_or_default();
            (Some(sign), "", name, root)
        }
        Offer::Pull(number) => {
            let pull = app.menus.forge.pull(*number);
            let sign = pull.map(|it| {
                let (glyph, color, _, state) = pull::signs(it, look);
                icon(glyph, size::ICON).key("sign").color(color).role("img").label(state)
            });
            let title = pull.map(|it| it.title.clone()).unwrap_or_default();
            (sign, "", format!("#{number}"), title)
        }
        Offer::Issue(number) => {
            let issue = app.menus.forge.issue(*number);
            let sign = issue.map(|it| {
                let (glyph, color, state) = issue_list::row::sign(it, look);
                icon(glyph, size::ICON).key("sign").color(color).role("img").label(state)
            });
            let title = issue.map(|it| it.title.clone()).unwrap_or_default();
            (sign, "", format!("#{number}"), title)
        }
    };
    // Two files may share a name, so what is read aloud is the whole path.
    let label = match &offer {
        Offer::File(path) | Offer::Folder(path) => path.clone(),
        _ => name.clone(),
    };
    let before_wide = rune::text::measure(before, &[], font::LINE, None).0;
    let before =
        (!before.is_empty()).then(|| text(before).key("kind").font(font::LINE).color(t.muted_foreground));
    let badge_wide = badge.as_ref().map_or(0.0, |it: &(El, f32)| it.1 + EDGE);
    let shown_name = name.clone();
    let said = text(name)
        .key("name")
        .font(font::LINE_MEDIUM)
        .color(if waits { t.muted_foreground } else { t.foreground })
        .truncate();
    let inner = width - 2.0 * PAD;
    let wide = |it: &str, style| rune::text::measure(it, &[], style, None).0;
    // What does not fit beside the name of the one that is marked gets two lines below it.
    let taken = 2.0 * EDGE + if picture.is_some() { size::ICON + EDGE } else { 0.0 } + badge_wide + EDGE;
    let beside = inner - taken - (before_wide + wide(&shown_name, font::LINE_MEDIUM)).min(inner * 0.45);
    let opens = pointed && !detail.is_empty() && wide(&detail, font::SMALL) > beside;
    let named = row().key("named").children(before).child(said);
    let detail = text(detail).key("detail").font(font::SMALL).color(t.muted_foreground);
    let words = if opens {
        let words = col().key("words").w(0.0).grow(1.0).child(named.w_full());
        words.child(detail.wrap().wrap_anywhere().max_lines(2).w_full())
    } else {
        let words = row().key("words").w(0.0).grow(1.0).gap(EDGE).center_y();
        words.child(named.max_w(inner * 0.45)).child(detail.truncate().w(0.0).grow(1.0))
    };
    let line = row()
        .key(line_key(at))
        .w_full()
        .min_h(LINE)
        .px(EDGE)
        .py(if opens { 7.0 } else { 0.0 })
        .gap(EDGE)
        .center_y()
        .radius(size::CARD_RADIUS)
        .cursor(Cursor::Pointer)
        .role("option")
        .label(label)
        .a11y_selected(pointed)
        .aria_disabled(waits)
        .on_pointer_move_local(move |app: &mut App, _, _| {
            if !pointed {
                app.point_at_offer(at);
            }
        })
        .children(picture)
        .child(words)
        .children(badge.map(|it| it.0))
        .on_press(move |app: &mut App, tx: &mut Tx| app.take_offer(&offer, tx));
    let fill = if look.theme.dark { t.foreground.alpha(0.08) } else { t.accent };
    if pointed { line.fill(fill) } else { line }
}

/// Whose skill it is, and how wide that is. `whole` says so without the list around it.
fn whose(look: &Look, source: SkillSource, whole: bool) -> (El, f32) {
    let (t, texts) = (&look.theme.t, look.texts);
    let (glyph, short, long): (&'static Icon, _, _) = match source {
        SkillSource::App => (&icons::BLOCKS, texts.source_app, texts.skill_app),
        SkillSource::Repo => (&icons::FOLDER, texts.source_repo, texts.skill_repo),
        SkillSource::Project => (&icons::FOLDER, texts.source_project, texts.skill_project),
        SkillSource::Personal => (&icons::USER_ROUND, texts.source_personal, texts.skill_personal),
        SkillSource::System => (&icons::SETTINGS, texts.source_system, texts.skill_system),
        SkillSource::Other => (&icons::PACKAGE, texts.source_other, texts.skill_other),
    };
    let said = if whole { long } else { short };
    let wide = 24.0 + rune::text::measure(said, &[], font::SMALL_MEDIUM, None).0;
    let face = row()
        .key("source")
        .h(18.0)
        .px(4.0)
        .gap(4.0)
        .center_y()
        .radius(4.0)
        .fill(t.foreground.alpha(0.03))
        .child(icon(glyph, 12.0).color(t.foreground.alpha(0.8)).a11y_hidden())
        .child(text(said).font(font::SMALL_MEDIUM).color(t.foreground));
    (face, wide)
}
