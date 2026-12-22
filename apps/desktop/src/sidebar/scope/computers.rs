//! The computers the list shows, chosen at the foot of the menu of projects. After T3 Code, see
//! THIRD_PARTY_NOTICES.md.

use crucible_kit::{Look, Texts};
use crucible_proto::ProjectId;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::Checkbox;

use super::Scope;
use crate::app::App;
use crate::handing::Home;
use crate::others::Thing;
use crate::overview::Only;

const LINE: f32 = 28.0;
/// As high as the list of them gets before it scrolls.
const HIGH: f32 = 224.0;

impl App {
    /// Whether the list leaves out what is on the computer of this.
    pub fn leaves_out(&self, thing: Thing) -> bool {
        let without = &self.list.only.without;
        !without.is_empty() && without.contains(&self.home_of(thing))
    }

    /// Whether a project, or one that is the same, is on a computer the list shows.
    pub fn lists_project(&self, project: ProjectId) -> bool {
        self.list.only.without.is_empty()
            || self.alike(project).iter().any(|it| !self.leaves_out(Thing::Project(it.id)))
    }

    /// The computers the list shows, and how many there are.
    fn listed_homes(&self) -> (Vec<Home>, usize) {
        let mut homes = self.homes();
        let all = homes.len();
        homes.retain(|it| !self.list.only.without.contains(it));
        (homes, all)
    }

    /// What the list is limited to of the computers, if it is.
    pub(super) fn homes_said(&self, texts: &Texts) -> Option<String> {
        let (shown, all) = self.listed_homes();
        (shown.len() < all).then(|| match shown.as_slice() {
            [] => texts.no_environments.to_owned(),
            [one] => self.name_of(one),
            more => texts.environments_count.replacen("{}", &more.len().to_string(), 1),
        })
    }

    /// Leaves out what is on these. A project that is on no other is not chosen any more.
    pub fn leave_out(&mut self, without: Vec<Home>, tx: &mut Tx) {
        let nothing = self.homes().iter().all(|it| without.contains(it));
        self.list.only.without = without;
        let mut projects = self.list.only.projects.clone();
        if !nothing {
            projects.retain(|it| self.lists_project(*it));
        }
        self.limit(Only { projects, ..self.list.only.clone() });
        tx.scroll_to_y("column", 0.0);
    }

    fn turn_home(&mut self, home: &Home, tx: &mut Tx) {
        let mut without = self.list.only.without.clone();
        match without.iter().position(|it| it == home) {
            Some(at) => _ = without.remove(at),
            None => without.push(home.clone()),
        }
        self.leave_out(without, tx);
    }

    fn turn_all_homes(&mut self, tx: &mut Tx) {
        let limited = self.homes().iter().any(|it| self.list.only.without.contains(it));
        let without = if limited { Vec::new() } else { self.homes() };
        self.leave_out(without, tx);
    }
}

/// Nothing where there is only this computer.
pub(super) fn filter(app: &App, scope: &Scope, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let (shown, all) = app.listed_homes();
    if all < 2 {
        return None;
    }
    let said = app.homes_said(texts).unwrap_or_else(|| texts.all_environments.to_owned());
    let open = scope.computers;
    let chevron = if open { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN };
    let head = line("computers", look)
        .role("button")
        .label(said.clone())
        .expanded(open)
        .focusable(true)
        .child(sign(&icons::SERVER, size::ICON, look))
        .child(name(&said, look))
        .child(sign(chevron, 14.0, look))
        .on_press(|app: &mut App| {
            if let Some(scope) = &mut app.list.scope {
                scope.computers = !scope.computers;
            }
        });
    let list = open.then(|| {
        let every = Checkbox::new(shown.len() == all).indeterminate(!shown.is_empty() && shown.len() < all);
        let every = choice("every", every, texts.all_environments, look, App::turn_all_homes)
            .child(name(texts.all_environments, look));
        let homes = app.homes().into_iter().enumerate().map(|(at, home)| {
            let own = home
                .is_none()
                .then(|| text(texts.this_machine).key("own").font(font::SMALL).color(t.muted_foreground));
            let glyph = sign(app.picture_of(&home), 14.0, look);
            let (said, check) = (app.name_of(&home), Checkbox::new(shown.contains(&home)));
            let turn = move |app: &mut App, tx: &mut Tx| app.turn_home(&home, tx);
            choice(&format!("computer-{at}"), check, &said, look, turn)
                .child(glyph)
                .child(name(&said, look))
                .children(own)
        });
        col()
            .key("homes")
            .w_full()
            .max_h(HIGH)
            .min_h(0.0)
            .shrink()
            .scroll(ScrollSpec::default())
            .role("group")
            .label(texts.filter_environments)
            .child(every)
            .children(homes)
    });
    Some(
        col()
            .key("filter")
            .w_full()
            .min_h(0.0)
            .shrink()
            .padding(4.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], t.border.alpha(t.border.a * 0.7))
            .child(head)
            .children(list),
    )
}

fn line(key: &str, look: &Look) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .h(LINE)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .hover(look.theme.t.accent)
        .cursor(Cursor::Pointer)
}

fn choice(
    key: &str,
    check: Checkbox,
    said: &str,
    look: &Look,
    turn: impl Fn(&mut App, &mut Tx) + Clone + 'static,
) -> El {
    let check = check.label(said).hide_label().on_toggle_tx(turn.clone()).build(&look.theme.kit);
    // It can be hit as large as the line is high.
    let check = check.key("take").padding(4.0).mx(-4.0).my(-4.0);
    line(key, look).child(check).on_press(turn)
}

fn sign(glyph: &'static Icon, side: f32, look: &Look) -> El {
    icon(glyph, side).color(look.theme.t.muted_foreground).a11y_hidden()
}

fn name(said: &str, look: &Look) -> El {
    text(said.to_owned())
        .key("name")
        .font(font::UI)
        .color(look.theme.t.foreground)
        .truncate()
        .w(0.0)
        .grow(1.0)
}
