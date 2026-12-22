//! The part of the first page about the projects that the agents know.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{KnownProject, Time};
use crucible_theme::{font, icons, size};
use rune::{El, ScrollSpec, TextStyle, col, icon, row, spacer, text};
use rune_kit::Checkbox;

use super::groups::{Group, groups, split};
use super::view::{GAP, LEAD, lead};
use super::{Found, SOURCES};
use crate::app::{App, Connection};
use crate::emblem;
use crate::overview::ago;
use crate::reason;

/// The list is as high as this at most.
const HIGH: f32 = 320.0;
const AROUND: f32 = 8.0;

/// Nothing if there is nothing to find.
pub fn part(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let sources = app.sources(texts)?;
    let quiet = |said: String| text(said).font(font::UI.lh(40.0)).color(t.muted_foreground);
    match &app.start.found {
        Found::Unasked => Some(ask(app, look, &sources)),
        Found::Looking => Some(col().child(
            quiet(texts.looking_for_projects.replace("{}", &sources)).key("looking").role("status").wrap(),
        )),
        Found::Failed(failure) => {
            let said = texts.projects_not_checked.replace("{}", &reason::said(failure, texts));
            let said = text(said).font(font::UI).color(t.muted_foreground).wrap().wrap_anywhere();
            let again = Button::new(texts.retry).kind(Kind::Ghost).size(Size::Sm);
            let again = again.build(look, App::find_projects).key("again");
            let line = row().key("failed").w_full().min_h(40.0).gap(GAP).center_y().role("alert");
            Some(col().child(line.child(said.grow(1.0).w(0.0)).child(again)))
        }
        // Whoever came back for it is told.
        Found::Known(known) if known.is_empty() => {
            app.start.again.then(|| col().child(quiet(texts.no_projects_found.into()).key("none").wrap()))
        }
        Found::Known(known) => Some(list(app, known, look, &sources)),
    }
}

/// Nothing is read before the user wants it.
fn ask(app: &App, look: &Look, sources: &str) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let free = app.start.bringing.is_none();
    let small = |said: String| text(said).font(font::SMALL).color(t.muted_foreground).wrap();
    let said = col()
        .key("said")
        .grow(1.0)
        .w(0.0)
        .child(text(texts.bring_projects).font(font::UI_MEDIUM).color(t.foreground).wrap())
        .child(small(texts.bring_projects_detail.replace("{}", sources)));
    let find = Button::new(texts.find_projects).kind(Kind::Outline).size(Size::Sm);
    let find = find
        .enabled(free && app.connection == Connection::Connected)
        .build(look, App::ask_for_projects)
        .key("find");
    let line = row()
        .key("find-line")
        .w_full()
        .min_h(40.0)
        .py(4.0)
        .gap(GAP)
        .center_y()
        .child(lead(icon(&icons::FOLDER_SEARCH, 16.0).color(t.muted_foreground).a11y_hidden()))
        .child(said)
        .child(find);
    let usage = Checkbox::new(!app.start.no_usage)
        .label(texts.also_usage)
        .content(small(texts.also_usage.into()))
        .wrap()
        .gap(GAP + 2.0)
        .disabled(!free)
        .on_toggle(|app: &mut App| app.start.no_usage = !app.start.no_usage)
        .build(&look.theme.kit)
        .key("usage")
        .grow(1.0)
        .w(0.0)
        .min_h(size::TARGET)
        .py(2.0);
    let usage = row().key("usage-line").w_full().py(2.0).pl(LEAD + GAP + 2.0).child(usage);
    col().child(line).child(usage)
}

fn list(app: &App, known: &[KnownProject], look: &Look, sources: &str) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (chosen, free) = (app.chosen_projects(), app.start.bringing.is_none());
    let usual = super::groups::usual(known, |it| app.is_project(it), (app.clock)());
    let some = !chosen.is_empty() && chosen.len() < known.len() && chosen != usual;
    let name = match chosen.len() {
        0 => texts.import_projects.to_owned(),
        count => (texts.import_some_projects)(count),
    };
    let said =
        col().child(text(name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).wrap()).child(
            text(texts.from_history.replace("{}", sources))
                .font(font::SMALL)
                .color(t.muted_foreground)
                .wrap(),
        );
    let all = Checkbox::new(!chosen.is_empty())
        .indeterminate(some)
        .label(name)
        .content(said)
        .wrap()
        .gap(GAP + 2.0)
        .disabled(!free)
        .on_toggle(App::choose_usual)
        .build(&look.theme.kit)
        .key("all")
        .grow(1.0)
        .w(0.0);
    let open = app.start.reviewing;
    let review = if open { texts.hide_projects.to_owned() } else { (texts.review_all)(known.len()) };
    let review = Button::new(&review)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .after(if open { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN })
        .build(look, move |app: &mut App| app.start.reviewing = !open);
    let head = row()
        .key("head")
        .w_full()
        .min_h(40.0)
        .py(4.0)
        .pl(2.0)
        .gap(GAP)
        .center_y()
        .child(row().key("choose").grow(1.0).w(0.0).child(all))
        .child(review.key("review").expanded(open));
    let choice = open.then(|| choice(app, known, chosen.len(), look));
    col().child(head).children(choice)
}

/// All that were found, each to be chosen.
fn choice(app: &App, known: &[KnownProject], chosen: usize, look: &Look) -> El {
    let (t, texts, free) = (&look.theme.t, look.texts, app.start.bringing.is_none());
    let said =
        texts.chosen_of.replacen("{}", &chosen.to_string(), 1).replacen("{}", &known.len().to_string(), 1);
    let pick = |name, key: &'static str, on: bool, fits: bool| {
        let pick = Button::new(name).kind(Kind::Ghost).size(Size::Xs).enabled(free && fits);
        pick.build(look, move |app: &mut App| app.choose_every(on)).key(key)
    };
    let head = row()
        .key("choice-head")
        .w_full()
        .px(AROUND)
        .gap(4.0)
        .center_y()
        .child(text(said).key("count").role("status").font(font::SMALL).color(t.muted_foreground))
        .child(spacer())
        .child(pick(texts.choose_all, "every", true, chosen < known.len()))
        .child(pick(texts.choose_none, "none", false, chosen > 0));
    let rows = Rows { app, look, free, chosen: app.chosen_projects() };
    let (repositories, other) = groups(known);
    let mut lines: Vec<El> = repositories.iter().map(|it| rows.group(it)).collect();
    lines.extend((!other.is_empty()).then(|| rows.others(&other)));
    let lines = col().key("lines").w_full().pr(12.0).gap(2.0).children(lines);
    let list = col().key("list").w_full().mt(4.0).max_h(HIGH).scroll(ScrollSpec::default()).child(lines);
    // So that the boxes stand below the one above them.
    col().key("choice").mx(-6.0).mt(4.0).child(head).child(list)
}

struct Rows<'a> {
    app: &'a App,
    look: &'a Look,
    free: bool,
    chosen: std::collections::BTreeSet<String>,
}

impl Rows<'_> {
    /// A box for these folders, some or all of which may be chosen.
    fn tick(&self, name: &str, roots: Vec<String>) -> El {
        let count = roots.iter().filter(|it| self.chosen.contains(*it)).count();
        let every = count == roots.len();
        Checkbox::new(every)
            .indeterminate(count > 0 && !every)
            .label(name)
            .hide_label()
            .disabled(!self.free)
            .on_toggle(move |app: &mut App| app.choose_roots(&roots, !every))
            .build(&self.look.theme.kit)
            .key("tick")
            .padding(4.0)
            .mx(-4.0)
            .my(-4.0)
    }

    fn line(&self, key: String) -> El {
        let t = &self.look.theme.t;
        let line =
            row().key(key).w_full().px(AROUND).py(6.0).gap(10.0).center_y().radius(size::CONTROL_RADIUS);
        line.hover(t.muted.alpha(t.muted.a * 0.4))
    }

    /// The button that shows or hides what is in a group.
    fn fold(&self, name: &str, strong: bool, open: bool, end: El, press: impl Fn(&mut App) + 'static) -> El {
        let t = &self.look.theme.t;
        let (font, ink) =
            if strong { (font::UI_MEDIUM, t.foreground) } else { (font::UI, t.muted_foreground) };
        let turned = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        row()
            .key("fold")
            .grow(1.0)
            .w(0.0)
            .min_h(size::TARGET)
            .my(-2.0)
            .gap(6.0)
            .center_y()
            .role("button")
            .focusable(true)
            .label(name.to_owned())
            .expanded(open)
            .on_press(press)
            .child(icon(turned, 14.0).color(t.muted_foreground).a11y_hidden())
            .child(text(name.to_owned()).font(font).color(ink).truncate().shrink())
            .child(spacer())
            .child(end)
    }

    fn group(&self, group: &Group) -> El {
        if let [only] = group.projects[..] {
            return self.project(only, Some(&group.name), false);
        }
        let open = !self.app.start.closed.contains(&group.key);
        let agents = group.projects.iter().flat_map(|it| &it.agents);
        let end = self.meta(Some(agents.map(String::as_str).collect()), group.threads(), group.latest());
        let key = group.key.clone();
        let fold = self.fold(&group.name, true, open, end, move |app| {
            let closed = &mut app.start.closed;
            if !closed.remove(&key) {
                closed.insert(key.clone());
            }
        });
        let roots = group.projects.iter().map(|it| it.root.clone()).collect();
        let head = self.line("head".into()).child(self.tick(&group.name, roots)).child(fold);
        let inside = group.projects.iter().filter(|_| open).map(|it| self.project(it, None, true));
        col().key(group.key.clone()).w_full().child(head).children(inside)
    }

    /// The folders that are no repository, which few people want.
    fn others(&self, projects: &[&KnownProject]) -> El {
        let (t, texts, open) = (&self.look.theme.t, self.look.texts, self.app.start.others);
        let count = text((texts.folder_count)(projects.len())).font(font::SMALL).color(t.muted_foreground);
        let press = move |app: &mut App| app.start.others = !open;
        let fold = self.fold(texts.other_folders, false, open, count, press);
        let roots = projects.iter().map(|it| it.root.clone()).collect();
        let head = self.line("head".into()).child(self.tick(texts.other_folders, roots)).child(fold);
        let inside = projects.iter().filter(|_| open).map(|it| self.project(it, None, true));
        col().key("others").w_full().child(head).children(inside)
    }

    fn project(&self, project: &KnownProject, name: Option<&str>, inside: bool) -> El {
        const PATH: TextStyle = TextStyle { size: 12.0, line_height: 16.0, ..font::CODE };
        const PATH_SMALL: TextStyle = TextStyle { size: 11.0, line_height: 16.0, ..font::CODE };
        let t = &self.look.theme.t;
        let (folder, last) = split(&project.root);
        let (font, ink) =
            if name.is_some() { (PATH_SMALL, t.muted_foreground) } else { (PATH, t.foreground) };
        let part = |it: &str| text(it.to_owned()).font(font).color(ink).truncate();
        let path = row()
            .key("path")
            .min_w(0.0)
            .shrink()
            .child(part(folder).key("folder").shrink())
            .child(part(last).key("last"));
        let title = name.map(|it| {
            text(it.to_owned()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate().shrink()
        });
        let agents = (!inside).then(|| project.agents.iter().map(String::as_str).collect());
        let content = row().w_full().gap(8.0).center_y().children(title).child(path);
        let (root, on) = (project.root.clone(), self.chosen.contains(&project.root));
        let check = Checkbox::new(on)
            .label(name.unwrap_or(last))
            .description(project.root.clone())
            .content(content)
            .gap(10.0)
            .disabled(!self.free)
            .on_toggle(move |app: &mut App| app.choose_roots(std::slice::from_ref(&root), !on))
            .build(&self.look.theme.kit)
            .key("check")
            .grow(1.0)
            .w(0.0)
            .min_h(size::TARGET)
            .my(if name.is_some() { -2.0 } else { -4.0 });
        let meta = self.meta(agents, project.threads, project.latest);
        let line = self.line(project.root.clone()).child(check).child(meta).help(&project.root);
        if inside { line.pl(32.0) } else { line }
    }

    /// Which agents worked there, how many conversations there are and how old the last one is.
    fn meta(&self, agents: Option<Vec<&str>>, threads: u32, latest: Option<Time>) -> El {
        let t = &self.look.theme.t;
        let said = |it: String, wide: f32| {
            row().w(wide).justify_end().child(text(it).font(font::SMALL).color(t.muted_foreground))
        };
        let signs = SOURCES.map(|(provider, _)| {
            let here = agents.iter().flatten().any(|name| self.is_of(name, provider));
            let sign = here.then(|| emblem::agent(provider, self.look, 12.0));
            row().size(16.0, 16.0).center().children(sign)
        });
        let age = latest.map_or_else(String::new, |it| ago(it, self.app.now, self.look.texts));
        row()
            .key("meta")
            .gap(4.0)
            .center_y()
            .children(signs)
            .child(said(threads.to_string(), 40.0))
            .child(said(age, 60.0))
    }

    /// The daemon names the accounts, and one agent may have several.
    fn is_of(&self, name: &str, provider: &str) -> bool {
        self.app.accounts.iter().any(|it| it.name == name && it.provider == provider)
    }
}
