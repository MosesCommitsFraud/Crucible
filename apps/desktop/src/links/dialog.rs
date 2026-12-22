//! Links a pull request to a thread by its address or its number.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::{Command, Failure, LinkKey, LinkedItem, ProjectId, ThreadId};
use crucible_theme::font;
use rune::{El, TextEdit, Tx, col, text};
use rune_kit::TextInput;

use crate::app::App;
use crate::others::Thing;
use crate::pull_list::order;
use crate::reason;
use crate::sheet::Sheet;

const FIELD: &str = "link-pull";

pub struct Linking {
    thread: ThreadId,
    written: TextEdit,
    /// Whether anything was typed, so that something can be wrong with it.
    typed: bool,
    /// The one that is looked for.
    busy: Option<LinkKey>,
    wrong: Option<(String, Failure)>,
}

/// What was typed.
enum Meant {
    Pull(ProjectId, u64),
    /// Nothing that names a pull request.
    Nothing,
    /// One of a repository that no project here has.
    Elsewhere,
}

/// `42` and `#42`.
fn number(typed: &str) -> Option<u64> {
    typed.strip_prefix('#').unwrap_or(typed).parse().ok().filter(|it| *it > 0)
}

impl App {
    pub fn ask_for_link(&mut self, tx: &mut Tx) {
        let Some(thread) = self.open else { return };
        // Which repository a project has is known only once somebody looked at it.
        let unknown = self.state.projects.keys().filter(|it| !self.repositories.contains_key(it));
        if let Some(link) = &self.link {
            unknown.for_each(|it| link.repository(*it));
        }
        let written = TextEdit::new("");
        self.links.linking = Some(Linking { thread, written, typed: false, busy: None, wrong: None });
        tx.focus_when_shown(FIELD, false);
    }

    fn meant(&self, linking: &Linking) -> Meant {
        let typed = linking.written.text.trim();
        if let Some(number) = number(typed) {
            let own = self.state.threads.get(&linking.thread).and_then(|it| it.project);
            return own.map_or(Meant::Elsewhere, |it| Meant::Pull(it, number));
        }
        if !typed.contains("://") || order::number(typed).is_none() {
            return Meant::Nothing;
        }
        let home = self.home_of(Thing::Thread(linking.thread));
        match self.pull_at(typed) {
            Some((project, number)) if self.home_of(Thing::Project(project)) == home => {
                Meant::Pull(project, number)
            }
            _ => Meant::Elsewhere,
        }
    }

    fn link_written(&mut self) {
        let Some(linking) = self.links.linking.as_ref().filter(|it| it.busy.is_none()) else { return };
        let Meant::Pull(project, number) = self.meant(linking) else {
            if let Some(it) = &mut self.links.linking {
                it.typed = true;
            }
            return;
        };
        let (thread, key) = (linking.thread, LinkKey { project, issue: false, number });
        if self.known_pull(project, number).is_some() {
            self.link_thread(thread, key);
            self.links.linking = None;
        } else if let (Some(link), Some(it)) = (&self.link, &mut self.links.linking) {
            link.pull_detail(project, number);
            (it.busy, it.wrong) = (Some(key), None);
        }
    }

    /// Whether there is one with that number.
    pub fn linking_known(&mut self, key: LinkKey, found: Result<LinkedItem, &Failure>) {
        let Some(linking) = self.links.linking.as_mut().filter(|it| it.busy == Some(key)) else { return };
        match found {
            Ok(item) => {
                let (thread, project) = (linking.thread, key.project);
                self.links.linking = None;
                self.run(Command::Link { thread, project, item });
            }
            Err(failure) => {
                let written = linking.written.text.clone();
                (linking.busy, linking.wrong) = (None, Some((written, failure.clone())));
            }
        }
    }
}

/// Where a project comes from, such as `github.com/owner/name`.
fn repository(app: &App, project: ProjectId) -> Option<String> {
    app.repositories.get(&project)?.as_ref()?.home.clone()
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(linking) = &app.links.linking else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let meant = app.meant(linking);
    let input = TextInput::new(&linking.written)
        .label(texts.link_pull)
        .placeholder(texts.link_pull_hint)
        .disabled(linking.busy.is_some())
        .on_edit(|app: &mut App| match &mut app.links.linking {
            Some(it) => {
                it.typed = true;
                &mut it.written
            }
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _: &mut Tx| app.link_written());
    let input = input.build(&look.theme.kit).key(FIELD).w_full().h(32.0).fill(ground(look));
    let found = match meant {
        Meant::Pull(project, number) => repository(app, project).map(|it| format!("{it} #{number}")),
        _ => None,
    };
    let found = found.map(|it| text(it).key("found").font(font::SMALL).color(t.muted_foreground).truncate());
    let empty = linking.written.text.trim().is_empty();
    let wrong = match (&linking.wrong, &meant) {
        // Once something else is written, it is no longer about that.
        (Some((of, failure)), _) if *of == linking.written.text => Some(reason::said(failure, texts)),
        _ if !linking.typed => None,
        _ if empty => Some(texts.link_pull_first.to_owned()),
        (_, Meant::Nothing) => Some(texts.link_pull_form.to_owned()),
        (_, Meant::Elsewhere) => Some(texts.link_pull_elsewhere.to_owned()),
        (_, Meant::Pull(..)) => None,
    };
    let wrong = wrong.map(|it| {
        text(it).key("wrong").font(font::SMALL).color(t.destructive_foreground).wrap().role("alert")
    });
    let body = col().w_full().gap(8.0).child(input.border(1.0, t.input)).children(found).children(wrong);
    let back = |app: &mut App| app.links.linking = None;
    let busy = linking.busy.is_some();
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).size(Size::Sm).build(look, back);
    let act = Button::new(if busy { texts.linking } else { texts.link_it }).kind(Kind::Main).size(Size::Sm);
    let ready = !busy && matches!(meant, Meant::Pull(..));
    let act = act.enabled(ready).build(look, App::link_written);
    Sheet {
        key: "link-pull-request",
        title: texts.link_pull,
        why: texts.link_pull_why,
        width: 576.0,
        body: Some(body),
        buttons: vec![cancel.key("cancel"), act.key("act")],
        back,
    }
    .bare(look, layer);
}

#[cfg(any(debug_assertions, test))]
impl App {
    /// The dialog with an address in it, for a picture.
    pub fn demo_linking(&mut self, typed: &str) {
        let Some(thread) = self.open else { return };
        let written = TextEdit::new(typed);
        self.links.linking = Some(Linking { thread, written, typed: true, busy: None, wrong: None });
    }
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn a_number_may_have_its_sign() {
        assert_eq!((number("42"), number("#42")), (Some(42), Some(42)));
        assert_eq!((number("0"), number("##4"), number("4a"), number("")), (None, None, None, None));
    }
}
