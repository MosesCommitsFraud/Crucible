//! Takes a project to another computer. The two do not know each other, so that everything goes through this window.

use crucible_proto::{Blob, Call, Failure, ProjectId, Reason, Reply};
use tokio::sync::{mpsc, oneshot};

use super::{News, Report, Wish};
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
    /// The other repositories of the project that are wanted there.
    pub beside: Vec<Beside>,
}

pub struct Beside {
    /// The id it has while it is cloned.
    pub clone: ProjectId,
    pub name: String,
    pub address: String,
    pub folder: String,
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

pub(super) async fn place(place: Place, from: Side, to: Side, report: Report) {
    let (project, beside) = (place.target.1, place.beside);
    let placed = put(Place { beside: Vec::new(), ..place }, from, &to).await;
    let is_there = placed.is_ok();
    report(News::Placed(project, placed));
    if !is_there {
        return;
    }
    // Each takes as long as it takes, and the user can stop each.
    let to = std::sync::Arc::new(to);
    for Beside { clone, name, address, folder } in beside {
        let (to, report) = (to.clone(), report.clone());
        tokio::spawn(async move {
            let cloned = async {
                let folder = to.whole(folder).await?;
                to.ask(Call::CloneBeside { project, clone, address, folder }).await
            };
            report(News::Beside(clone, name, cloned.await.map(|_| ())));
        });
    }
}

/// The files are read first, so that they are as they were when the user asked for it.
async fn put(place: Place, from: Side, to: &Side) -> Result<Vec<Uncopied>, Failure> {
    let Place { source: (_, source), target: (_, project), address, folder, within, files, .. } = place;
    let mut read = Vec::with_capacity(files.len());
    for path in files {
        let data = from.take(source, path.clone()).await;
        read.push((path, data));
    }
    let cloned = async {
        let folder = to.whole(folder).await?;
        to.ask(Call::CloneProject { project, address, folder, within }).await
    };
    cloned.await?;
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
    Ok(failed)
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
            beside: Vec::new(),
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
        let failed = put(wanted(&[".env", "gone", "there"]), from, &to).await.unwrap();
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

    fn with_more(place: Place) -> Place {
        let one = |name: &str| Beside {
            clone: ProjectId::new(),
            name: name.into(),
            address: format!("git@a.b:c/{name}.git"),
            folder: format!("~/code/{name}"),
        };
        Place { beside: vec![one("docs"), one("tool")], ..place }
    }

    #[tokio::test]
    async fn the_other_repositories_follow_once_the_project_is_there() {
        let (from, _) = side(source);
        let (to, heard) = side(|call| match call {
            Call::Folder { .. } => Ok(Reply::Folder(Folder { path: "/work".into(), ..Folder::default() })),
            Call::CloneBeside { folder, .. } if folder == "/work/code/tool" => Err(Reason::NoSignIn.into()),
            _ => Ok(Reply::Done),
        });
        let (report, mut news) = mpsc::unbounded_channel();
        let report: Report = Arc::new(move |it| drop(report.send(it)));
        let wanted = with_more(wanted(&[]));
        let project = wanted.target.1;
        place(wanted, from, to, report).await;
        assert!(matches!(news.recv().await.unwrap(), News::Placed(it, Ok(_)) if it == project));
        let mut said = Vec::new();
        while let Some(News::Beside(_, name, result)) = news.recv().await {
            said.push((name, result.is_ok()));
        }
        said.sort();
        assert_eq!(said, [("docs".to_owned(), true), ("tool".to_owned(), false)]);
        let heard = heard.lock().unwrap();
        let first = heard.iter().position(|it| matches!(it, Call::CloneBeside { .. })).unwrap();
        assert!(heard[..first].iter().any(|it| matches!(it, Call::CloneProject { .. })));
    }

    #[tokio::test]
    async fn without_a_copy_no_file_is_sent() {
        let (from, _) = side(source);
        let (to, heard) = side(|call| match call {
            Call::CloneProject { .. } => Err(Reason::NoSignIn.into()),
            _ => Ok(Reply::Folder(Folder { path: "/work".into(), ..Folder::default() })),
        });
        let (report, mut news) = mpsc::unbounded_channel();
        let report: Report = Arc::new(move |it| drop(report.send(it)));
        place(with_more(wanted(&[".env"])), from, to, report).await;
        let News::Placed(_, Err(why)) = news.recv().await.unwrap() else { panic!("it worked") };
        assert_eq!(why.reason, Some(Reason::NoSignIn));
        assert!(news.recv().await.is_none(), "without the project, nothing else is cloned");
        assert!(!heard.lock().unwrap().iter().any(|it| matches!(it, Call::PlaceFile { .. })));
    }
}
