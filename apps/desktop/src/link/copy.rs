//! Takes a project to another computer. The two do not know each other, so that everything goes through this window.

use crucible_proto::{Blob, Call, Failure, ProjectId, Reason, Reply};
use tokio::sync::{mpsc, oneshot};

use super::{News, Wish};
use crate::handing::Home;

/// What the user wants to have where.
pub struct Place {
    pub source: (Home, ProjectId),
    /// The project there gets this id.
    pub target: (Home, ProjectId),
    pub address: String,
    /// It may begin with the sign for the home folder.
    pub folder: String,
    /// The folder in the repository that is the project.
    pub within: String,
    pub files: Vec<String>,
}

/// A file that is not there now.
#[derive(Clone, Debug, PartialEq)]
pub struct Uncopied {
    pub path: String,
    pub why: Failure,
}

/// One of the two computers. It is gone once the user leaves it.
pub(super) struct Side(pub Option<mpsc::UnboundedSender<Wish>>);

impl Side {
    async fn ask(&self, call: Call) -> Result<Reply, Failure> {
        let (answer, answered) = oneshot::channel();
        let gone = || Failure::from(Reason::NoAnswer);
        let wishes = self.0.as_ref().ok_or_else(gone)?;
        wishes.send(Wish::Ask(Box::new(call), answer)).map_err(|_| gone())?;
        answered.await.map_err(|_| gone())?
    }

    async fn take(&self, project: ProjectId, path: String) -> Result<Blob, Failure> {
        match self.ask(Call::TakeFile { project, path }).await? {
            Reply::Taken { data } => Ok(data),
            _ => Err(Reason::Unknown.into()),
        }
    }

    /// Only the computer itself knows where its home folder is.
    async fn whole(&self, folder: String) -> Result<String, Failure> {
        let Some(rest) = folder.strip_prefix('~').filter(|it| it.is_empty() || it.starts_with(['/', '\\']))
        else {
            return Ok(folder);
        };
        match self.ask(Call::Folder { path: "~".into() }).await? {
            Reply::Folder(home) => Ok(joined(&home.path, rest)),
            _ => Err(Reason::Unknown.into()),
        }
    }
}

/// With the signs between the folders that the computer has.
fn joined(home: &str, rest: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    let rest = if home.contains('\\') { rest.replace('/', "\\") } else { rest.to_owned() };
    format!("{home}{rest}")
}

/// The files are read first, so that they are as they were when the user asked for it.
pub(super) async fn place(place: Place, from: Side, to: Side) -> News {
    let Place { source: (_, source), target: (_, project), address, folder, within, files } = place;
    let mut read = Vec::with_capacity(files.len());
    for path in files {
        let data = from.take(source, path.clone()).await;
        read.push((path, data));
    }
    let cloned = async {
        let folder = to.whole(folder).await?;
        to.ask(Call::CloneProject { project, address, folder, within }).await
    };
    if let Err(problem) = cloned.await {
        return News::Placed(project, Err(problem));
    }
    let mut failed = Vec::new();
    for (path, data) in read {
        let put = async {
            let data = data?;
            to.ask(Call::PlaceFile { project, path: path.clone(), data }).await
        };
        if let Err(why) = put.await {
            failed.push(Uncopied { path, why });
        }
    }
    News::Placed(project, Ok(failed))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::{Arc, Mutex};

    use crucible_proto::Folder;

    use super::*;

    type Heard = Arc<Mutex<Vec<Call>>>;

    /// A computer that says to everything what `says` says.
    fn side(says: impl Fn(&Call) -> Result<Reply, Failure> + Send + 'static) -> (Side, Heard) {
        let (wishes, mut inbox) = mpsc::unbounded_channel();
        let heard = Heard::default();
        let all = heard.clone();
        tokio::spawn(async move {
            while let Some(wish) = inbox.recv().await {
                let Wish::Ask(call, answer) = wish else { continue };
                let _ = answer.send(says(&call));
                all.lock().unwrap().push(*call);
            }
        });
        (Side(Some(wishes)), heard)
    }

    fn wanted(files: &[&str]) -> Place {
        Place {
            source: (None, ProjectId::new()),
            target: (None, ProjectId::new()),
            address: "git@a.b:c/d.git".into(),
            folder: "~/code/d".into(),
            within: String::new(),
            files: files.iter().map(|it| (*it).to_owned()).collect(),
        }
    }

    fn source(call: &Call) -> Result<Reply, Failure> {
        match call {
            Call::TakeFile { path, .. } if path == "gone" => Err(Reason::NoFile.into()),
            _ => Ok(Reply::Taken { data: Blob(vec![7]) }),
        }
    }

    #[tokio::test]
    async fn the_copy_gets_the_chosen_files_once_it_is_there() {
        let (from, _) = side(source);
        let (to, heard) = side(|call| match call {
            Call::Folder { .. } => {
                Ok(Reply::Folder(Folder { path: "C:\\Users\\ada".into(), ..Folder::default() }))
            }
            Call::PlaceFile { path, .. } if path == "there" => Err(Reason::FileExists.into()),
            _ => Ok(Reply::Done),
        });
        let news = place(wanted(&[".env", "gone", "there"]), from, to).await;
        let News::Placed(_, Ok(failed)) = news else { panic!("it did not work") };
        let failed: Vec<_> = failed.into_iter().map(|it| (it.path, it.why.reason)).collect();
        let expected = [("gone", Reason::NoFile), ("there", Reason::FileExists)];
        assert_eq!(failed, expected.map(|it| (it.0.to_owned(), Some(it.1))));
        let heard = heard.lock().unwrap();
        assert!(
            matches!(&heard[1], Call::CloneProject { folder, .. } if folder == "C:\\Users\\ada\\code\\d")
        );
        assert!(matches!(&heard[2], Call::PlaceFile { path, data, .. } if path == ".env" && data.0 == [7]));
        assert_eq!(heard.len(), 4);
    }

    #[tokio::test]
    async fn without_a_copy_no_file_is_sent() {
        let (from, _) = side(source);
        let (to, heard) = side(|call| match call {
            Call::CloneProject { .. } => Err(Reason::NoSignIn.into()),
            _ => Ok(Reply::Folder(Folder { path: "/work".into(), ..Folder::default() })),
        });
        let news = place(wanted(&[".env"]), from, to).await;
        assert!(matches!(news, News::Placed(_, Err(why)) if why.reason == Some(Reason::NoSignIn)));
        assert!(!heard.lock().unwrap().iter().any(|it| matches!(it, Call::PlaceFile { .. })));
    }
}
