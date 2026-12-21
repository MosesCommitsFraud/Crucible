//! Pictures of every scene of the window, dark and light, and one page that shows them side by side. Whoever
//! changes how something looks sees at once where else it changed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use anyhow::{Context, Result, bail};

use crate::{output, root};

/// The smallest window, so that what gets tight shows.
const SIZE: &str = "720x480";

pub fn run(filter: Option<&str>) -> Result<()> {
    let root = root();
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    // Scenes exist only in a debug build.
    let built = Command::new("cargo").args(["build", "-p", "crucible-desktop"]).current_dir(&root).status();
    if !built.context("could not start cargo")?.success() {
        bail!("crucible-desktop could not be built");
    }
    let program = target.join("debug").join(format!("crucible-desktop{}", std::env::consts::EXE_SUFFIX));
    let program = program.to_string_lossy().into_owned();
    let scenes = output(&root, &program, &["--list-scenes"])?;
    let scenes: Vec<&str> = scenes
        .lines()
        .map(str::trim)
        .filter(|it| !it.is_empty() && filter.is_none_or(|f| it.contains(f)))
        .collect();
    if scenes.is_empty() {
        bail!("no scene matches");
    }
    let out = target.join("bilder");
    std::fs::create_dir_all(&out).with_context(|| format!("could not create {}", out.display()))?;

    let jobs: Vec<(&str, &str)> =
        scenes.iter().flat_map(|scene| ["dark", "light"].map(|theme| (*scene, theme))).collect();
    let next = Mutex::new(jobs.iter());
    let failed = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, |it| it.get().min(8));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some((scene, theme)) = next.lock().ok().and_then(|mut it| it.next().copied()) {
                    if let Err(error) = snap(&program, &out, scene, theme) {
                        failed.lock().map(|mut it| it.push(format!("{scene} {theme}: {error:#}"))).ok();
                    }
                }
            });
        }
    });

    std::fs::write(out.join("index.html"), page(&scenes)).context("could not write the page")?;
    println!("{} pictures in {}", jobs.len(), out.join("index.html").display());
    crate::report("pictures", &failed.into_inner().unwrap_or_default())
}

fn snap(program: &str, out: &Path, scene: &str, theme: &str) -> Result<()> {
    let file = out.join(format!("{scene}-{theme}.png"));
    let file = file.to_string_lossy();
    let args =
        ["--scene", scene, "--theme", theme, "--size", SIZE, "--scale", "1", "--at", "1.0", "--snap", &file];
    output(out, program, &args).map(drop)
}

/// Every scene in one row, dark beside light.
fn page(scenes: &[&str]) -> String {
    let rows: String = scenes
        .iter()
        .map(|scene| {
            format!(
                "<section id=\"{scene}\"><h2>{scene}</h2><div><img src=\"{scene}-dark.png\" alt=\"{scene}, dark\" \
                 loading=\"lazy\"><img src=\"{scene}-light.png\" alt=\"{scene}, light\" loading=\"lazy\"></div></section>\n"
            )
        })
        .collect();
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Crucible: every scene</title>\n<style>\
         body{{margin:24px;font:13px/20px system-ui,sans-serif;background:#808080;color:#000}}\
         h2{{font-size:13px;margin:24px 0 8px}}div{{display:flex;gap:16px;flex-wrap:wrap}}\
         img{{width:720px;max-width:100%;height:auto}}</style></head>\n<body>\n{rows}</body></html>\n"
    )
}
