//! When an agent asks the user for something secret. The value goes from the window into a file that only the commands
//! of the agent read: neither the conversation nor the answer of the tool ever has it.

use std::collections::BTreeMap;

use crucible_proto::{
    Answer, Command, CommandId, Failure, FailureKind, ItemKind, RequestId, RequestKind, SecretEnd,
    SecretReference, SecretWish, ThreadId, secret_ended,
};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::{Answered, CONFIRMING, Engine, Message};

const DECLINED: &str = "The user declined. Do not ask for it in the conversation or in another way: say what is \
                        blocked, and go on without it.";
const UNANSWERED: &str = "Nobody answered in 10 minutes. Do not ask in the conversation. Ask again with this tool \
                          only if it is still needed.";

impl Engine {
    /// Shows the wish of an agent and waits for what the user says. Returns what the agent is told.
    pub(super) async fn secret_tool(&self, thread: ThreadId, arguments: &Value) -> Result<String, Failure> {
        let wish = crate::own::secret_wish(arguments)?;
        let (single, label) = (wish.fields.is_empty(), wish.label.clone());
        let (answer, answered) = oneshot::channel();
        let kind = RequestKind::Secret(wish);
        let id = self.ask(|reply| Message::Confirm { thread, kind, answer, reply }).await?;
        let (how, said) = match tokio::time::timeout(CONFIRMING, answered).await {
            Ok(Ok(Answer::Saved { files })) => {
                let found = match files.get("").filter(|_| single) {
                    Some(file) => json!({ "status": "saved", "file": file }),
                    None => json!({ "status": "saved", "files": files }),
                };
                (SecretEnd::Saved, found.to_string())
            }
            Ok(Ok(_)) => (SecretEnd::Declined, json!({ "status": "declined", "note": DECLINED }).to_string()),
            Ok(Err(_)) => return Err(Failure::new(FailureKind::Conflict, "The turn has ended.")),
            Err(_) => {
                let _ = self.inbox.send(Message::Unconfirmed { thread, id }).await;
                (SecretEnd::Ended, json!({ "status": "timed_out", "note": UNANSWERED }).to_string())
            }
        };
        let kind = ItemKind::Notice { text: secret_ended(&label, how) };
        // The answer counts, also if the turn has ended meanwhile.
        let _ = self.ask(|reply| Message::Show { thread, kind, reply }).await;
        Ok(said)
    }

    /// Keeps what the user gave as an answer, and tells the agent where.
    pub async fn answer_secret(
        &self,
        thread: ThreadId,
        request: RequestId,
        values: BTreeMap<String, String>,
        from: Option<SecretReference>,
    ) -> Answered {
        let wish: SecretWish = self.ask(|reply| Message::Wished { request, reply }).await?;
        let values = match from {
            Some(from) if wish.fields.is_empty() => {
                BTreeMap::from([(String::new(), self.read_now(&from).await?)])
            }
            _ => values,
        };
        if !wish.takes(&values) {
            return Err(Failure::new(FailureKind::Invalid, "the agent asked for other values"));
        }
        let keeper = self.key_files.clone();
        let kept = tokio::task::spawn_blocking(move || keeper.keep_all(&values)).await;
        let files = kept.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))??;
        let answer = Answer::Saved { files: files.clone() };
        let said = self.run(CommandId::new(), Command::Answer { thread, request, answer }).await;
        if said.is_err() {
            // Nobody learns of them any more.
            self.key_files.remove(files.values());
        }
        said
    }
}
