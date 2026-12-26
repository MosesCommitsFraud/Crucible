//! `crucibled`. Runs until it is asked to stop; see `crucible_client::Profile` for where it keeps its data.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::process::ExitCode;
use std::sync::Arc;

use anyhow::Result;
use crucible_acp::Speaker;
use crucible_agent::Provider;
use crucible_agent::scripted::Scripted;
use crucible_claude::Claude;
use crucible_client::Profile;
use crucible_codex::Codex;
use crucible_muse::Muse;
use crucible_opencode::OpenCode;
use crucible_pi::Pi;
use crucibled::{Home, Providers, logfile, serve};

/// What answers a window is large, and a thread has 2 MiB otherwise. One that needs more takes the daemon with it.
const STACK: usize = 8 * 1024 * 1024;

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("crucibled {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let relay = std::env::args().nth(1).as_deref() == Some("relay");
    match if relay { self::relay() } else { run() } {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error:#}");
            eprintln!("crucibled: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Leads whoever reads and writes here to the daemon, such as a window on another computer.
#[tokio::main(flavor = "current_thread")]
async fn relay() -> Result<()> {
    crucible_client::relay(&Profile::from_environment()?).await?;
    // It may still wait for something to read, and the runtime would wait with it.
    std::process::exit(0)
}

fn run() -> Result<()> {
    let profile = Profile::from_environment()?;
    // Before the log is opened: a second daemon must not write into the first one's files.
    let home = Home::claim(profile.clone())?;
    logfile::init(&profile.log())?;
    let runtime =
        tokio::runtime::Builder::new_multi_thread().enable_all().thread_stack_size(STACK).build()?;
    runtime.block_on(serve(home, providers()))
}

fn providers() -> Providers {
    let mut providers: Vec<Arc<dyn Provider>> = vec![
        Arc::new(Claude::detect(crucible_claude::find())),
        Arc::new(Codex::detect(crucible_codex::find())),
        Arc::new(OpenCode::detect(crucible_opencode::find())),
        Arc::new(Speaker::detect(&crucible_acp::ANTIGRAVITY)),
        Arc::new(Speaker::detect(&crucible_acp::FX)),
        Arc::new(Speaker::detect(&crucible_acp::GROK)),
        Arc::new(Speaker::detect(&crucible_acp::KIRO)),
        Arc::new(Muse::detect(crucible_muse::find())),
        Arc::new(Pi::detect(crucible_pi::find())),
    ];
    if std::env::var_os("CRUCIBLE_SCRIPTED").is_some() {
        providers.push(Arc::new(Scripted));
    }
    providers.into_iter().map(|provider| (provider.account().id, provider)).collect()
}
