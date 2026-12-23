//! Which computers the rules that a daemon keeps by itself are for: all that are connected, or one of them.

use crucible_kit::Look;
use crucible_proto::{Command, Terms};
use crucible_theme::{font, size};
use rune::{El, FocusGroupAxis, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};

use super::scope::{all_first, choice, face};
use crate::app::App;
use crate::handing::Home;
use crate::others::Reach;

const ENVIRONMENTS: &str = "scope-environments";

fn key(home: Option<&Home>) -> String {
    match home {
        None => "scope-everywhere".into(),
        Some(None) => "scope-on-here".into(),
        Some(Some(address)) => format!("scope-on-{address}"),
    }
}

impl App {
    pub(super) fn ruled(&self) -> Vec<Home> {
        let homes = self.homes().into_iter();
        homes.filter(|it| it.is_none() || self.reach_of(it) == Reach::Connected).collect()
    }

    /// The computer whose rules are shown, `None` for all. One that is gone meanwhile is none, and a project has no
    /// rules of its own.
    pub fn scope_home(&self) -> Option<Home> {
        let chosen = self.scope_home.as_ref().filter(|_| self.scope().is_none())?;
        self.ruled().into_iter().find(|it| it == chosen)
    }

    pub fn show_scope_home(&mut self, home: Option<Home>) {
        self.scope_home = home;
        self.popped = None;
    }

    pub(super) fn terms_of(&self, home: &Home) -> Terms {
        let there = |it: &std::sync::Arc<str>| self.others.get(it).and_then(|it| it.terms);
        home.as_ref().and_then(there).unwrap_or(self.state.terms)
    }

    /// The rules that are shown: of the one that was chosen, or else of this computer.
    pub fn terms(&self) -> Terms {
        self.terms_of(&self.scope_home().unwrap_or_default())
    }

    /// Whether the computers that are shown do not all do the same.
    pub fn is_mixed<T: PartialEq>(&self, said: impl Fn(Terms) -> T) -> bool {
        let mine = said(self.terms());
        self.scope_home().is_none() && self.ruled().iter().any(|it| said(self.terms_of(it)) != mine)
    }

    /// Changes one rule for all that are shown. What else differs between them stays as it is.
    pub fn change_terms(&mut self, change: impl Fn(&mut Terms)) {
        let shown = self.scope_home().map_or_else(|| self.ruled(), |it| vec![it]);
        for home in shown {
            let was = self.terms_of(&home);
            let mut terms = was;
            change(&mut terms);
            if let Some(link) = self.link.as_ref().filter(|_| terms != was) {
                link.run_on(home.as_deref(), Command::SetTerms { terms });
            }
        }
    }
}

/// The second half of the sentence above the page: which computer is chosen, or all of them.
pub fn environments(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let all = app.ruled();
    if app.scope().is_some() || all.len() < 2 {
        return here(app, look, layer);
    }
    half(app, look, &all, app.scope_home(), layer)
}

/// The same where the settings are those of this computer alone.
pub fn here(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    half(app, look, &[None], Some(None), layer)
}

fn half(app: &App, look: &Look, all: &[Home], chosen: Option<Home>, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let picture = |it: &Home| icon(app.picture_of(it), 14.0).color(t.muted_foreground).a11y_hidden();
    let name = chosen.as_ref().map_or(texts.all_environments.to_owned(), |it| app.name_of(it));
    let open = app.popped == Some(ENVIRONMENTS);
    let first = key(chosen.as_ref());
    let face = face(&name, texts.scope_environments, chosen.as_ref().map(picture), open, look)
        .key(ENVIRONMENTS)
        .on_press(move |app: &mut App, tx: &mut Tx| app.pop(ENVIRONMENTS, first.clone(), tx));
    let mut popover = Popover::new("scope-environment-choices")
        .trigger(face)
        .label(texts.scope_environments)
        .open(open)
        .placement(Placement::BottomStart)
        .padding(5.0)
        .width(298.0)
        .on_close(|app: &mut App| app.popped = None);
    if open {
        let line = |it: Option<Home>, picture: Option<El>, name: &str| {
            let line = choice(name, picture, it == chosen, look).key(key(it.as_ref()));
            line.on_press(move |app: &mut App| app.show_scope_home(it.clone()))
        };
        let every = (all.len() > 1).then(|| all_first(line(None, None, texts.all_environments), look));
        let list = col()
            .key("environments")
            .w_full()
            .focus_group()
            .focus_group_axis(FocusGroupAxis::Vertical)
            .no_focus_follows()
            .children(every.into_iter().flatten())
            .children(all.iter().map(|it| line(Some(it.clone()), Some(picture(it)), &app.name_of(it))));
        popover = popover.child(list);
    }
    let word = if chosen.is_some() { texts.applies_on } else { texts.applies_across };
    let word = text(word).key("words").font(font::UI).color(t.muted_foreground);
    let half = row().key("across").min_w(0.0).gap(6.0).center_y().min_h(size::TARGET);
    half.child(word).child(popover.build(&look.theme.kit, layer))
}
