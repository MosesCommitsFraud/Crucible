//! What a page waits for: its own dialogs, a login, or files.

use std::path::PathBuf;

use crucible_browser::Event;
use crucible_proto::{Asking, BrowserAnswer, BrowserAsk, Failure, GivenFile};
use serde_json::{Value, json};

use super::page::Reach;
use super::stays::{Dialogs, asking};
use super::{failed, text};

/// What Chromium wants to hear the answer to.
enum Waits {
    Dialog,
    /// The request that needs the login.
    Login(String),
    /// The field that takes the files.
    Files(Value),
}

/// The newest question is shown first: the others only go on after it.
pub(super) struct Asks {
    tab: String,
    reach: Reach,
    dialogs: Dialogs,
    open: Vec<(BrowserAsk, Waits)>,
    last: u64,
    /// Where files go that come from another computer.
    given: PathBuf,
    /// Somebody can answer.
    answers: bool,
}

impl Asks {
    pub fn new((tab, reach): (String, Reach), given: PathBuf, answers: bool, dialogs: Dialogs) -> Self {
        Self { tab, reach, dialogs, open: Vec::new(), last: 0, given, answers }
    }

    pub async fn begin(&mut self) -> Result<(), Failure> {
        if self.answers {
            // Only what is a page of its own asks for a login that a person can give.
            let pages = json!([{ "urlPattern": "*", "resourceType": "Document" }]);
            self.reach.call("Fetch.enable", json!({ "handleAuthRequests": true, "patterns": pages })).await?;
            self.reach.call("Page.setInterceptFileChooserDialog", json!({ "enabled": true })).await?;
            // One that opened while nobody watched is not told again.
            if let Some(dialog) = self.dialogs.of(&self.tab) {
                self.ask(dialog.text, dialog.what, Waits::Dialog);
            }
        }
        Ok(())
    }

    pub fn now(&self) -> Option<BrowserAsk> {
        self.open.last().map(|it| it.0.clone())
    }

    /// Whether the page stands still until it is answered.
    pub fn stands(&self) -> bool {
        self.open.iter().any(|it| matches!(it.1, Waits::Dialog))
    }

    fn ask(&mut self, text: String, what: Asking, waits: Waits) {
        self.last += 1;
        self.open.push((BrowserAsk { id: self.last, text, what }, waits));
    }

    /// Says whether something else is asked now.
    pub async fn hear(&mut self, event: &Event) -> bool {
        let params = &event.params;
        match event.method.as_str() {
            "Page.javascriptDialogOpening" if !self.answers => {
                let no = json!({ "accept": false });
                let _ = self.reach.call("Page.handleJavaScriptDialog", no).await;
                return false;
            }
            "Page.javascriptDialogOpening" => {
                self.dialogs.hear(&self.tab, &self.reach, event);
                let (text, what) = asking(params);
                self.ask(text, what, Waits::Dialog);
            }
            "Page.javascriptDialogClosed" => {
                self.dialogs.over(&self.tab);
                let before = self.open.len();
                self.open.retain(|it| !matches!(it.1, Waits::Dialog));
                return self.open.len() != before;
            }
            "Fetch.requestPaused" => {
                let on = json!({ "requestId": params["requestId"] });
                let _ = self.reach.call("Fetch.continueRequest", on).await;
                return false;
            }
            "Fetch.authRequired" => {
                let by = &params["authChallenge"];
                let what = Asking::Login { proxy: by["source"] == "Proxy", realm: text(&by["realm"]) };
                self.ask(text(&by["origin"]), what, Waits::Login(text(&params["requestId"])));
            }
            "Page.fileChooserOpened" => {
                let field = params["backendNodeId"].clone();
                let accept = self.accepted(&field).await.unwrap_or_default();
                let many = params["mode"] == "selectMultiple";
                self.open.retain(|it| !matches!(it.1, Waits::Files(_)));
                self.ask(String::new(), Asking::Files { many, accept }, Waits::Files(field));
            }
            _ => return false,
        }
        true
    }

    /// Which files the field takes.
    async fn accepted(&self, field: &Value) -> Option<String> {
        let found = self.reach.soon("DOM.resolveNode", json!({ "backendNodeId": field })).await?;
        let asked = json!({
            "objectId": found["object"]["objectId"],
            "functionDeclaration": "function () { return this.accept ?? '' }",
            "returnByValue": true,
        });
        Some(text(&self.reach.soon("Runtime.callFunctionOn", asked).await?["result"]["value"]))
    }

    /// Says whether something else is asked now.
    pub async fn answer(&mut self, answer: BrowserAnswer) -> bool {
        let Some(at) = self.open.iter().position(|it| it.0.id == answer.id) else { return false };
        let (_, waits) = self.open.remove(at);
        if let Err(failure) = self.pass(waits, answer).await {
            log::debug!("the page did not take the answer: {}", failure.message);
        }
        true
    }

    async fn pass(&self, waits: Waits, answer: BrowserAnswer) -> Result<(), Failure> {
        match waits {
            Waits::Dialog => {
                // Whoever heard of it first has to answer.
                if let Some(dialog) = self.dialogs.of(&self.tab) {
                    dialog.answer(answer.accept, &answer.text).await?;
                    self.dialogs.over(&self.tab);
                }
            }
            Waits::Login(request) => {
                let response = if answer.accept {
                    json!({ "response": "ProvideCredentials", "username": answer.text, "password": answer.password })
                } else {
                    json!({ "response": "CancelAuth" })
                };
                let login = json!({ "requestId": request, "authChallengeResponse": response });
                self.reach.call("Fetch.continueWithAuth", login).await?;
            }
            Waits::Files(field) => {
                let files = answer.files.into_iter().map(|it| self.placed(it));
                let files = files.collect::<std::io::Result<Vec<_>>>().map_err(failed)?;
                if answer.accept && !files.is_empty() {
                    let given = json!({ "files": files, "backendNodeId": field });
                    self.reach.call("DOM.setFileInputFiles", given).await?;
                }
            }
        }
        Ok(())
    }

    /// Where Chromium finds the file on this computer.
    fn placed(&self, file: GivenFile) -> std::io::Result<String> {
        let (name, data) = match file {
            GivenFile::Here { path } => return Ok(path),
            GivenFile::Sent { name, data } => (name, data.0),
        };
        // Its name counts, but not as a way to somewhere else.
        let name =
            name.rsplit(['/', '\\']).next().filter(|it| !matches!(*it, "" | "." | "..")).unwrap_or("file");
        let folder = self.given.join(crucible_proto::ItemId::new().to_string());
        std::fs::create_dir_all(&folder)?;
        let path = folder.join(name);
        std::fs::write(&path, data)?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// The page is left: what it asked for is over. Says whether something was.
    pub async fn left(&mut self) -> bool {
        let (over, open) =
            std::mem::take(&mut self.open).into_iter().partition(|it| !matches!(it.1, Waits::Dialog));
        self.open = open;
        self.refuse(over).await
    }

    /// Nobody answers any more. Says whether something was asked.
    pub async fn end(&mut self) -> bool {
        let open = std::mem::take(&mut self.open);
        self.refuse(open).await
    }

    async fn refuse(&self, asks: Vec<(BrowserAsk, Waits)>) -> bool {
        let any = !asks.is_empty();
        for (_, waits) in asks {
            let _ = self.pass(waits, BrowserAnswer::default()).await;
        }
        any
    }
}
