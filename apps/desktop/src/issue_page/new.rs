//! The dialog that makes an issue.

use crucible_kit::{Button, Kind, Look, Segments, Size, well};
use crucible_proto::{ProjectId, PullFacet};
use crucible_theme::{font, icons, size};
use rune::{El, Icon, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Menu, MenuItem, TextArea, TextInput};

use crate::app::App;
use crate::desk::panel::{line, small};
use crate::desk::people::choose;
use crate::desk::{On, words};
use crate::issue_list::keeper::{Keeper, place};
use crate::issues::{Creating, TITLE};
use crate::reason;
use crate::sheet::Sheet;
use crate::views::GAP;

const BODY: &str = "issue-new-body";
/// The menus that open.
const TARGET: usize = 0;
const TEMPLATE: usize = 1;
const WIDE: f32 = 672.0;

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(new) = &app.issues.creating else { return };
    let texts = look.texts;
    let mut above = Vec::new();
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).size(Size::Sm).enabled(!new.busy);
    let create = Button::new(if new.busy { texts.issue_creating } else { texts.issue_create });
    let create = create.kind(Kind::Main).size(Size::Sm).enabled(new.ready());
    let sheet = Sheet {
        key: "issue-new",
        title: texts.issue_new,
        why: "",
        width: WIDE,
        body: Some(form(app, new, look, &mut above)),
        buttons: vec![
            cancel.build(look, App::leave_new_issue).key("cancel"),
            create.build(look, App::create_issue).key("create"),
        ],
        back: App::leave_new_issue,
    };
    sheet.fill(press, look, layer);
    layer.append(&mut above);
}

/// Sends it from everywhere in the dialog.
fn press(app: &mut App, key: &KeyEvent, _: &mut Tx) -> bool {
    let sends = words::is_send(key);
    if sends {
        app.create_issue();
    }
    sends
}

impl App {
    pub fn leave_new_issue(&mut self) {
        if !self.is_acting(On::New) {
            self.issues.creating = None;
        }
    }

    /// Who keeps the issues of a project, and what it is called there.
    fn issue_target(&self, project: ProjectId) -> (Keeper, String) {
        let keeper = self.keeper(project).unwrap_or_default();
        let source = self.issues_of(project).source;
        let home = || self.repositories.get(&project)?.as_ref()?.home.as_deref();
        let scope = source.map(|it| it.place).or_else(|| Some(place(home()?).1.to_owned()));
        let name = || self.state.projects.get(&project).map(|it| it.name.clone());
        (keeper, scope.filter(|it| !it.is_empty()).or_else(name).unwrap_or_default())
    }
}

fn form(app: &App, new: &Creating, look: &Look, layer: &mut Vec<El>) -> El {
    let t = &look.theme.t;
    let failed = new.failed.as_ref().map(|it| {
        let said = small(reason::said(it, look.texts), t.destructive).wrap().shrink();
        row().key("failed").w_full().role("alert").child(said)
    });
    let title = TextInput::new(&new.title)
        .plain()
        .label(look.texts.issue_title)
        .placeholder(look.texts.issue_title)
        .width(None)
        .on_edit(|app: &mut App| match app.issues.creating.as_mut() {
            Some(it) => &mut it.title,
            None => &mut app.issues.comment,
        })
        .on_submit(|app: &mut App, _| app.create_issue())
        .build(&look.theme.kit)
        .key(TITLE);
    col()
        .key("form")
        .w_full()
        .gap(12.0)
        .child(top(app, new, look, layer))
        .child(well(look).key("title").w_full().h(32.0).px(1.0).center_y().child(title.grow(1.0)))
        .child(description(app, new, look))
        .children(given(app, new, look, layer))
        .children(failed)
}

/// Where it goes, and what it can start from.
fn top(app: &App, new: &Creating, look: &Look, layer: &mut Vec<El>) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let (keeper, scope) = app.issue_target(new.project);
    let targets = app.issue_targets();
    let target = if targets.len() > 1 {
        let menu = &new.menus[TARGET];
        let said = texts.issue_target.replacen("{}", &format!("{} {scope}", keeper.name), 1);
        let face = Button::new(&keeper.name)
            .glyph(keeper.sign())
            .sign_size(14.0)
            .kind(Kind::Outline)
            .size(Size::Sm)
            .said(&said)
            .enabled(!new.busy)
            .on(menu.is_open())
            .face(look)
            .child(text(scope).key("scope").font(font::UI).color(muted).truncate().shrink())
            .child(icon(&icons::CHEVRON_DOWN, 12.0).color(muted).a11y_hidden());
        let menu = Menu::new("issue-target").label(texts.issue_where).trigger(face).gutter(GAP);
        let menu = menu.open_state(&new.menus[TARGET], |app: &mut App| state(app, TARGET));
        let menu = targets.into_iter().fold(menu, |menu, it| {
            let (keeper, scope) = app.issue_target(it);
            let item = MenuItem::new(format!("{} {scope}", keeper.name)).key(it.to_string());
            let item = item.lead(sign(keeper.sign(), look)).radio(it == new.project);
            menu.item(item.on_select(move |app: &mut App| app.aim_issue(it)))
        });
        menu.build(&look.theme.kit, layer)
    } else {
        row()
            .key("target")
            .min_w(0.0)
            .shrink()
            .gap(6.0)
            .center_y()
            .child(sign(keeper.sign(), look))
            .child(small(keeper.name, muted).key("name"))
            .child(small(scope, muted).key("scope").truncate().shrink())
    };
    let template = (!new.templates.is_empty()).then(|| {
        let menu = &new.menus[TEMPLATE];
        let face = Button::new(texts.issue_templates).glyph(&icons::FILE_TEXT).sign_size(14.0);
        let face = face.kind(Kind::Outline).size(Size::Sm).enabled(!new.busy).on(menu.is_open()).face(look);
        let menu = Menu::new("issue-template").label(texts.issue_templates).trigger(face).gutter(GAP);
        let menu = menu.open_state(&new.menus[TEMPLATE], |app: &mut App| state(app, TEMPLATE));
        let menu = new.templates.iter().enumerate().fold(menu, |menu, (at, it)| {
            let item = MenuItem::new(it.name.clone()).key(format!("template-{at}"));
            let item = if it.about.is_empty() { item } else { item.a11y_description(it.about.clone()) };
            menu.item(item.on_select(move |app: &mut App| app.use_template(at)))
        });
        menu.build(&look.theme.kit, layer)
    });
    row().key("top").w_full().gap(8.0).center_y().child(target).children(template)
}

fn state(app: &mut App, at: usize) -> &mut rune_kit::MenuState {
    match app.issues.creating.as_mut() {
        Some(it) => &mut it.menus[at],
        None => &mut app.issues.states,
    }
}

fn sign(glyph: &'static Icon, look: &Look) -> El {
    icon(glyph, 14.0).color(look.theme.t.muted_foreground).a11y_hidden()
}

fn description(app: &App, new: &Creating, look: &Look) -> El {
    let texts = look.texts;
    let names = [texts.markdown_write, texts.markdown_preview];
    let modes = Segments::new("issue-mode", texts.markdown_mode, &names, Some(usize::from(new.preview)))
        .build(look, |app: &mut App, at, tx: &mut Tx| {
            if let Some(new) = &mut app.issues.creating {
                new.preview = at == 1;
            }
            if at == 0 {
                tx.focus_when_shown(BODY, false);
            }
        });
    let field = if new.preview {
        let said = if new.body.text.trim().is_empty() {
            small(texts.preview_nothing, look.theme.t.muted_foreground)
        } else {
            words::body(app, On::New, "preview", &new.body.text, look)
        };
        let frame = col().key("preview").w_full().min_h(144.0).px(13.0).py(9.0).radius(size::CONTROL_RADIUS);
        frame.border(1.0, line(look)).child(said)
    } else {
        let field = TextArea::new(&new.body)
            .plain()
            .label(texts.pull_body)
            .placeholder(texts.issue_body_hint)
            .width(None)
            .auto_grow(8, 18)
            .return_inserts_newline(true)
            .on_edit(|app: &mut App| match app.issues.creating.as_mut() {
                Some(it) => &mut it.body,
                None => &mut app.issues.comment,
            })
            .on_key_preview(press)
            .build(&look.theme.kit)
            .key(BODY);
        words::frame(look, field).min_h(172.0)
    };
    col().key("description").w_full().gap(8.0).child(row().key("modes").child(modes)).child(field)
}

/// What it is labelled with and who works on it, where that can be said at once.
fn given(app: &App, new: &Creating, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    if app.issues_of(new.project).source.is_some() {
        return None;
    }
    let (t, texts) = (&look.theme.t, look.texts);
    let mut entry = |facet, glyph, said: &str, name: &'static str, none: &str, names: &[String]| {
        let (words, ink) = if names.is_empty() {
            (none.to_owned(), t.muted_foreground)
        } else {
            (names.join(", "), t.foreground)
        };
        row()
            .key(name)
            .w_full()
            .min_h(32.0)
            .py(4.0)
            .gap(8.0)
            .center_y()
            .child(small(name, t.muted_foreground).key("name").w(80.0))
            .child(small(words, ink).key("names").truncate().w(0.0).grow(1.0))
            .child(choose(app, On::New, facet, glyph, said, look, layer))
    };
    let labels = entry(
        PullFacet::Labels,
        &icons::TAG,
        texts.change_labels,
        texts.facet_labels,
        texts.facet_none,
        &new.labels,
    );
    let people = entry(
        PullFacet::Assignees,
        &icons::USER_PLUS,
        texts.change_assignees,
        texts.facet_assignees,
        texts.nobody,
        &new.assignees,
    );
    let people = people.border_sides([1.0, 0.0, 0.0, 0.0], line(look));
    Some(col().key("given").w_full().child(labels).child(people))
}
