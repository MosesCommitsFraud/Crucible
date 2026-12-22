//! The dialog that leads through it, one step after the other.

use crucible_kit::{Button, Kind, Look, Size, centered, ground, working};
use crucible_proto::{ForgeHost, HostKind, Published};
use crucible_theme::{font, icons, marks, programs, size};
use rune::{
    Color, Cursor, El, Icon, IntoPressHandler, LiveRegion, Shadow, TextEdit, TextStyle, col, icon, row,
    spacer, text,
};
use rune_kit::{SegmentedControl, TextInput};

use super::{NAME, Publishing, REMOTE, Step};
use crate::app::App;
use crate::sheet::Sheet;

const WIDTH: f32 = 576.0;
/// Two cards side by side, between the edges of the dialog.
const CARD: f32 = (WIDTH - 2.0 * 25.0 - GAP) / 2.0;
const GAP: f32 = 12.0;
const MONO: TextStyle = TextStyle::new(14.0, 400.0).mono().lh(20.0);
const MONO_SMALL: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(16.0);
const NUMBER: TextStyle = TextStyle::new(14.0, 500.0).lh(20.0);

fn sign(kind: HostKind, side: f32, ink: Color) -> El {
    match kind {
        HostKind::Github => icon(&programs::GITHUB, side).color(ink).a11y_hidden(),
        HostKind::Gitlab => marks::GITLAB.build(side),
        HostKind::Forgejo => marks::FORGEJO.build(side),
        HostKind::Bitbucket => marks::BITBUCKET.build(side),
        HostKind::Azure => marks::AZURE.build(side),
    }
}

/// What the name of a repository looks like there.
fn hint(kind: HostKind) -> &'static str {
    match kind {
        HostKind::Gitlab => "group/project",
        HostKind::Bitbucket => "workspace/repository",
        _ => "owner/repo",
    }
}

pub fn dialog(publishing: &Publishing, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let body = match (publishing.step, &publishing.done) {
        (Step::Host, _) => hosts(publishing, look),
        (Step::Summary, Some(done)) => summary(publishing, done, look),
        _ => repository(publishing, look),
    };
    let button = |words, kind| Button::new(words).kind(kind);
    let rests = publishing.since.is_none();
    let back = |words| button(words, Kind::Outline).enabled(rests).build(look, App::step_back).key("back");
    let buttons = match publishing.step {
        Step::Host => vec![
            back(texts.cancel),
            button(texts.publish_next, Kind::Main)
                .enabled(publishing.host().is_some())
                .build(look, App::step_on)
                .key("act"),
        ],
        Step::Repository => {
            let act = match publishing.since {
                Some(_) => button(texts.publishing, Kind::Main)
                    .before(working(look, look.theme.t.primary_foreground)),
                None => button(texts.publish, Kind::Main),
            };
            let act = act.enabled(publishing.is_ready()).build(look, App::send_publish).key("act");
            vec![back(texts.back), act]
        }
        Step::Summary => {
            vec![button(texts.done_publishing, Kind::Main).build(look, App::end_publish).key("act")]
        }
    };
    Sheet {
        key: "publish",
        title: texts.publish_repository,
        why: texts.publish_detail,
        width: WIDTH,
        body: Some(body),
        buttons,
        back: App::end_publish,
    }
    .guided(steps(publishing, look), look, layer);
}

/// Which steps there are, and which of them is on.
fn steps(publishing: &Publishing, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let t = &theme.t;
    let ring = if theme.dark { Color::WHITE.alpha(0.05) } else { Color::BLACK.alpha(0.05) };
    let all = [
        (Step::Host, texts.publish_provider, publishing.chosen.map(|it| it.name().to_owned())),
        (Step::Repository, texts.publish_name, publishing.done.as_ref().map(|it| it.name.clone())),
        (Step::Summary, texts.publish_summary, None),
    ];
    let step = |(at, (step, named, chosen)): (usize, (Step, &str, Option<String>))| {
        let (now, past) = (step == publishing.step, step < publishing.step);
        let number = row().size(20.0, 20.0).center().radius(10.0);
        let number = if past {
            let check = icon(&icons::CHECK, 16.0).color(t.primary_foreground);
            number.fill(t.primary).border(1.0, t.primary).child(check)
        } else {
            let (fill, edge, ink) = if now {
                (t.primary.alpha(0.1), t.primary.alpha(0.3), t.primary)
            } else if theme.dark {
                (Color::WHITE.alpha(0.05), Color::WHITE.alpha(0.1), t.muted_foreground)
            } else {
                (t.card, Color::BLACK.alpha(0.1), t.muted_foreground)
            };
            number.fill(fill).border(1.0, edge).child(text((at + 1).to_string()).font(NUMBER).color(ink))
        };
        let chosen = chosen.filter(|_| past);
        let said = chosen.as_ref().map_or_else(|| named.to_owned(), |it| format!("{named}: {it}"));
        let ink = if now { t.foreground } else { t.muted_foreground };
        let label = texts.step_of.replacen("{}", named, 1).replacen("{}", &(at + 1).to_string(), 1);
        let label = chosen.iter().fold(label, |label, it| format!("{label}, {it}"));
        let face = row()
            .key(format!("step-{at}"))
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .px(10.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .label(label)
            .child(number.a11y_hidden())
            .child(text(said).font(font::UI_MEDIUM).color(ink).truncate().min_w(0.0).shrink().a11y_hidden());
        let face = if now { face.fill(t.card).border(1.0, ring) } else { face };
        // Once it is done, nothing is left to change.
        if past && publishing.done.is_none() && publishing.since.is_none() {
            face.role("button").cursor(Cursor::Pointer).focusable(true).hover_fill(t.card).on_press(
                move |app: &mut App| {
                    if let Some(publishing) = app.publishing() {
                        publishing.step = step;
                    }
                },
            )
        } else {
            face.role("listitem")
        }
    };
    row()
        .key("steps")
        .w_full()
        .padding(4.0)
        .gap(4.0)
        .radius(size::CARD_RADIUS)
        .fill(if theme.dark { Color::WHITE.alpha(0.04) } else { t.background })
        .border(1.0, ring)
        .role("list")
        .label(texts.publish_steps)
        .children(all.into_iter().enumerate().map(step))
}

fn label(said: &str, look: &Look) -> El {
    text(said.to_owned()).font(font::SMALL_MEDIUM).color(look.theme.t.foreground)
}

fn titled(key: &str, said: &str, field: El, look: &Look) -> El {
    col().key(key.to_owned()).w_full().gap(8.0).child(label(said, look)).child(field)
}

/// One of a few things to choose from, drawn as a card.
fn card<M>(chosen: bool, look: &Look, press: impl IntoPressHandler<M>) -> El {
    let theme = &look.theme;
    let t = &theme.t;
    let face = row()
        .w(CARD)
        .gap(12.0)
        .px(12.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("radio")
        .checked(chosen)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .on_press(press);
    match (theme.dark, chosen) {
        (true, true) => face.fill(t.primary.alpha(0.1)).border(1.0, t.primary.alpha(0.3)),
        (true, false) => face.fill(Color::WHITE.alpha(0.035)).hover_fill(t.accent),
        (false, true) => face.fill(t.background).border(2.0, t.primary).box_shadow(Shadow {
            y: 1.0,
            blur: 2.0,
            color: Color::BLACK.alpha(0.08),
            ..Shadow::default()
        }),
        (false, false) => face.fill(t.background).border(1.0, t.border).hover_fill(t.muted.alpha(0.5)),
    }
}

fn hosts(publishing: &Publishing, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let t = &theme.t;
    let named = |it: &ForgeHost| {
        let name = text(it.kind.name()).font(font::UI_MEDIUM).color(t.foreground);
        name.truncate().min_w(0.0).shrink().grow(1.0)
    };
    let of = |it: &ForgeHost| {
        let (kind, key) = (it.kind, format!("host-{}", it.kind.name()));
        if it.account.is_some() {
            let chosen = publishing.chosen == Some(kind);
            return card(chosen, look, move |app: &mut App| app.choose_forge(kind))
                .key(key)
                .label(kind.name())
                .py(12.0)
                .child(sign(kind, 20.0, t.foreground))
                .child(named(it));
        }
        let set_up = Button::new(texts.setup_required).kind(Kind::WarningOutline).size(Size::Micro);
        // It is lower than what can be hit well.
        let set_up = row()
            .key("set-up")
            .h(size::TARGET)
            .my(-2.0)
            .center_y()
            .radius(4.0)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(texts.setup_required)
            .help(texts.setup_required_detail)
            .on_press(App::set_up_forge)
            .child(set_up.face(look).role("presentation").a11y_hidden());
        let face = row().key(key).w(CARD).gap(12.0).px(12.0).py(12.0).center_y();
        let face = face.radius(size::CONTROL_RADIUS);
        let face = if theme.dark {
            face.fill(Color::WHITE.alpha(0.035))
        } else {
            face.fill(t.background).border(1.0, t.border)
        };
        face.child(sign(kind, 20.0, t.muted_foreground).opacity(0.64))
            .child(named(it).opacity(0.64))
            .child(set_up)
    };
    let cards = match &publishing.hosts {
        Some(hosts) => row().w_full().gap(GAP).flex_wrap().children(hosts.iter().map(of)),
        None => row().w_full().h(46.0).center_y().child(working(look, t.muted_foreground)),
    };
    let cards = cards.key("cards").role("radiogroup").label(texts.publish_provider);
    titled("provider", texts.publish_provider, cards, look)
}

fn repository(publishing: &Publishing, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let t = &theme.t;
    let host = publishing.host();
    let kind = host.map_or(HostKind::Azure, |it| it.kind);
    let of = kind.name();
    let input = |edit: &TextEdit, label: &str, hint: &str, of: fn(&mut App) -> &mut TextEdit| {
        TextInput::new(edit).label(label).placeholder(hint).width(None).on_edit(of)
    };
    let before = row()
        .key("server")
        .h_full()
        .px(10.0)
        .gap(6.0)
        .center_y()
        .fill(t.muted.alpha(t.muted.a * 0.5))
        .child(sign(kind, 14.0, t.muted_foreground))
        .child(
            text(format!("{}/", host.map_or("", |it| it.name.as_str())))
                .font(MONO_SMALL)
                .color(t.muted_foreground),
        );
    let name = input(&publishing.name, texts.publish_name, hint(kind), App::publish_name)
        .plain()
        .text_style(MONO)
        .on_submit(|app: &mut App, _| app.send_publish())
        .build(&theme.kit)
        .key(NAME);
    let name = row()
        .w_full()
        .h(38.0)
        .radius(size::SMALL_ROW_RADIUS)
        .clip_rounded(size::SMALL_ROW_RADIUS)
        .fill(ground(look))
        .border(1.0, t.input)
        .child(before)
        .child(row().w(1.0).h_full().fill(t.input))
        .child(row().grow(1.0).min_w(0.0).h_full().px(4.0).center_y().child(name.grow(1.0)));
    let seen = |public: bool, glyph: &'static Icon, said: &str, detail: &str| {
        let words = col()
            .grow(1.0)
            .min_w(0.0)
            .child(text(said.to_owned()).font(font::UI_MEDIUM).color(t.foreground))
            .child(text(detail.to_owned()).font(font::SMALL).color(t.muted_foreground));
        card(publishing.public == public, look, move |app: &mut App| {
            if let Some(publishing) = app.publishing().filter(|it| it.since.is_none()) {
                publishing.public = public;
            }
        })
        .key(if public { "public" } else { "private" })
        .label(said.to_owned())
        .description(detail.to_owned())
        .py(10.0)
        .child(icon(glyph, 16.0).color(t.muted_foreground).a11y_hidden())
        .child(words)
    };
    let cards = row()
        .key("cards")
        .w_full()
        .gap(GAP)
        .flex_wrap()
        .role("radiogroup")
        .label(texts.publish_visibility)
        .child(seen(false, &icons::LOCK, texts.publish_private, texts.publish_private_detail))
        .child(seen(true, &icons::WORLD, texts.publish_public, texts.publish_public_detail));
    let chevron = if publishing.more { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let more = row()
        .key("more")
        .min_h(size::TARGET)
        .gap(4.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(texts.publish_advanced)
        .expanded(publishing.more)
        .focusable(true)
        .hover_group()
        .on_press(|app: &mut App| {
            if let Some(publishing) = app.publishing() {
                publishing.more = !publishing.more;
            }
        })
        .child(icon(chevron, 14.0).color(t.muted_foreground).group_color(t.foreground))
        .child(
            text(texts.publish_advanced)
                .font(font::SMALL_MEDIUM)
                .color(t.muted_foreground)
                .group_color(t.foreground),
        );
    let rest = publishing.more.then(|| {
        let half = |key: &str, said: &str, field: El| {
            col().key(key.to_owned()).w(CARD).gap(6.0).child(label(said, look)).child(field)
        };
        let remote =
            input(&publishing.remote, texts.publish_remote, REMOTE, App::publish_remote).build(&theme.kit);
        let ways = SegmentedControl::new(&["SSH", "HTTPS"], Some(usize::from(publishing.https)))
            .key("ways")
            .label(texts.publish_protocol)
            .fit()
            .look(theme.segmented())
            .on_pick(|app: &mut App, at, _| {
                if let Some(publishing) = app.publishing().filter(|it| it.since.is_none()) {
                    publishing.https = at == 1;
                }
            })
            .build(&theme.kit);
        row()
            .key("rest")
            .w_full()
            .mt(4.0)
            .gap(GAP)
            .child(half("remote", texts.publish_remote, remote.key("publish-remote")))
            .child(half("protocol", texts.publish_protocol, row().child(ways)))
    });
    let under_way = publishing.since.map(|_| {
        let said = texts.publishing_to.replacen("{}", of, 1);
        told(look)
            .key("under-way")
            .role("status")
            .label(said.clone())
            .live_region(LiveRegion::Polite)
            .child(working(look, t.muted_foreground))
            .child(text(said).font(font::SMALL).color(t.muted_foreground))
    });
    let problem = publishing.problem.as_ref().filter(|_| publishing.since.is_none()).map(|it| {
        col()
            .key("problem")
            .w_full()
            .px(12.0)
            .py(8.0)
            .gap(2.0)
            .radius(size::SMALL_ROW_RADIUS)
            .fill(t.destructive.alpha(0.1))
            .border(1.0, t.destructive.alpha(0.4))
            .role("alert")
            .child(text(texts.publish_failed).font(font::SMALL_MEDIUM).color(theme.error))
            .child(
                text(crate::reason::said(it, texts))
                    .font(font::SMALL)
                    .color(theme.error)
                    .wrap()
                    .wrap_anywhere()
                    .selectable(true),
            )
    });
    col()
        .w_full()
        .gap(20.0)
        .child(titled("repository", texts.publish_name, name, look))
        .child(titled("visibility", texts.publish_visibility, cards, look))
        .child(col().key("advanced").w_full().items_start().child(more).children(rest))
        .children(under_way)
        .children(problem)
}

/// Around something that is only told.
fn told(look: &Look) -> El {
    let theme = &look.theme;
    let face = row().w_full().px(12.0).py(8.0).gap(8.0).center_y().radius(size::CONTROL_RADIUS);
    if theme.dark {
        face.fill(Color::WHITE.alpha(0.035))
    } else {
        face.fill(theme.t.muted.alpha(theme.t.muted.a * 0.4)).border(1.0, theme.t.input)
    }
}

fn summary(publishing: &Publishing, done: &Published, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let kind = publishing.chosen.unwrap_or(HostKind::Azure);
    let (title, detail) = match &done.problem {
        None => (
            texts.repository_published,
            texts.repository_live.replacen("{}", &done.branch, 1).replacen("{}", kind.name(), 1),
        ),
        Some(problem) => {
            let said = texts.repository_not_pushed.replacen("{}", &done.remote, 1);
            (texts.repository_created, format!("{said} {}", crate::reason::said(problem, texts)))
        }
    };
    let check = row().size(32.0, 32.0).center().radius(16.0).fill(t.success.alpha(0.15));
    let check = check.child(icon(&icons::CHECK, 16.0).color(t.success).a11y_hidden());
    let words = |said: &str, font, color| centered(said, font, color, 320.0);
    let page = done.page.clone();
    let open = texts.open_on.replacen("{}", kind.name(), 1);
    let open = Button::new(&open)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .build(look, move |_: &mut App, tx: &mut rune::Tx| drop(tx.open_url(&page)))
        .key("open")
        .w_full();
    col()
        .w_full()
        .gap(16.0)
        .child(
            col()
                .key("told")
                .w_full()
                .py(4.0)
                .gap(8.0)
                .items_center()
                .role("status")
                .live_region(LiveRegion::Polite)
                .child(check)
                .child(words(title, font::UI_MEDIUM, t.foreground).role("heading"))
                .child(words(&detail, font::SMALL, t.muted_foreground)),
        )
        .child(
            told(look)
                .key("name")
                .child(sign(kind, 14.0, t.muted_foreground))
                .child(text(done.name.clone()).font(MONO_SMALL).color(t.foreground).truncate().shrink())
                .child(spacer()),
        )
        .children((!done.page.is_empty()).then_some(open))
}
