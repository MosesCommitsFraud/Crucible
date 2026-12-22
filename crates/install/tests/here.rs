//! What is installed on this computer. Asks its package managers and the makers: `-- --ignored --nocapture`.

use crucible_agent::process::{ask, find};

#[tokio::test]
#[ignore = "goes to the network"]
async fn programs_that_are_here_are_placed() {
    for program in &crucible_install::PROGRAMS {
        let Some(path) = find(program.command) else { continue };
        let said = ask(&path, &["--version"], &Vec::new()).unwrap_or_default();
        let version = said.split_whitespace().map(|it| it.trim_start_matches('v'));
        let version = version.into_iter().find(|it| it.starts_with(|sign: char| sign.is_ascii_digit()));
        let found = crucible_install::look(program, &path, version);
        let newest = crucible_install::newest(program, &found, version).await;
        println!("{}: {version:?} by {:?}, newest {newest:?}, {:?}", program.name, found.way, found.line);
    }
}
