//! The first start: the agents that are here, and the projects that are brought in with their conversations.

use std::path::PathBuf;
use std::sync::Arc;

use crucible_agent::Provider;
use crucible_agent::history::History;
use crucible_agent::past::{Past, Teller};
use crucible_agent::scripted::Scripted;
use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, KnownProject, ThreadState};

use super::{Window, scene, texts, with_agent};
use crate::app::App;
use crate::start::Found;

#[test]
fn the_first_start_comes_once_and_needs_no_agent() {
    let folder = tempfile::tempdir().unwrap();
    let remembering = || {
        Window::new(|app| {
            *app = scene("start-empty");
            app.remember(folder.path()).unwrap();
        })
    };
    let mut window = remembering();
    // Nothing is here, so what can be added is shown by itself, and nothing can be found.
    assert!(window.shows(texts().set_up_agent) && window.shows("Kiro"));
    assert!(!window.shows(texts().bring_projects) && window.shows(texts().need_an_agent));
    window.click("/buttons/without");
    assert!(!window.shows(texts().set_up_agent));
    window.rt.state.save();
    assert!(!remembering().shows(texts().set_up_agent), "it only comes once");
}

#[test]
fn the_registry_has_more_agents() {
    let mut window = Window::new(|app| *app = scene("start-empty"));
    assert!(window.shows(texts().more_in_registry) && !window.shows(texts().search_registry_label));
    window.rt.update(App::browse_registry);
    window.settle();
    assert!(window.shows(texts().add_provider) && window.shows(texts().search_registry_label));
    assert!(window.rt.state.agents.draft.as_ref().is_some_and(|it| it.more));
}

#[test]
fn nothing_is_read_before_the_user_asks() {
    let mut window = Window::new(|app| *app = scene("harbor-welcome"));
    assert!(window.shows(texts().find_projects) && window.shows(texts().start_now));
    // What else there is stays folded.
    assert!(!window.shows("Kiro"));
    window.click("/agents/rows/more");
    window.settle();
    assert!(window.shows("Kiro"));
    window.rt.update(|app, _| app.projects_found(Err(Failure::new(FailureKind::Internal, "no luck"))));
    window.settle();
    assert!(window.shows(texts().retry));
}

#[test]
fn what_is_suggested_can_be_changed() {
    let mut window = Window::new(|app| *app = scene("start"));
    window.settle();
    // One of the two folders of a repository was worked in often enough, and so was a repository of its own.
    let chosen =
        |count: usize| texts().chosen_of.replacen("{}", &count.to_string(), 1).replacen("{}", "5", 1);
    assert!(window.shows(&(texts().import_some_projects)(3)) && window.shows(&chosen(3)));
    window.click("/lines/others/head/tick");
    assert!(window.shows(&chosen(4)));
    window.click("/choice-head/none");
    assert!(window.shows(&chosen(0)) && window.shows(texts().start_now));
    // One click on the box brings back what was suggested.
    window.click("/choose/all");
    assert!(window.shows(&chosen(3)));
    // The other folders are only shown when somebody wants them.
    assert!(!window.shows("notizen"));
    window.click("/lines/others/head/fold");
    assert!(window.shows("notizen"));
}

#[test]
fn the_settings_lead_back_to_the_page() {
    let mut window = Window::new(|app| {
        *app = scene("harbor-welcome");
        app.start.wanted = false;
        app.show_page(crate::settings::Page::About);
    });
    assert!(!window.shows(texts().find_projects));
    window.click("/app/rows/welcome/open");
    window.settle();
    assert!(window.shows(texts().find_projects) && window.rt.state.page.is_none());
    window.click("/buttons/start");
    window.settle();
    assert!(!window.shows(texts().find_projects));
}

/// An agent whose program kept conversations in this folder.
struct Kept(PathBuf);

/// `in` and the folder first, then what the user asked after `>` and what the agent said.
struct Lines;

impl Teller for Lines {
    fn read(&mut self, line: &str, past: &mut Past) {
        let line = line.trim_end();
        match (line.strip_prefix("in "), line.strip_prefix("> ")) {
            (Some(folder), _) => past.folder = Some(folder.into()),
            (_, Some(asked)) => {
                past.title.get_or_insert_with(|| asked.to_owned());
                past.say(true, asked, 1);
            }
            _ => past.say(false, line, 2),
        }
    }
}

impl Provider for Kept {
    fn account(&self) -> crucible_proto::Account {
        crucible_proto::Account { provider: "claude".into(), ..Scripted.account() }
    }

    fn history(&self) -> Option<History> {
        Some(History {
            folders: vec![self.0.clone()],
            reader: || unreachable!("the user did not want that"),
            price: std::sync::Arc::new(|_| None),
            teller: Some(|| Box::new(Lines)),
        })
    }

    fn open(
        &self,
        spec: &crucible_agent::SessionSpec,
        events: crucible_agent::Events,
    ) -> anyhow::Result<Box<dyn crucible_agent::Session>> {
        Scripted.open(spec, events)
    }
}

#[test]
fn projects_come_with_their_conversations() {
    let dir = tempfile::tempdir().unwrap();
    let records = dir.path().join("records");
    let roots = ["a", "b", "c"].map(|it| dir.path().join(it));
    roots.iter().chain([&records]).for_each(|it| std::fs::create_dir(it).unwrap());
    let native = "0a1b2c3d-0000-4000-8000-0123456789ab";
    let said = format!("in {}\n> Fix the lamp\nIt shines.\n", roots[1].display());
    std::fs::write(records.join(format!("{native}.jsonl")), &said).unwrap();
    with_agent(Profile::new(dir.path().join("data")), Arc::new(Kept(records)), |profile| {
        let mut window = Window::linked(profile);
        window.rt.state.start.wanted = true;
        window.until(|app| !app.accounts.is_empty());
        window.settle();
        window.click("/usage-line/usage");
        window.click("/find-line/find");
        // Folders for a short time are no projects.
        window.until(|app| matches!(&app.start.found, Found::Known(known) if known.is_empty()));
        let known =
            |it: &PathBuf| KnownProject { root: it.to_string_lossy().into(), ..KnownProject::default() };
        window.rt.update(|app, _| app.projects_found(Ok(roots.iter().map(known).collect())));
        window.settle();
        window.click("/choose/all");
        window.settle();
        window.click("/head/review");
        window.settle();
        window.click("/lines/others/head/fold");
        window.settle();
        // The folder is the key of its line. Its slashes are written differently in there.
        window.click("c/check");
        window.settle();
        assert!(window.shows(&(texts().import_and_start)(2)));
        window.click("/buttons/start");
        window.until(|app| app.state.projects.len() == 2 && !app.state.threads.is_empty());
        window.until(|app| !app.start.wanted && app.start.bringing.is_none());
        window.settle();
        let app: &App = &window.rt.state;
        let project = &app.state.projects[&app.project().unwrap()];
        assert_eq!((project.name.as_str(), &app.problem), ("b", &None), "the one with threads is open");
        let [thread] = &app.state.threads.values().collect::<Vec<_>>()[..] else { panic!("one thread") };
        assert_eq!((thread.title.as_str(), thread.native.as_deref()), ("Fix the lamp", Some(native)));
        assert_eq!((thread.state, thread.project), (ThreadState::Settled, Some(project.id)));
        let id = thread.id;
        assert!(window.shows(&(texts().threads_brought)(1)));
        window.rt.update(|app, _| app.go_to(id));
        window.until(|app| app.chat.items().len() == 2);
        // What is there already does not come again.
        window.rt.update(|app, _| app.start_again_with(true));
        window.until(|app| matches!(app.start.found, Found::Known(_)));
        window.rt.update(|app, _| app.projects_found(Ok(vec![known(&roots[1])])));
        window.settle();
        window.click("/choose/all");
        window.settle();
        window.click("/buttons/start");
        window.until(|app| !app.start.again);
        assert_eq!(window.rt.state.state.threads.len(), 1);
    });
}
