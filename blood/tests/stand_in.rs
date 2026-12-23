//! Stands in the place of a program such as `claude.exe` and runs a script instead, since the daemon only starts programs.
//! `STAND_IN_OP` names the one for `op.exe`, and `STAND_IN` the one for all that have none of their own.
//!
//!     rustc -O stand_in.rs -o <folder>/claude.exe

fn main() {
    let named = |name: &str| std::env::var_os(name).expect("set by agent.py");
    let own = std::env::current_exe().expect("it runs");
    let own = own.file_stem().unwrap_or_default().to_string_lossy().to_uppercase();
    let script = std::env::var_os(format!("STAND_IN_{own}")).unwrap_or_else(|| named("STAND_IN"));
    let status = std::process::Command::new(named("STAND_IN_PYTHON"))
        .arg(script)
        .args(std::env::args_os().skip(1))
        .status();
    std::process::exit(status.ok().and_then(|it| it.code()).unwrap_or(1));
}
