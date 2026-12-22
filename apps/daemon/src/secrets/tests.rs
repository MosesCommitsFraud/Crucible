#![allow(clippy::unwrap_used)]

use std::path::Path;

use super::*;

/// Stands in for the program: `key` is `s3cret`, `other` is `two`, everything else is locked. Notes how it is called.
pub fn stand_in(folder: &Path) -> (Secrets, Arc<Mutex<Vec<String>>>) {
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let notes = asked.clone();
    let run = move |arguments: Vec<String>| -> Said {
        locked(&notes).push(format!("{} {}", arguments[0], arguments[1]));
        let answer = if arguments[0] == "inject" {
            let mut text = std::fs::read_to_string(&arguments[3]).unwrap();
            for (path, secret) in [("op://a/b/key", "s3cret"), ("op://a/b/other", "two")] {
                text = text.replace(&format!("{{{{ {path} }}}}"), secret);
            }
            (!text.contains("{{"), format!("{text}\r\n"))
        } else {
            match arguments[3].as_str() {
                "op://a/b/key" => (true, "s3cret".to_owned()),
                "op://a/b/other" => (true, "two".to_owned()),
                _ => (false, String::new()),
            }
        };
        Box::pin(async move { Some(answer) })
    };
    let secrets = Secrets::with(folder.join(FILE), Box::new(run));
    let store = SecretStore { name: "Work".into(), account: "acme".into(), ..SecretStore::default() };
    secrets.change(SecretStoreChange::Keep(store)).unwrap();
    (secrets, asked)
}

pub fn at(path: &str) -> SecretReference {
    SecretReference { store: "work".into(), path: format!("op://a/b/{path}") }
}

#[tokio::test]
async fn secrets_are_read_together_and_only_once() {
    let folder = tempfile::tempdir().unwrap();
    let (secrets, asked) = stand_in(folder.path());
    assert_eq!(secrets.known(&at("key")), Known::Unread);
    secrets.read(&[at("other"), at("key"), at("key")]).await;
    assert_eq!(secrets.known(&at("key")), Known::Is("s3cret".into()));
    assert_eq!(secrets.known(&at("other")), Known::Is("two".into()));
    secrets.read(&[at("key")]).await;
    assert_eq!(*locked(&asked), ["inject --account=acme"]);
    // Nothing is left of the list it was given, and the file has no secret in it.
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
    assert!(!std::fs::read_to_string(folder.path().join(FILE)).unwrap().contains("s3cret"));
}

#[tokio::test]
async fn one_that_is_locked_does_not_take_the_others_with_it() {
    let folder = tempfile::tempdir().unwrap();
    let (secrets, asked) = stand_in(folder.path());
    secrets.read(&[at("key"), at("locked")]).await;
    assert_eq!(secrets.known(&at("key")), Known::Is("s3cret".into()));
    assert_eq!(secrets.known(&at("locked")), Known::Refused);
    let refused = secrets.get(&at("locked")).await.unwrap_err();
    assert!(refused.reason == Some(Reason::NoSecret) && refused.message.contains("from Work"));
    assert_eq!(locked(&asked).len(), 3, "the refusal is remembered");
    // Only the user asks again.
    assert!(secrets.check(&at("locked")).await.is_err());
    assert_eq!(secrets.check(&at("key")).await.unwrap(), "s3cret");
    assert_eq!(locked(&asked).len(), 5);
}

#[tokio::test]
async fn another_account_is_asked_anew_and_one_that_is_gone_not_at_all() {
    let folder = tempfile::tempdir().unwrap();
    let (secrets, asked) = stand_in(folder.path());
    let keep = |id: &str, name: &str, account: &str| {
        let store = SecretStore { id: id.into(), name: name.into(), account: account.into() };
        secrets.change(SecretStoreChange::Keep(store))
    };
    assert!(keep("", "Work", "other").is_err(), "the name is taken");
    assert!(keep("", "Home", "--help").is_err());
    secrets.read(&[at("key")]).await;
    keep("work", "Office", "other").unwrap();
    assert_eq!((secrets.known(&at("key")), secrets.called("work")), (Known::Unread, "Office".into()));
    secrets.read(&[at("key")]).await;
    assert_eq!(*locked(&asked), ["read --account=acme", "read --account=other"]);
    secrets.change(SecretStoreChange::Remove("work".into())).unwrap();
    assert_eq!(secrets.known(&at("key")), Known::Refused);
    let strange = SecretReference { path: "op://{{x}}/b/key".into(), ..at("key") };
    assert_eq!(secrets.known(&strange), Known::Refused);
}
