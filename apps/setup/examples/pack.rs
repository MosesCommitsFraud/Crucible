//! Puts our own program in front of the package of a setup that Rune made: `pack <crucible-setup.exe> <setup.exe>`.
//! `cargo xtask pakete` does it.

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use rune_update::win_install::{append_overlay, read_overlay_from_path};

    let named: Vec<_> = std::env::args_os().skip(1).map(std::path::PathBuf::from).collect();
    let [front, setup] = named.as_slice() else { return Err("pack <crucible-setup.exe> <setup.exe>".into()) };
    let info = read_overlay_from_path(setup)?.ok_or("there is no package in the setup")?;
    let (from, long) =
        (usize::try_from(info.footer.payload_offset)?, usize::try_from(info.footer.payload_len)?);
    let whole = std::fs::read(setup)?;
    let package = whole.get(from..from + long).ok_or("the package is cut off")?;
    let mut packed = std::fs::read(front)?;
    append_overlay(&mut packed, package, &info.meta)?;
    std::fs::write(setup, &packed)?;
    println!("{}: {} instead of {} bytes", setup.display(), packed.len(), whole.len());
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
