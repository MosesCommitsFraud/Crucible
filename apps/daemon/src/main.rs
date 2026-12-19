//! `crucibled`. Runs until it is asked to stop; see `crucible_client::Profile` for where it keeps its data.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::process::ExitCode;
use std::sync::Arc;

use anyhow::Result;
use crucible_acp::OpenCode;
use crucible_agent::Provider;
use crucible_agent::scripted::Scripted;
use crucible_claude::Claude;
use crucible_client::Profile;
use crucible_codex::Codex;
use crucibled::{Home, Providers, logfile, serve};

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("crucibled {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error:#}");
            eprintln!("crucibled: {error:#}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn run() -> Result<()> {
    let profile = Profile::from_environment()?;
    // Before the log is opened: a second daemon must not write into the first one's files.
    let home = Home::claim(profile.clone())?;
    logfile::init(&profile.log())?;
    serve(home, providers()).await
}

fn providers() -> Providers {
    let mut providers: Vec<Arc<dyn Provider>> = vec![
        Arc::new(Claude::detect(crucible_claude::find())),
        Arc::new(Codex::detect(crucible_codex::find())),
        Arc::new(OpenCode::detect(crucible_acp::find())),
    ];
    if std::env::var_os("CRUCIBLE_SCRIPTED").is_some() {
        providers.push(Arc::new(Scripted));
    }
    providers.into_iter().map(|provider| (provider.account().id, provider)).collect()
}
