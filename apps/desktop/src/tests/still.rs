//! A still of the program must not reach the threads of whoever takes it.

use std::path::Path;
use std::process::Command;

/// The test program itself, once more. A test in `tests/` would have Cargo build the window a second time.
#[test]
#[ignore = "started by the test below"]
fn the_program() {
    // Whoever runs all ignored tests by hand would get the window with their own threads.
    if std::env::args().any(|it| it == "--tree") {
        crate::main();
    }
}

#[test]
fn a_still_keeps_away_from_the_data_of_the_user() {
    let home = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for paced in [&[][..], &["--realtime"]] {
        let tree = out.path().join("still.json");
        let mut still = Command::new(std::env::current_exe().unwrap());
        // The tests take what follows the two dashes for names that no test has, the window for its own arguments.
        still.args(["--exact", "tests::still::the_program", "--ignored", "--nocapture", "--"]);
        still.args(["--scene", "harbor", "--at", "1", "--tree"]).arg(&tree).args(paced);
        still.env_remove("CRUCIBLE_DATA");
        for name in ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME", "HOME", "USERPROFILE"] {
            still.env(name, home.path());
        }
        let run = still.output().unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        // The scene is still there, so nothing of a daemon took its place.
        assert!(std::fs::read_to_string(&tree).unwrap().contains("Fix the flaky checkout test"));
        std::fs::remove_file(tree).unwrap();
        assert!(!holds_data(home.path()), "it made a data folder with {paced:?}");
    }
}

/// Every system has the folder elsewhere in the home.
fn holds_data(folder: &Path) -> bool {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .any(|it| it.file_name().eq_ignore_ascii_case("crucible") || holds_data(&it.path()))
}
