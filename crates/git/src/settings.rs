//! What Git has written down about its servers and branches. Read at once, since every single question takes as long as
//! all of them.

use std::path::Path;

use anyhow::Result;

use crate::{run, text};

#[derive(Default)]
pub(crate) struct Settings {
    known: Vec<(String, String)>,
    /// The servers, sorted.
    names: Vec<String>,
}

impl Settings {
    pub(crate) async fn of(folder: &Path) -> Result<Self> {
        let found = run(folder, ["config", "-z", "--get-regexp", "^(remote|branch|url)[.]"]).await?;
        // It also fails if there are none.
        let said = if found.status.success() { found.stdout } else { Vec::new() };
        Ok(Self::read(&String::from_utf8_lossy(&said)))
    }

    fn read(said: &str) -> Self {
        let mut settings = Self::default();
        for entry in said.split_terminator('\0') {
            // Without a line break it is a name alone, which stands for yes.
            let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
            // A name may have dots of its own.
            let name = key.strip_prefix("remote.").and_then(|it| it.rsplit_once('.'));
            if let Some((name, _)) = name
                && !settings.names.iter().any(|it| it == name)
            {
                settings.names.push(name.to_owned());
            }
            settings.known.push((key.to_owned(), value.to_owned()));
        }
        settings.names.sort();
        settings
    }

    fn values(&self, key: &str) -> impl DoubleEndedIterator<Item = &str> {
        self.known.iter().filter(move |it| it.0 == key).map(|it| it.1.as_str())
    }

    /// Where a branch is pushed. The same choice as Git's: what the user set, then `origin`, then the only one there
    /// is.
    pub(crate) fn remote(&self, branch: &str) -> Option<String> {
        let keys = [
            format!("branch.{branch}.pushremote"),
            "remote.pushdefault".into(),
            format!("branch.{branch}.remote"),
        ];
        // The last one counts.
        if let Some(chosen) = keys.iter().find_map(|it| self.values(it).next_back()) {
            return Some(chosen.to_owned());
        }
        match &self.names[..] {
            names if names.iter().any(|it| it == "origin") => Some("origin".into()),
            [only] => Some(only.clone()),
            _ => None,
        }
    }

    /// The address the branches of the folder are pushed to by default.
    pub(crate) async fn origin(&self, folder: &Path) -> Result<Option<String>> {
        let Some(name) = self.remote("") else { return Ok(None) };
        // The user may have others written differently, which only Git does right.
        let found = if self.known.iter().any(|it| it.0.starts_with("url.")) {
            let found = run(folder, ["remote", "get-url", &name]).await?;
            found.status.success().then(|| text(&found.stdout))
        } else {
            // More than one can be set, and Git reads from the first.
            self.values(&format!("remote.{name}.url")).next().map(|it| it.trim().to_owned())
        };
        Ok(found.filter(|it| !it.is_empty()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_of_a_branch_is_the_one_git_takes() {
        let of = |said: &[&str], branch| Settings::read(&said.join("\0")).remote(branch);
        let two = ["remote.b.url\nx", "remote.a.b.url\ny", "remote.a.b.fetch\nz"];
        assert_eq!(Settings::read(&two.join("\0")).names, ["a.b", "b"]);
        assert_eq!(of(&two, "main"), None, "nobody knows which one");
        assert_eq!(of(&two[..1], "main").as_deref(), Some("b"));
        assert_eq!(of(&[two[0], "remote.origin.url\nz"], "main").as_deref(), Some("origin"));
        let follows = [two[0], two[1], "branch.main.remote\na.b"];
        assert_eq!(of(&follows, "main").as_deref(), Some("a.b"));
        assert_eq!(of(&follows, "other"), None);
        // What is set later, for this repository, goes before what the user set for all.
        let all = [&follows[..], &["remote.pushdefault\nx", "remote.pushdefault\nb"]].concat();
        assert_eq!(of(&all, "main").as_deref(), Some("b"));
        let own = [&all[..], &["branch.main.pushremote\nmine"]].concat();
        assert_eq!(of(&own, "main").as_deref(), Some("mine"));
        assert_eq!(of(&[], "main"), None);
    }
}
