//! The form a project wants the description of a pull request to have.

use std::path::Path;

use anyhow::Result;

use crate::{done, file_at, run};

/// Where the servers look for it, in the order that counts.
const PLACES: [&str; 7] = [".github/", ".forgejo/", ".gitea/", ".azuredevops/", ".vsts/", "", "docs/"];
const NAME: &str = "pull_request_template";
/// GitLab has a folder of them and takes this one by itself.
const GITLAB: &str = ".gitlab/merge_request_templates/";
/// The longest one that is read, in bytes.
const LONGEST: usize = 8_000;

struct Entry {
    path: String,
    folder: bool,
}

/// The template that `commit` has, if it has exactly one that counts without anybody choosing.
pub async fn pull_template(folder: &Path, commit: &str) -> Result<Option<String>> {
    let named: Vec<&str> = PLACES.into_iter().filter(|it| !it.is_empty()).chain([GITLAB]).collect();
    let mut entries = list(folder, commit, &[]).await?;
    entries.extend(list(folder, commit, &named).await?);
    let within = |it: &Entry, place: &str| {
        let name = it.path.strip_prefix(place)?;
        (!name.contains('/')).then(|| name.to_lowercase())
    };
    for place in PLACES {
        for end in [".md", ".txt"] {
            let wanted = format!("{NAME}{end}");
            let files = entries.iter().filter(|it| !it.folder && within(it, place) == Some(wanted.clone()));
            for file in files {
                if let Some(found) = read(folder, commit, &file.path).await? {
                    return Ok(Some(found));
                }
            }
        }
    }
    let default = entries.iter().find(|it| within(it, GITLAB).as_deref() == Some("default.md"));
    if let Some(file) = default.filter(|it| !it.folder) {
        return read(folder, commit, &file.path).await;
    }
    for place in PLACES {
        let Some(several) = entries.iter().find(|it| it.folder && within(it, place).as_deref() == Some(NAME))
        else {
            continue;
        };
        let inside = list(folder, commit, &[&format!("{}/", several.path)]).await?;
        let form = |it: &&Entry| {
            let name = it.path.to_lowercase();
            !it.folder && (name.ends_with(".md") || name.ends_with(".txt"))
        };
        let forms: Vec<&Entry> = inside.iter().filter(form).collect();
        return match forms[..] {
            [only] => read(folder, commit, &only.path).await,
            _ => Ok(None),
        };
    }
    Ok(None)
}

/// What is right at the top, or in these folders. Links are left out.
async fn list(folder: &Path, commit: &str, places: &[&str]) -> Result<Vec<Entry>> {
    let arguments = ["ls-tree", "-z", "--full-tree", commit, "--"].into_iter().chain(places.iter().copied());
    let listed = run(folder, arguments).await?;
    let names = String::from_utf8_lossy(&listed.stdout).into_owned();
    done(listed)?;
    let entry = |it: &str| {
        let (kind, path) = it.split_once('\t')?;
        let folder = kind.starts_with("040000 ");
        (folder || kind.starts_with("100")).then(|| Entry { path: path.to_owned(), folder })
    };
    Ok(names.split('\0').filter_map(entry).collect())
}

async fn read(folder: &Path, commit: &str, path: &str) -> Result<Option<String>> {
    let Some(bytes) = file_at(folder, commit, path).await? else { return Ok(None) };
    let cut = bytes.len() > LONGEST;
    let words = String::from_utf8_lossy(&bytes[..bytes.len().min(LONGEST)]).trim().to_owned();
    let words = if cut { format!("{words}\n\n[truncated]") } else { words };
    Ok((!words.is_empty()).then_some(words))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{repository_in, say};

    async fn with(files: &[(&str, &str)]) -> Option<String> {
        let dir = tempfile::tempdir().unwrap();
        repository_in(dir.path()).await;
        for (name, content) in files {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        say(dir.path(), &["add", "."]).await;
        say(dir.path(), &["commit", "--quiet", "--allow-empty", "--message", "forms"]).await;
        pull_template(dir.path(), "HEAD").await.unwrap()
    }

    #[tokio::test]
    async fn the_form_is_found_where_the_servers_look() {
        assert_eq!(with(&[("README.md", "x")]).await, None);
        let (root, github) =
            (("Pull_Request_Template.md", "root"), (".github/PULL_REQUEST_TEMPLATE.md", " hub\n"));
        assert_eq!(with(&[root]).await.as_deref(), Some("root"));
        assert_eq!(with(&[root, github]).await.as_deref(), Some("hub"));
        assert_eq!(with(&[root, (".github/pull_request_template.md", " ")]).await.as_deref(), Some("root"));
        let lab = (".gitlab/merge_request_templates/Default.md", "lab");
        assert_eq!(
            with(&[lab, (".gitlab/merge_request_templates/Other.md", "no")]).await.as_deref(),
            Some("lab")
        );
        let long = with(&[("docs/pull_request_template.txt", &"a".repeat(9000))]).await.unwrap();
        assert!(long.ends_with("a\n\n[truncated]") && long.len() < 8100);
    }

    #[tokio::test]
    async fn of_several_forms_nobody_chose_none_counts() {
        let one = (".github/PULL_REQUEST_TEMPLATE/one.md", "one");
        assert_eq!(with(&[one]).await.as_deref(), Some("one"));
        assert_eq!(with(&[one, (".github/PULL_REQUEST_TEMPLATE/two.md", "two")]).await, None);
    }
}
