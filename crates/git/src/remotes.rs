//! The servers a repository knows.

use std::path::Path;

use anyhow::{Result, ensure};

use crate::{done, run, text};

/// Adds a server under this name, or under one like it if another server is called that already. One that has the
/// address stays as it is. Says how it is called.
pub async fn add_remote(folder: &Path, name: &str, address: &str) -> Result<String> {
    // Git would read them as options.
    ensure!(!name.starts_with('-') && !address.starts_with('-') && !address.is_empty(), "no address");
    let known = text(&run(folder, ["remote"]).await?.stdout);
    for it in known.lines() {
        let found = run(folder, ["config", "--get", &format!("remote.{it}.url")]).await?;
        if found.status.success() && text(&found.stdout) == address {
            return Ok(it.to_owned());
        }
    }
    let free = |it: &String| !known.lines().any(|known| known == it);
    let more = (1..).map(|it| format!("{name}-{it}"));
    let name = std::iter::once(name.to_owned()).chain(more).find(free).unwrap_or_default();
    done(run(folder, ["remote", "add", "--", &name, address]).await?)?;
    Ok(name)
}
