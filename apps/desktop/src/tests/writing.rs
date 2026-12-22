//! What a model writes in the background, seen from the window.

use crucible_agent::question::{Answering, Purpose, Question};
use crucible_agent::{Events, Session, SessionSpec};
use serde_json::json;

use super::*;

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
        window.rt.state.toggle_review();
        window.until(|app| app.leaving.as_ref().is_some_and(|it| it.found.uncommitted));

        window.click("/commit/status/write");
        let message = window.rt.state.leaving.as_ref().unwrap().message.as_ref().unwrap();
        assert_eq!(message.text, "", "the title of the thread is no suggestion any more");
        window.click("/commit/actions/only");
        window.until(|app| {
            let leaving = app.leaving.as_ref().unwrap();
            !leaving.busy && !leaving.found.uncommitted
        });
        assert_eq!(git(folder.path(), &["log", "-1", "--format=%s"]).trim(), "Add an idea");
        assert_eq!(window.rt.state.problem, None);
    });
}
