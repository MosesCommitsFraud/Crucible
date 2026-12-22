//! What source control goes through on the computer: Git, and the servers repositories are on. The measures and the
//! words are those of DevBench, see THIRD_PARTY_NOTICES.md.

mod github;
mod trackers;

use std::collections::BTreeSet;
use std::f32::consts::PI;

use crucible_kit::{Button, Kind, Look, Size, Tone, badge, empty, skeleton, spinner};
use crucible_proto::{Failure, HostKind, HostSeen, HostSign};
use crucible_theme::{font, icons, marks, programs, size};
use rune::{Color, Cursor, El, Shadow, Span, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{ControlSize, Switch};

use super::lines::{card, headed, held};
use crate::app::App;

/// The lines of what something means stand a little closer than elsewhere.
const DETAIL: TextStyle = TextStyle { line_height: 18.0, ..font::SMALL };
/// How large the sign of a server is.
const MARK: f32 = 18.0;

#[derive(Default)]
pub struct Forges {
    /// What Git says about itself, and the servers.
    pub known: Option<(Option<String>, Vec<HostSeen>)>,
    asking: bool,
    pub failed: Option<Failure>,
    /// The rows whose details are open, by their keys.
    pub open: BTreeSet<String>,
    /// Whether the names of accounts can be read.
    shown: bool,
}

impl App {
    /// Asks every time, because a program may have been installed or somebody signed in since.
    pub fn ask_forges(&mut self) {
        if let Some(link) = &self.link {
            self.forges.asking = true;
            link.forges();
        }
    }

    pub fn forges_known(&mut self, answer: Result<(Option<String>, Vec<HostSeen>), Failure>) {
        self.forges.asking = false;
        match answer {
            Ok(known) => (self.forges.known, self.forges.failed) = (Some(known), None),
            Err(failure) => self.forges.failed = Some(failure),
        }
    }
}

pub fn groups(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let hosts = &app.forges;
    let mut page = match &hosts.known {
        Some((git, seen)) => {
            let seen = seen.iter().map(|it| host(app, it, look, layer)).collect();
            vec![
                headed(
                    "version-control",
                    head(look, texts.version_control, Some(rescan(app, look))),
                    card(look, vec![vcs(app, git.as_deref(), look), jujutsu(app, look)]),
                ),
                headed("hosts", head(look, texts.hosts, None), card(look, seen)),
            ]
        }
        None if hosts.failed.is_some() => vec![nothing(app, look)],
        None => vec![
            headed(
                "version-control",
                head(look, texts.version_control, Some(rescan(app, look))),
                card(look, waiting(look)),
            ),
            headed("hosts", head(look, texts.hosts, None), card(look, waiting(look))),
        ],
    };
    page.push(trackers::group(app, look, layer));
    page
}

/// The title of a group, with something at its end.
fn head(look: &Look, title: &str, end: Option<El>) -> El {
    let words = text(title.to_owned()).key("title").font(font::SECTION).color(look.theme.t.foreground).wrap();
    let head = row().key("head").w_full().min_h(28.0).px(16.0).gap(8.0).center_y().justify_between();
    head.child(words.shrink()).children(end)
}

fn rescan(app: &App, look: &Look) -> El {
    let t = &look.theme.t;
    if app.forges.asking {
        let turning = spinner(look, 14.0, t.muted_foreground);
        return row().key("rescan").size(24.0, 24.0).center().child(turning);
    }
    Button::sign(&icons::REFRESH, look.texts.rescan)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .sign_size(14.0)
        .help(look.texts.rescan_detail)
        .build(look, |app: &mut App, _: &mut Tx| app.ask_forges())
        .key("rescan")
}

/// What is shown before anything was found out and nothing could be.
fn nothing(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let (title, said) = match &app.forges.failed {
        Some(failure) => (texts.not_scanned, crate::reason::said(failure, texts)),
        None => (texts.nothing_detected, texts.nothing_detected_detail.to_owned()),
    };
    let scan = Button::new(texts.scan)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .glyph(&icons::REFRESH)
        .enabled(!app.forges.asking)
        .build(look, |app: &mut App, _: &mut Tx| app.ask_forges());
    let empty = empty(look, &icons::GIT_PULL_REQUEST, title, &said, Some(scan.key("scan")));
    headed("version-control", head(look, texts.server_environment, None), card(look, vec![empty]))
}

fn waiting(look: &Look) -> Vec<El> {
    let line = |at: usize| {
        let first = row()
            .gap(8.0)
            .center_y()
            .child(row().size(20.0, 20.0).center().child(skeleton(look, MARK).w(MARK)))
            .child(skeleton(look, 16.0).w(112.0).radius(8.0))
            .child(skeleton(look, 20.0).w(56.0).radius(10.0));
        let about = col().gap(8.0).child(first).child(skeleton(look, 12.0).w(320.0).radius(6.0));
        let end = row().gap(8.0).center_y();
        let end = end.child(skeleton(look, 28.0).w(28.0)).child(skeleton(look, 20.0).w(36.0).radius(10.0));
        let line = row().key(format!("waiting-{at}")).w_full().px(16.0).py(12.0).gap(12.0).center_y();
        line.justify_between().child(about).child(end)
    };
    (0..2).map(line).collect()
}

/// A sign with a dot at its corner that says whether it can be used.
fn mark(look: &Look, sign: El, dot: Color) -> El {
    let ring = Shadow { spread: 2.0, color: look.theme.t.background, ..Shadow::default() };
    let dot = el().key("dot").size(8.0, 8.0).radius(4.0).fill(dot).box_shadow(ring).absolute(-2.0, -2.0);
    row().key("mark").size(20.0, 20.0).center().child(sign).child(dot).a11y_hidden()
}

/// The dot of what cannot be used.
fn quiet(look: &Look) -> Color {
    let ink = look.theme.t.muted_foreground;
    ink.alpha(ink.a * 0.35)
}

/// What the lines below a name are written in.
fn faint(look: &Look) -> Color {
    let ink = look.theme.t.muted_foreground;
    ink.alpha(ink.a * 0.8)
}

/// A sign in the colour of the words around it.
fn plain(look: &Look, glyph: &'static rune::Icon) -> El {
    let ink = look.theme.t.foreground;
    icon(glyph, MARK).color(ink.alpha(ink.a * 0.8)).a11y_hidden()
}

/// Something that can be used, or not yet.
struct Row<'a> {
    key: &'a str,
    name: &'a str,
    mark: El,
    /// Behind the name.
    beside: Vec<El>,
    said: El,
    /// At the end of the row.
    end: Option<El>,
    /// What the row opens, if there is more about it.
    more: Option<Box<dyn FnOnce() -> El + 'a>>,
}

impl Row<'_> {
    fn build(self, app: &App, look: &Look) -> El {
        let t = &look.theme.t;
        let open = app.forges.open.contains(self.key);
        let name =
            text(self.name.to_owned()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate();
        let names = row().key("named").w_full().gap(8.0).center_y().flex_wrap();
        let names = names.child(self.mark).child(name.shrink()).children(self.beside);
        let about = col().key("about").w(0.0).grow(1.0).gap(4.0).child(names).child(self.said);
        let toggle = self.more.is_some().then(|| {
            let key = self.key.to_owned();
            let said = look.texts.details_of.replace("{}", self.name);
            let button = Button::sign(&icons::CHEVRON_DOWN, &said).kind(Kind::GhostMuted).size(Size::Xs);
            let button = button.sign_size(14.0).build(look, move |app: &mut App, _: &mut Tx| {
                if !app.forges.open.remove(&key) {
                    app.forges.open.insert(key.clone());
                }
            });
            button.key("toggle").expanded(open).rotate(if open { PI } else { 0.0 })
        });
        let end = row().key("end").gap(8.0).center_y().children(toggle).children(self.end);
        let head = row().key("line").w_full().px(16.0).py(12.0).gap(12.0).center_y().child(about).child(end);
        let more = self
            .more
            .filter(|_| open)
            .map(|it| col().key("details").w_full().px(16.0).pt(4.0).pb(16.0).child(it()));
        let ground = t.muted.alpha(t.muted.a * 0.2);
        col().key(self.key.to_owned()).w_full().hover_fill(ground).child(head).children(more)
    }
}

/// A switch that only says something.
fn fixed(look: &Look, name: &str, on: bool) -> El {
    let switch = Switch::new(on)
        .key("choice")
        .label(name)
        .hide_label()
        .control_size(ControlSize::Regular)
        .build(&look.theme.kit);
    row().key("fixed").center_y().opacity(0.64).inert().child(switch)
}

/// Words with parts in code letters, which stand between backticks.
fn coded(look: &Look, words: &str, ink: Color) -> El {
    let (words, parts) = parted(look, words);
    text(words).font(DETAIL).color(ink).wrap().wrap_anywhere().spans(parts)
}

/// The words without their backticks, and how the parts between them look.
fn parted(look: &Look, words: &str) -> (String, Vec<Span>) {
    /// A little room between the letters and the end of their ground.
    const THIN: char = '\u{2009}';
    let (mut plain, mut parts) = (String::new(), Vec::new());
    for (at, part) in words.split('`').enumerate() {
        if at % 2 == 0 {
            plain.push_str(part);
            continue;
        }
        let start = plain.len();
        plain.push(THIN);
        parts.push(Span::new(plain.len(), plain.len() + part.len()).mono().size(11.0));
        plain.push_str(part);
        plain.push(THIN);
        parts.push(Span::new(start, plain.len()).bg(look.theme.t.muted, 2.0));
    }
    (plain, parts)
}

/// The same with a link behind them.
fn linked(look: &Look, words: &str, ink: Color, link: &str, to: String) -> El {
    let front = look.theme.t.foreground;
    let name = text(link.to_owned()).key("name").font(font::SMALL_MEDIUM).color(front);
    let link = row()
        .key("go")
        // It is higher than the words because it can be pressed.
        .min_h(size::TARGET)
        .my((DETAIL.line_height - size::TARGET) / 2.0)
        .gap(2.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("link")
        .label(link.to_owned())
        .help(to.clone())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(name)
        .child(icon(&icons::EXTERNAL_LINK, 12.0).color(front).a11y_hidden())
        .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&to)));
    row().flex_wrap().gap(4.0).center_y().child(coded(look, words, ink).key("words")).child(link)
}

/// The name of an account, which cannot be read before somebody presses it: it may be on somebody's screen.
fn account(look: &Look, name: &str, shown: bool) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    /// How far the veil goes beyond the letters.
    const BEYOND: f32 = 3.0;
    const STYLE: TextStyle = TextStyle { size: 11.0, line_height: 16.0, ..font::CODE };
    let words = if shown { name.to_owned() } else { scrambled(name) };
    let wide = rune::text::measure(&words, &[], STYLE, None).0.ceil();
    let words = text(words).key("words").font(STYLE).color(t.muted_foreground);
    let veil = (!shown).then(|| {
        let veil = el().key("veil").absolute(-BEYOND, -BEYOND).size(wide + 2.0 * BEYOND, 16.0 + 2.0 * BEYOND);
        veil.backdrop_blur(4.0).a11y_hidden()
    });
    row()
        .key("account")
        .min_h(size::TARGET)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(if shown { name.to_owned() } else { texts.account_hidden.to_owned() })
        .help(if shown { texts.hide_account } else { texts.show_account })
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(row().child(words.a11y_hidden()).children(veil))
        .on_press(|app: &mut App| app.forges.shown = !app.forges.shown)
}

/// Letters as long as the name, that say nothing about it.
fn scrambled(name: &str) -> String {
    const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut state =
        name.bytes().fold(0x811c_9dc5_u32, |it, byte| (it ^ u32::from(byte)).wrapping_mul(0x0100_0193));
    let letter = |it: char| {
        if matches!(it, '@' | '.' | '-' | '_') {
            return it;
        }
        state = (state ^ (state >> 13)).wrapping_mul(0x85eb_ca6b);
        state = (state ^ (state >> 16)).wrapping_mul(0xc2b2_ae35);
        char::from(LETTERS[state as usize % LETTERS.len()])
    };
    name.chars().map(letter).collect()
}

fn version(look: &Look, said: Option<&str>) -> Option<El> {
    let ink = look.theme.t.muted_foreground;
    let style = TextStyle { size: 12.0, ..font::CODE };
    said.map(|it| text(it.to_owned()).key("version").font(style).color(ink).truncate().shrink())
}

fn vcs(app: &App, found: Option<&str>, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let said = match found {
        Some(_) => texts.available.to_owned(),
        None => texts.not_available.replace("{}", texts.install_git),
    };
    let line = Row {
        key: "git",
        name: "Git",
        mark: mark(look, marks::GIT.build(MARK), if found.is_some() { t.success } else { t.warning }),
        beside: version(look, found).into_iter().collect(),
        said: coded(look, &said, faint(look)).key("said"),
        end: Some(fixed(look, &texts.availability.replace("{}", "Git"), found.is_some())),
        more: None,
    };
    line.build(app, look)
}

fn jujutsu(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let line = Row {
        key: "jujutsu",
        name: "Jujutsu",
        mark: mark(look, marks::JUJUTSU.build(MARK), quiet(look)),
        beside: vec![badge(look, Tone::Warning, texts.coming_soon, true)],
        said: coded(look, &texts.support_soon.replace("{}", "Jujutsu"), faint(look)).key("said"),
        end: None,
        more: None,
    };
    line.build(app, look).opacity(0.8)
}

/// The key of the row, which the search of the settings knows too.
pub(super) fn key(kind: HostKind) -> &'static str {
    match kind {
        HostKind::Github => "github",
        HostKind::Gitlab => "gitlab",
        HostKind::Forgejo => "forgejo",
        HostKind::Bitbucket => "bitbucket",
        HostKind::Azure => "azure",
    }
}

fn hint(kind: HostKind, look: &Look) -> &'static str {
    let texts = look.texts;
    match kind {
        HostKind::Github => texts.install_gh,
        HostKind::Gitlab => texts.install_glab,
        HostKind::Forgejo => texts.install_fj,
        HostKind::Bitbucket => texts.add_bitbucket,
        HostKind::Azure => texts.install_az,
    }
}

/// How things are with a server, in one or two lines.
fn summary(app: &App, seen: &HostSeen, look: &Look) -> El {
    let texts = look.texts;
    let (name, ink) = (seen.kind.name(), faint(look));
    let said = match &seen.sign {
        _ if !seen.there() => texts.not_available.replace("{}", hint(seen.kind, look)),
        HostSign::In { account: who, .. } if !who.is_empty() => {
            let words = text(texts.authenticated_as).font(DETAIL).color(ink);
            // It is higher than the words because it can be pressed.
            let who = account(look, who, app.forges.shown).my(-3.0);
            return row().key("said").gap(4.0).center_y().child(words).child(who);
        }
        HostSign::In { .. } => texts.authenticated.to_owned(),
        HostSign::Off => texts.every_host_off.replace("{}", name),
        HostSign::Out if seen.program.is_empty() => texts.available_hint.replace("{}", hint(seen.kind, look)),
        HostSign::Out => texts.host_not_signed_in.replace("{name}", name).replace("{tool}", &seen.program),
        HostSign::Unknown { said } => {
            let said = if said.is_empty() { hint(seen.kind, look) } else { said };
            texts.host_not_verified.replace("{name}", name).replace("{said}", said)
        }
    };
    coded(look, &said, ink).key("said")
}

fn host(app: &App, seen: &HostSeen, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts, kind) = (&look.theme.t, look.texts, seen.kind);
    let (name, key) = (kind.name(), key(kind));
    let sign = match kind {
        HostKind::Github => plain(look, &programs::GITHUB),
        HostKind::Gitlab => marks::GITLAB.build(MARK),
        HostKind::Forgejo => marks::FORGEJO.build(MARK),
        HostKind::Bitbucket => marks::BITBUCKET.build(MARK),
        HostKind::Azure => marks::AZURE.build(MARK),
    };
    let out = matches!(seen.sign, HostSign::Out | HostSign::Off) && seen.there();
    let out = out.then(|| badge(look, Tone::Secondary, texts.not_authenticated, true));
    let on = app.state.repos.offers(kind);
    let offer = Switch::new(on)
        .key("choice")
        .label(texts.offer_host_named.replace("{}", name))
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle_tx(move |app: &mut App, _: &mut Tx| {
            app.set_repos(|it| {
                it.offered.insert(kind, !on);
            });
        })
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y()
        .help(texts.offer_host);
    let more: Option<Box<dyn FnOnce() -> El + '_>> = match kind {
        HostKind::Github => Some(Box::new(|| github::details(app, seen, look, layer))),
        HostKind::Bitbucket => Some(Box::new(|| trackers::bitbucket(app, look))),
        _ => None,
    };
    let line = Row {
        key,
        name,
        mark: mark(look, sign, if seen.ready() { t.success } else { quiet(look) }),
        beside: version(look, seen.version.as_deref()).into_iter().chain(out).collect(),
        said: summary(app, seen, look),
        end: Some(held(look, offer)),
        more,
    };
    line.build(app, look)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_name_says_nothing_but_how_long_it_is() {
        let hidden = scrambled("anna.b@example.org");
        assert_eq!(hidden.len(), "anna.b@example.org".len());
        assert!(!hidden.contains("anna") && hidden.contains('@'), "{hidden}");
        assert_eq!(hidden, scrambled("anna.b@example.org"));
    }
}
