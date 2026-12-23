//! The profiles of the browser: each keeps its own cookies and logins. One of them is what new browsers and agents
//! use.

use crucible_kit::{Button, Kind, Look, Size, Tone, badge, ground};
use crucible_proto::{BrowserProfile, Cookies, ProfileId};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, col, el, row, text};
use rune_kit::{Menu, MenuItem, MenuState, Placement, TextInput};

use crate::app::App;
use crate::confirm::Confirm;
use crate::others::Reach;
use crate::settings::lines::line_with;

/// How wide the field for a name is at most.
const NAME: f32 = 224.0;
const RADIUS: f32 = 8.0;

/// What is open and written here.
#[derive(Default)]
pub struct Written {
    adding: MenuState,
    /// The menu of one of them.
    menu: Option<(Cookies, MenuState)>,
    name: Option<(ProfileId, TextEdit)>,
    asked: Option<Asked>,
}

/// What the user is asked before the data of a profile goes.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Asked {
    profile: Cookies,
    /// The profile goes too.
    removes: bool,
}

/// How many computers still have to delete the data of a profile, and what follows.
pub struct Clearing {
    asked: Asked,
    left: usize,
    failed: bool,
}

pub fn row_of(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let mut rows = vec![one(app, Cookies::Usual, texts.browser_profile_usual, look, layer)];
    for it in &app.state.defaults.profiles {
        rows.push(el().key(format!("line-{}", rows.len())).w_full().h(1.0).fill(edge(look)).a11y_hidden());
        rows.push(one(app, Cookies::Named(it.id), &it.name, look, layer));
    }
    let list = col()
        .key("list")
        .w_full()
        .padding(1.0)
        .radius(RADIUS)
        .clip_rounded(RADIUS)
        .border(1.0, edge(look))
        .children(rows);
    let head = line_with(look, texts.browser_profiles, Some(texts.browser_profiles_detail), None);
    ask(app, look, layer);
    col()
        .key("profiles")
        .w_full()
        .child(head.key("head").child(add(app, look, layer)))
        .child(row().key("all").w_full().px(16.0).mt(-4.0).pb(12.0).child(list))
}

fn edge(look: &Look) -> rune::Color {
    let line = look.theme.t.border;
    line.alpha(line.a * 0.6)
}

fn add(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let full = app.state.defaults.profiles.len() >= BrowserProfile::MOST;
    let trigger = Button::new(texts.browser_profile_add)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .glyph(&icons::PLUS)
        .build(look, |_: &mut App| {});
    let blank = MenuItem::new(texts.browser_profile_blank).key("blank").aria_disabled(full);
    let menu = Menu::new("add-profile")
        .label(texts.browser_profile_add)
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .open_state(&app.browser_written.profiles.adding, |app: &mut App| {
            &mut app.browser_written.profiles.adding
        })
        .item(blank.on_select(App::add_profile));
    let menu = if full {
        menu.item(MenuItem::new(texts.browser_profile_full).key("full").aria_disabled(true))
    } else {
        menu
    };
    menu.build(&look.theme.kit, layer)
}

fn one(app: &App, profile: Cookies, name: &str, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let key = key(profile);
    let chosen = app.usual_profile() == profile;
    let named = match profile {
        Cookies::Named(id) => row().key("name").grow(1.0).max_w(NAME).child(field(app, id, name, look)),
        _ => text(name.to_owned()).key("name").font(font::UI).color(t.foreground).truncate().shrink(),
    };
    let mark = chosen.then(|| badge(look, Tone::Main, texts.browser_profile_usual, false).key("usual"));
    let written = &app.browser_written.profiles;
    let state = written.menu.as_ref().filter(|it| it.0 == profile).map(|it| it.1.clone()).unwrap_or_default();
    let options = texts.browser_profile_options.replace("{name}", name);
    let trigger = Button::sign(&icons::ELLIPSIS_VERTICAL, &options)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, |_: &mut App| {});
    let ask =
        |removes| move |app: &mut App| app.browser_written.profiles.asked = Some(Asked { profile, removes });
    // Which one is used is set for all projects.
    let sets = !chosen && app.scope().is_none();
    let menu = Menu::new(format!("{key}-menu"))
        .label(options)
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .open_state(&state, move |app: &mut App| {
            let menu = &mut app.browser_written.profiles.menu;
            if menu.as_ref().is_none_or(|it| it.0 != profile) {
                *menu = Some((profile, MenuState::default()));
            }
            &mut menu.as_mut().expect("it was just put there").1
        })
        .item(
            MenuItem::new(texts.browser_profile_use)
                .key("use")
                .aria_disabled(!sets)
                .on_select(move |app: &mut App| app.use_profile(profile)),
        )
        .item(MenuItem::new(texts.browser_profile_clear).key("clear").on_select(ask(false)));
    let menu = match profile {
        Cookies::Named(_) => menu.item(
            MenuItem::new(texts.browser_profile_remove).key("remove").danger(true).on_select(ask(true)),
        ),
        _ => menu,
    };
    row()
        .key(key)
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .child(row().key("said").grow(1.0).min_w(0.0).gap(8.0).center_y().child(named).children(mark))
        .child(menu.build(&look.theme.kit, layer))
}

fn key(profile: Cookies) -> String {
    match profile {
        Cookies::Named(id) => format!("profile-{id}"),
        _ => "profile-usual".to_owned(),
    }
}

/// The name, which is kept once the field is left.
fn field(app: &App, id: ProfileId, name: &str, look: &Look) -> El {
    let written = app.browser_written.profiles.name.as_ref().filter(|it| it.0 == id);
    let shown = written.map_or_else(|| TextEdit::new(name.to_owned()), |it| it.1.clone());
    let label = look.texts.browser_profile_rename.replace("{name}", name);
    let before = name.to_owned();
    let field = TextInput::new(&shown)
        .label(&label)
        .on_edit(move |app: &mut App| {
            let written = &mut app.browser_written.profiles.name;
            if written.as_ref().is_none_or(|it| it.0 != id) {
                *written = Some((id, TextEdit::new(before.clone())));
            }
            &mut written.as_mut().expect("it was just put there").1
        })
        .on_submit(|app: &mut App, _| app.rename_profile())
        .build(&look.theme.kit)
        .key("field")
        .w_full()
        .h(28.0)
        .fill(ground(look))
        .border(1.0, look.theme.t.input);
    row().key("held").w_full().child(field).on_focus_within_change(|app: &mut App, within, _: &mut Tx| {
        if !within {
            app.rename_profile();
        }
    })
}

fn ask(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let Some(asked) = app.browser_written.profiles.asked else { return };
    let name = app.profile_name(asked.profile, texts);
    let (title, why, act) = if asked.removes {
        (
            texts.browser_profile_remove_sure,
            texts.browser_profile_remove_why,
            texts.browser_profile_remove_act,
        )
    } else {
        (texts.browser_profile_clear_sure, texts.browser_profile_clear_why, texts.browser_profile_clear_act)
    };
    Confirm {
        key: "clear-profile",
        title: &title.replace("{name}", &name),
        why,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| app.browser_written.profiles.asked = None),
        act: Some((act, App::clear_profile)),
        harmless: false,
    }
    .show(look, layer);
}

impl App {
    /// What agents and new browsers use.
    pub fn usual_profile(&self) -> Cookies {
        self.state.defaults.usual_profile()
    }

    pub fn profile_name(&self, profile: Cookies, texts: &crucible_kit::Texts) -> String {
        match profile {
            Cookies::Usual => texts.browser_profile_usual.to_owned(),
            Cookies::Incognito => texts.browser_profile_incognito.to_owned(),
            Cookies::Named(id) => {
                let found = self.state.defaults.profiles.iter().find(|it| it.id == id);
                found.map_or(texts.browser_profile_removed, |it| &it.name).to_owned()
            }
        }
    }

    fn add_profile(&mut self) {
        let texts = self.texts(self.language.as_deref());
        let new = texts.browser_profile_new;
        self.set_defaults(|it| {
            if it.profiles.len() < BrowserProfile::MOST {
                let taken = |name: &String| {
                    name == texts.browser_profile_usual || it.profiles.iter().any(|it| it.name == *name)
                };
                let names = std::iter::once(new.to_owned()).chain((2..).map(|at| format!("{new} {at}")));
                let name = names.into_iter().find(|name| !taken(name)).unwrap_or_default();
                it.profiles.push(BrowserProfile { id: ProfileId::new(), name });
            }
        });
    }

    fn use_profile(&mut self, profile: Cookies) {
        self.set_defaults(|it| {
            it.profile = match profile {
                Cookies::Named(id) => Some(id),
                _ => None,
            };
        });
        self.browse_anew();
    }

    fn rename_profile(&mut self) {
        let Some((id, name)) = self.browser_written.profiles.name.take() else { return };
        let name: String = name.text.trim().chars().take(BrowserProfile::LONGEST).collect();
        self.set_defaults(|it| {
            if let Some(it) = it.profiles.iter_mut().find(|it| it.id == id && !name.is_empty()) {
                it.name = name;
            }
        });
    }

    /// Deletes what a profile kept on every computer that can be reached now.
    fn clear_profile(&mut self) {
        let Some(asked) = self.browser_written.profiles.asked.take() else { return };
        let others = self.others.all.iter().filter(|it| it.reach == Reach::Connected);
        let homes: Vec<_> = std::iter::once(None).chain(others.map(|it| Some(&*it.address))).collect();
        let left = homes.len();
        if let Some(link) = &self.link {
            homes.into_iter().for_each(|home| link.clear_profile(home, asked.profile));
        }
        self.browser_written.clearing.push(Clearing { asked, left, failed: false });
    }

    /// One of the computers did, or could not.
    pub fn profile_cleared(&mut self, profile: Cookies, done: bool) {
        let clearing = &mut self.browser_written.clearing;
        let Some(at) = clearing.iter().position(|it| it.asked.profile == profile) else { return };
        clearing[at].left = clearing[at].left.saturating_sub(1);
        clearing[at].failed |= !done;
        if clearing[at].left > 0 {
            return;
        }
        let Clearing { asked, failed, .. } = clearing.remove(at);
        let texts = self.texts(self.language.as_deref());
        if !failed && !asked.removes {
            self.say_done(texts.profile_cleared, &self.profile_name(profile, texts));
        }
        if failed {
            self.problem = Some(crate::reason::own(&texts.browser_profile_not_cleared));
        } else if let (true, Cookies::Named(id)) = (asked.removes, profile) {
            self.set_defaults(|it| {
                it.profiles.retain(|it| it.id != id);
                it.profile = it.profile.filter(|it| *it != id);
            });
        }
        self.browser_profile_emptied(profile, asked.removes && !failed);
    }
}
