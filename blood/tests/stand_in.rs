//! Stands in the place of `claude.exe` and runs `claude.py` instead, since the daemon only starts programs.
//!
//!     rustc -O stand_in.rs -o <folder>/claude.exe

fn main() {
    let named = |name| std::env::var_os(name).expect("set by agent.py");
    let status = std::process::Command::new(named("STAND_IN_PYTHON"))
        .arg(named("STAND_IN"))
        .args(std::env::args_os().skip(1))
        .status();
    std::process::exit(status.ok().and_then(|it| it.code()).unwrap_or(1));
}
