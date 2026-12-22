//! What is asked about one repository of a thread, and what is done with it.

use std::sync::Arc;
use std::time::Duration;

use crucible_client::{Client, ClientError};
use crucible_proto::{Call, Failure, Outgoing, Publish, Reason, Reply, Span, ThreadId, Underway};

use super::{News, Part, Report};

/// How often a commit or a push is asked what it is at.
const WATCH: Duration = Duration::from_millis(250);

/// A repository, seen from a thread.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub thread: ThreadId,
    /// One that the project has besides its own folder. `None` for the one the thread works in.
    pub within: Option<String>,
}

impl From<ThreadId> for Spot {
    fn from(thread: ThreadId) -> Self {
        Self { thread, within: None }
    }
}

pub enum Ask {
    Changes(Span, bool, Option<String>),
    Compared(Option<String>),
    /// With its number, and whether the server is asked first.
    Outgoing(u64, bool),
    Uncommitted,
    /// Whether it is also pushed.
    Commit(Part, bool),
    Push,
    CatchUp,
    Publish(Publish),
    Pull,
    /// One of the calls that do something with a pull request.
    OnPull(Box<Call>),
}

pub struct Asker {
    pub client: Client,
    pub spot: Spot,
}

impl Asker {
    async fn call(&self, call: Call) -> Result<Reply, ClientError> {
        let call = match (&self.spot.within, call) {
            // What a thread is at is known by the thread alone.
            (None, call) | (_, call @ Call::Underway { .. }) => call,
            (Some(repository), call) => Call::Within { repository: repository.clone(), ask: Box::new(call) },
        };
        self.client.call(call).await
    }

    async fn leave(&self, call: Call) -> Result<Option<Outgoing>, Failure> {
        match self.call(call).await {
            Ok(Reply::Outgoing { outgoing }) => Ok(outgoing),
            Ok(_) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Does it, and tells what the commit or push is at while it runs.
    async fn watched(&self, call: Call, report: &Report) -> Result<Option<Outgoing>, Failure> {
        let thread = self.spot.thread;
        let watch = async {
            let mut last = Underway::default();
            // A daemon that is older does not know.
            while let Ok(Reply::Underway { underway }) = self.call(Call::Underway { thread }).await {
                let new = underway.unwrap_or_default();
                if new != last {
                    report(News::Underway(thread, new.clone()));
                    last = new;
                }
                tokio::time::sleep(WATCH).await;
            }
            std::future::pending::<()>().await
        };
        let done = tokio::select! {
            done = self.leave(call) => done,
            () = watch => unreachable!("it goes on until the other ends"),
        };
        report(News::Underway(thread, Underway::default()));
        done
    }
}

/// What the window hears about another repository says so.
fn about(within: Option<&String>, report: Report) -> Report {
    match within.cloned() {
        Some(within) => Arc::new(move |news| report(News::Within(within.clone(), Box::new(news)))),
        None => report,
    }
}

pub async fn serve(asker: Asker, ask: Ask, report: Report) {
    let report = about(asker.spot.within.as_ref(), report);
    let thread = asker.spot.thread;
    let unknown = || Err(Reason::Unknown.into());
    match ask {
        // Always answered, because the window asks again only after an answer.
        Ask::Changes(span, ignore_space, against) => {
            let call = Call::Changes { thread, span, ignore_space, against };
            report(News::Changes(
                thread,
                match asker.call(call).await {
                    Ok(Reply::Changes { changes }) => Ok(changes),
                    Ok(_) => Ok(None),
                    Err(error) => Err(error.into()),
                },
            ));
        }
        Ask::Compared(against) => report(News::Compared(
            thread,
            match asker.call(Call::Compared { thread, against }).await {
                Ok(Reply::Compared { compared }) => Ok(compared),
                Ok(_) => Ok(None),
                Err(error) => Err(error.into()),
            },
        )),
        Ask::Outgoing(asked, fetch) => {
            // The changes already say if Git does not answer.
            if let Ok(found) = asker.leave(Call::Outgoing { thread, fetch }).await {
                report(News::Outgoing(thread, asked, found));
            }
        }
        Ask::Uncommitted => report(News::Uncommitted(
            thread,
            match asker.call(Call::Uncommitted { thread }).await {
                Ok(Reply::Uncommitted { files }) => Ok(files),
                Ok(_) => unknown(),
                Err(error) => Err(error.into()),
            },
        )),
        Ask::Commit(Part { message, paths, apart }, push) => {
            let write = message.is_empty();
            // A daemon that is older only knows the whole.
            let call = if paths.is_none() && !apart {
                Call::Commit { thread, message, write }
            } else {
                Call::CommitPart { thread, message, write, paths, apart }
            };
            let mut result = asker.watched(call, &report).await;
            if push && let Ok(found) = &result {
                // It stays committed, also if the server refuses it.
                report(News::Committed(thread, found.clone()));
                result = asker.watched(Call::Push { thread }, &report).await;
            }
            report(News::Left(thread, result));
        }
        Ask::Push => {
            let result = asker.watched(Call::Push { thread }, &report).await;
            report(News::Left(thread, result));
        }
        Ask::CatchUp => report(News::CaughtUp(
            thread,
            match asker.call(Call::CatchUp { thread }).await {
                Ok(Reply::CaughtUp { taken, outgoing }) => Ok((taken, outgoing)),
                Ok(_) => Err(Reason::Unknown.into()),
                Err(error) => Err(error.into()),
            },
        )),
        Ask::Publish(publish) => report(News::Published(
            thread,
            match asker.call(Call::Publish { thread, publish }).await {
                Ok(Reply::Published { published }) => Ok(published),
                Ok(_) => Err(Reason::Unknown.into()),
                Err(error) => Err(error.into()),
            },
        )),
        Ask::Pull => {
            // Without an answer it stays as it was.
            if let Ok(Reply::Pull { pull, missing }) = asker.call(Call::Pull { thread }).await {
                report(News::Pull(thread, pull.map(|it| *it), missing));
            }
        }
        Ask::OnPull(call) => report(News::Pulled(
            thread,
            match asker.call(*call).await {
                Ok(Reply::Pull { pull, .. }) => Ok(pull.map(|it| *it)),
                Ok(_) => Err(Reason::Unknown.into()),
                Err(error) => Err(error.into()),
            },
        )),
    }
}
