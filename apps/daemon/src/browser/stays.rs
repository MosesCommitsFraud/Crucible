//! Tabs agents used. Crucible stays attached to them between two steps, so that a dialog waits for its answer, also
//! where nobody watches.

use std::collections::HashMap;
use std::sync::Arc;

use crucible_browser::Event;
use crucible_proto::{Asking, Failure};
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

use super::page::Reach;
use super::text;

/// A dialog that holds a page.
#[derive(Clone)]
pub(super) struct Dialog {
    /// Who heard of it can answer it.
    reach: Reach,
    pub text: String,
    pub what: Asking,
}

impl Dialog {
    pub async fn answer(&self, accept: bool, written: &str) -> Result<(), Failure> {
        let said = json!({ "accept": accept, "promptText": written });
        self.reach.call("Page.handleJavaScriptDialog", said).await.map(drop)
    }

    /// What an agent hears of it.
    pub fn told(&self) -> String {
        let (kind, written) = match &self.what {
            Asking::Confirm => ("confirm", ""),
            Asking::Prompt { written } => ("prompt", written.as_str()),
            Asking::Leave => ("leave this page?", ""),
            _ => ("alert", ""),
        };
        let written = if written.is_empty() { String::new() } else { format!(", filled in: \"{written}\"") };
        format!("({kind}) \"{}\"{written}", self.text)
    }
}

/// The dialogs that are open now, by tab, whoever heard of them.
#[derive(Clone, Default)]
pub(super) struct Dialogs(Arc<watch::Sender<HashMap<String, Dialog>>>);

impl Dialogs {
    pub fn of(&self, tab: &str) -> Option<Dialog> {
        self.0.borrow().get(tab).cloned()
    }

    /// Until one is open in `tab`.
    pub async fn opened(&self, tab: &str) {
        if self.0.subscribe().wait_for(|all| all.contains_key(tab)).await.is_err() {
            std::future::pending().await
        }
    }

    /// What Chromium tells about dialogs in `tab`. Says whether it was about one.
    pub fn hear(&self, tab: &str, reach: &Reach, event: &Event) -> bool {
        match event.method.as_str() {
            "Page.javascriptDialogOpening" => {
                let (text, what) = asking(&event.params);
                let dialog = Dialog { reach: reach.clone(), text, what };
                self.0.send_modify(|all| {
                    all.entry(tab.to_owned()).or_insert(dialog);
                });
            }
            "Page.javascriptDialogClosed" => self.over(tab),
            _ => return false,
        }
        true
    }

    pub fn over(&self, tab: &str) {
        self.0.send_if_modified(|all| all.remove(tab).is_some());
    }
}

/// The words of a dialog, and what it wants.
pub(super) fn asking(params: &Value) -> (String, Asking) {
    let what = match params["type"].as_str() {
        Some("confirm") => Asking::Confirm,
        Some("prompt") => Asking::Prompt { written: text(&params["defaultPrompt"]) },
        Some("beforeunload") => Asking::Leave,
        _ => Asking::Alert,
    };
    (text(&params["message"]), what)
}

/// Notes the dialogs of `tab` until it or Chromium is gone.
pub(super) async fn stay(
    tab: String,
    reach: Reach,
    dialogs: Dialogs,
    mut heard: mpsc::UnboundedReceiver<Event>,
) {
    while let Some(event) = heard.recv().await {
        dialogs.hear(&tab, &reach, &event);
    }
    dialogs.over(&tab);
}
