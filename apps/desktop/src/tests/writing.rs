//! What a model writes in the background, seen from the window.

use crucible_agent::question::{Answering, Purpose, Question};
use crucible_agent::{Events, Session, SessionSpec};
use crucible_proto::{Chosen, Naming, Style, Writing};
use serde_json::json;

use super::*;
use crate::picker::{Wish, picked};
use crate::settings::Page;
use crate::writing::Say;

/// The scripted agent with a cheap model that can write.
struct Author;

impl Provider for Author {
    fn account(&self) -> Account {
        let mut account = Scripted.account();
        account.capabilities.writes = true;
        account.models = vec![crucible_proto::Model::new("mini", "Mini")];
        account
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> anyhow::Result<Box<dyn Session>> {
        Scripted.open(spec, events)
    }

    fn question(&self, question: Question) -> Option<Answering> {
        let answer = match question.purpose {
            Purpose::Title => json!({ "title": "Keep an Idea" }),
            Purpose::Commit => json!({ "subject": "Add an idea", "body": "" }),
            _ => return None,
        };
        Some(Box::pin(async move { Ok(answer) }))
    }
}

#[test]
fn an_empty_message_is_written_for_the_user() {
    let dir = tempfile::tempdir().unwrap();
    with_agent(Profile::new(dir.path().join("data")), Arc::new(Author), |profile| {
        let folder = tempfile::tempdir().unwrap();
        git(folder.path(), &["init", "--quiet", "--initial-branch", "main"]);
        for (key, value) in
            [("user.name", "Test"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false")]
        {
            git(folder.path(), &["config", key, value]);
        }
        git(folder.path(), &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        let mut window = Window::in_project(profile, folder.path());
        window.until(|app| app.writing.as_ref().is_some_and(|it| it.forge_writer.is_some()));
        window.send("say done");
        window.until(|app| app.thread().is_some_and(|it| it.title == "Keep an Idea") && !app.chat.working());
        std::fs::write(folder.path().join("idea"), "one\n").unwrap();
        window.rt.state.toggle_tab(Tab::Changes);
        window.until(|app| app.leaving.as_ref().is_some_and(|it| it.found.uncommitted));

        window.rt.update(App::start_commit);
        window.settle();
        window.click("/buttons/act");
        window.until(|app| {
            let leaving = app.leaving.as_ref().unwrap();
            !leaving.busy() && !leaving.found.uncommitted
        });
        assert_eq!(git(folder.path(), &["log", "-1", "--format=%s"]).trim(), "Add an idea");
        assert_eq!(window.rt.state.problem, None);
    });
}

/// One of the settings pages, with everything about short texts open.
fn page(name: &'static str) -> Window {
    let mut window = Window::sized((1280.0, 3000.0), |app| *app = scene(name));
    window.settle();
    window
}

fn chosen(window: &Window) -> &Writing {
    &window.rt.state.writing.as_ref().unwrap().writing
}

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

/// Writes into a field and goes somewhere else.
fn say(window: &mut Window, say: Say, words: &str) {
    window.rt.update(|app, _| {
        *app.said.edit(say) = TextEdit::new(words);
        app.keep_said(say);
    });
    window.settle();
}

#[test]
fn the_model_for_short_texts_is_one_that_can_write() {
    let mut window = page("harbor-writing");
    window.rt.update(|app, _| {
        app.accounts.iter_mut().filter(|it| it.id == "claude").for_each(|it| it.capabilities.writes = false);
    });
    let now = |window: &Window| {
        let (account, model) = picked(&window.rt.state, Wish::Writer).unwrap();
        (account.id.clone(), model.id.clone())
    };
    assert_eq!(now(&window), ("codex".into(), "gpt-6-luna".into()), "what the daemon takes by itself");
    assert_eq!(chosen(&window).writer, None);
    window.click("/writer-model-field");
    window.settle();
    assert!(!there(&window, "/place-claude"), "it cannot write");
    window.press(Key::Up);
    window.press(Key::Enter);
    window.settle();
    let writer = chosen(&window).writer.clone().expect("the user chose one");
    assert_eq!(now(&window), (writer.account, writer.model.clone()));
    assert_ne!(writer.model, "gpt-6-luna");
    window.click("/writer-model/about/named/signs/reset");
    window.settle();
    assert_eq!(chosen(&window).writer, None);
}

#[test]
fn commits_can_have_a_model_and_words_of_their_own() {
    let mut window = page("harbor-commits");
    assert!(!there(&window, "/style/say"));
    window.rt.update(|app, _| app.set_writing(|it| it.style = Style::Own));
    window.settle();
    assert!(there(&window, "/style/say"));
    say(&mut window, Say::Style, "  Short. ");
    assert_eq!(chosen(&window).style_words, "Short.");
    window.rt.update(|app, _| app.choose_default(Wish::ForgeWriter, app.writer(Wish::Writer).cloned()));
    window.settle();
    assert_eq!(chosen(&window).forge_writer.as_ref().unwrap().model, "gpt-6-luna");
    assert_eq!(chosen(&window).writer, None);
}

#[test]
fn a_branch_is_named_as_the_user_wants_it() {
    let mut window = page("harbor-branches");
    assert_eq!(window.rt.state.said.get(Say::Prefix).text, "crucible");
    say(&mut window, Say::Prefix, "");
    assert_eq!(chosen(&window).prefix, "");
    window.click("/prefix/about/named/signs/reset");
    window.settle();
    assert_eq!(chosen(&window).prefix, "crucible");
    window.rt.update(|app, _| app.set_writing(|it| it.naming = Naming::Own));
    window.settle();
    assert!(there(&window, "/naming-words/say") && !there(&window, "/rows/prefix"));
}

#[test]
fn a_project_names_its_branches_as_it_says() {
    let mut window = page("harbor-branches");
    let mut ids = window.rt.state.state.projects.keys().copied();
    let (one, other) = (ids.next().unwrap(), ids.next().unwrap());
    let show = |window: &mut Window, project| {
        window.rt.update(|app, _| app.show_scope(project));
        window.settle();
    };
    show(&mut window, Some(one));
    assert_eq!(window.rt.state.said.get(Say::Prefix).text, "crucible");
    say(&mut window, Say::Prefix, "team");
    let prefix = |window: &Window, id| chosen(window).of(Some(id)).prefix;
    assert_eq!((prefix(&window, one), prefix(&window, other)), ("team".into(), "crucible".into()));
    // What is still being written stays with the project it is for.
    window.rt.update(|app, _| {
        let written = app.said.edit(Say::Prefix);
        *written = TextEdit::new("mine");
        written.focused = true;
    });
    show(&mut window, Some(other));
    assert_eq!((prefix(&window, one), prefix(&window, other)), ("mine".into(), "crucible".into()));
    assert_eq!(window.rt.state.said.get(Say::Prefix).text, "crucible");
    show(&mut window, Some(one));
    window.click("/prefix/about/named/signs/reset");
    window.settle();
    assert!(chosen(&window).projects.is_empty());
}

#[test]
fn a_daemon_that_does_not_write_has_nothing_to_set() {
    let mut window = page("harbor-writing");
    window.rt.update(|app, _| app.writing = None);
    window.settle();
    assert!(!there(&window, "/writer-model") && !there(&window, "/title-words"));
    assert!(there(&window, "/more/pace"));
    for (page, group) in [(Page::SourceControl, "/commits"), (Page::Storage, "/branches")] {
        window.rt.update(|app, _| app.show_page(page));
        window.settle();
        assert!(!there(&window, group));
    }
}

#[test]
fn a_project_writes_with_its_own_model_and_words() {
    let mut window = page("harbor-writing");
    let mut ids = window.rt.state.state.projects.keys().copied();
    let (one, other) = (ids.next().unwrap(), ids.next().unwrap());
    let show = |window: &mut Window, page, project| {
        window.rt.update(|app, _| {
            app.show_page(page);
            app.show_scope(project);
        });
        window.settle();
    };
    show(&mut window, Page::Threads, Some(one));
    say(&mut window, Say::Titles, "In French");
    let model =
        |app: &App, name: &str| Chosen { model: name.into(), ..app.writer(Wish::Writer).unwrap().clone() };
    window.rt.update(|app, _| app.choose_default(Wish::Writer, Some(model(app, "own"))));
    show(&mut window, Page::SourceControl, Some(one));
    window.rt.update(|app, _| app.change_own_writing(|it| it.style = Some(Style::Own)));
    window.settle();
    assert!(there(&window, "/style/say") && there(&window, "/guides/fixed"));
    say(&mut window, Say::Style, "Rhyme");
    let of = |window: &Window, id| chosen(window).of(Some(id));
    let here = of(&window, one);
    assert_eq!((&here.titles[..], here.style, &here.style_words[..]), ("In French", Style::Own, "Rhyme"));
    assert_eq!(here.writer.unwrap().model, "own");
    assert_eq!(window.rt.state.writer(Wish::ForgeWriter).unwrap().model, "own");
    assert_eq!(Writing { projects: Default::default(), ..of(&window, other) }, Writing::default());

    // One of its own for all is not that of the project if it says so.
    show(&mut window, Page::SourceControl, None);
    window.rt.update(|app, _| app.choose_default(Wish::ForgeWriter, Some(model(app, "large"))));
    show(&mut window, Page::SourceControl, Some(one));
    assert_eq!(window.rt.state.writer(Wish::ForgeWriter).unwrap().model, "large");
    window.rt.update(|app, _| app.choose_default(Wish::ForgeWriter, None));
    window.settle();
    assert_eq!(window.rt.state.writer(Wish::ForgeWriter).unwrap().model, "own");
    window.rt.update(|app, _| app.unchoose_writer(Wish::ForgeWriter));
    assert_eq!(window.rt.state.default_model(Wish::ForgeWriter).unwrap().model, "large");
    show(&mut window, Page::Threads, Some(one));
    window.click("/writer-model/about/named/signs/reset");
    window.settle();
    window.click("/title-words/line/about/named/signs/reset");
    window.settle();
    let here = of(&window, one);
    assert_eq!((here.writer, &here.titles[..]), (None, ""));
}

#[test]
fn a_thread_gets_a_new_title_from_its_menu() {
    let dir = tempfile::tempdir().unwrap();
    with_agent(Profile::new(dir.path().join("data")), Arc::new(Author), |profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.until(|app| app.writer(Wish::Writer).is_some());
        window.send("say done");
        window.until(|app| app.thread().is_some_and(|it| it.title == "Keep an Idea") && !app.chat.working());
        let id = window.rt.state.open.unwrap();
        window.rt.update(|app, _| app.run(Command::Rename { thread: id, title: "Mine".into() }));
        window.until(|app| app.state.threads[&id].title == "Mine");
        window.rt.update(|app, _| app.list.menu = Some((id, rune::PointerPress { x: 60.0, y: 200.0 })));
        window.settle();
        window.click("/retitle");
        window.until(|app| app.state.threads[&id].title == "Keep an Idea" && app.retitling.is_empty());
        // Or from that of all that are marked.
        window.rt.update(|app, _| app.new_thread(app.project()));
        window.settle();
        window.send("say done");
        window.until(|app| app.open.is_some_and(|it| it != id) && !app.chat.working());
        let other = window.rt.state.open.unwrap();
        window.until(|app| app.state.threads.get(&other).is_some_and(|it| it.title == "Keep an Idea"));
        for thread in [id, other] {
            window.rt.update(|app, _| app.run(Command::Rename { thread, title: "Mine".into() }));
        }
        window.until(|app| app.state.threads.values().all(|it| it.title == "Mine"));
        window.settle();
        for thread in [id, other] {
            window.click_holding(&format!("/{thread}"), Mods::CMD);
        }
        window.rt.update(|app, _| app.list.menu = Some((id, rune::PointerPress { x: 60.0, y: 200.0 })));
        window.settle();
        assert!(window.shows(&format!("{} (2)", texts().new_titles)));
        window.click("/retitle");
        window.until(|app| app.state.threads.values().all(|it| it.title == "Keep an Idea"));
        window.until(|app| app.retitling.is_empty());
        assert_eq!(window.rt.state.problem, None);
    });
}
