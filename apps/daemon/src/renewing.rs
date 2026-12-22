//! Installs newer programs of the agents by itself. Only if the user switched that on, and while no agent works.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crucible_proto::{Account, Failure, Install, Reason, Reply};

use crate::engine::Engine;
use crate::installs::Installs;

/// The programs are looked at first when the daemon starts.
const FIRST: Duration = Duration::from_secs(5 * 60);
const ROUND: Duration = Duration::from_secs(30 * 60);
/// So long a version has to be the newest one before it is installed. One with a fault is often withdrawn by then.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// An installation that failed is tried once more, a day later.
const TRIES: u8 = 2;

struct Seen {
    version: String,
    from: Instant,
    tries: u8,
}

/// The versions that wait for their day to be over, by the provider of their program.
#[derive(Default)]
struct Waiting(BTreeMap<String, Seen>);

impl Waiting {
    /// Whether it may be installed now. A program that is missing, or whose update is up to the user, never is.
    fn ripe(&mut self, it: &Install, now: Instant) -> bool {
        let newest = it.newest.as_ref().filter(|_| it.outdated && it.runs && it.place.is_some());
        let Some(newest) = newest else {
            self.0.remove(&it.provider);
            return false;
        };
        let fresh = || Seen { version: newest.clone(), from: now, tries: 0 };
        let seen = self.0.entry(it.provider.clone()).or_insert_with(fresh);
        if seen.version != *newest {
            *seen = fresh();
        }
        seen.tries < TRIES && now.duration_since(seen.from) >= DAY && it.running.is_none()
    }

    fn tried(&mut self, provider: &str, now: Instant) {
        if let Some(seen) = self.0.get_mut(provider) {
            (seen.from, seen.tries) = (now, seen.tries + 1);
        }
    }
}

/// Goes on as long as the daemon.
pub async fn renew(engine: Engine, installs: Installs) {
    let mut waiting = Waiting::default();
    tokio::time::sleep(FIRST).await;
    loop {
        if let Err(error) = round(&engine, &installs, &mut waiting).await {
            log::warn!("could not look for newer programs: {error}");
        }
        tokio::time::sleep(ROUND).await;
    }
}

async fn round(engine: &Engine, installs: &Installs, waiting: &mut Waiting) -> Result<(), Failure> {
    if !may(engine).await? {
        return Ok(());
    }
    for it in list(engine, installs, false).await? {
        if !waiting.ripe(&it, Instant::now()) {
            continue;
        }
        // Its maker may have withdrawn it since, and only the version that waited is installed.
        let again = list(engine, installs, true).await?;
        let again = again.iter().find(|again| again.provider == it.provider);
        if !again.is_some_and(|it| waiting.ripe(it, Instant::now())) || !theirs(engine, &it.provider).await? {
            continue;
        }
        if !may(engine).await? {
            return Ok(());
        }
        let Ok(begun) = installs.begin(&it.provider) else { continue };
        log::info!("installing {} {} by itself", it.name, it.newest.as_deref().unwrap_or_default());
        match begun.run(engine.clone()).await {
            Ok(_) => waiting.tried(&it.provider, Instant::now()),
            // A thread began to work with it just now, so nothing was run.
            Err(failure) if failure.reason == Some(Reason::AgentWorks) => {}
            Err(failure) => {
                waiting.tried(&it.provider, Instant::now());
                log::warn!("{}: {failure}", it.name);
            }
        }
    }
    Ok(())
}

/// Whether the user wants it, and nobody works.
async fn may(engine: &Engine) -> Result<bool, Failure> {
    let Reply::Upkeep { upkeep, .. } = engine.upkeep(None).await? else { unreachable!() };
    Ok(upkeep.installs && upkeep.updates && engine.rests().await?)
}

/// Whether the program is the one that is found by itself, and used. One that the user named is their own business.
async fn theirs(engine: &Engine, provider: &str) -> Result<bool, Failure> {
    let Reply::Accounts { accounts } = engine.accounts().await? else { unreachable!() };
    let named = |it: &Account| it.setup.as_ref().is_some_and(|it| !it.program.is_empty());
    Ok(accounts.iter().any(|it| it.id == provider && !it.unused() && !named(it)))
}

async fn list(engine: &Engine, installs: &Installs, fresh: bool) -> Result<Vec<Install>, Failure> {
    let Reply::Installs { installs } = installs.list(engine, fresh).await? else { unreachable!() };
    Ok(installs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn newest(version: &str) -> Install {
        Install {
            provider: "codex".into(),
            version: Some("1.0.0".into()),
            newest: Some(version.into()),
            outdated: true,
            place: Some("/usr/local/bin/codex".into()),
            runs: true,
            ..Install::default()
        }
    }

    #[test]
    fn a_version_is_only_installed_once_it_was_the_newest_for_a_day() {
        let (mut waiting, start) = (Waiting::default(), Instant::now());
        let hours = |it: u64| start + Duration::from_secs(it * 60 * 60);
        assert!(!waiting.ripe(&newest("1.1.0"), start));
        assert!(!waiting.ripe(&newest("1.1.0"), hours(23)));
        assert!(!waiting.ripe(&newest("1.1.1"), hours(24)), "another one waits again");
        assert!(!waiting.ripe(&newest("1.1.0"), hours(30)), "also the one before, if it comes back");
        assert!(waiting.ripe(&newest("1.1.0"), hours(54)));
    }

    #[test]
    fn an_installation_that_failed_is_tried_once_more_after_a_day() {
        let (mut waiting, start) = (Waiting::default(), Instant::now());
        let days = |it: u32| start + DAY * it;
        assert!(!waiting.ripe(&newest("1.1.0"), start) && waiting.ripe(&newest("1.1.0"), days(1)));
        waiting.tried("codex", days(1));
        assert!(!waiting.ripe(&newest("1.1.0"), days(1)) && waiting.ripe(&newest("1.1.0"), days(2)));
        waiting.tried("codex", days(2));
        assert!(!waiting.ripe(&newest("1.1.0"), days(9)));
    }

    #[test]
    fn nothing_is_installed_that_is_missing_new_enough_or_up_to_the_user() {
        let start = Instant::now();
        let ripe = |change: fn(&mut Install)| {
            let (mut waiting, mut it) = (Waiting::default(), newest("1.1.0"));
            change(&mut it);
            waiting.ripe(&it, start) || waiting.ripe(&it, start + DAY)
        };
        assert!(ripe(|_| {}));
        assert!(!ripe(|it| it.place = None));
        assert!(!ripe(|it| it.runs = false));
        assert!(!ripe(|it| it.outdated = false));
        assert!(!ripe(|it| it.newest = None));
        assert!(!ripe(|it| it.running = Some(String::new())));
    }
}
