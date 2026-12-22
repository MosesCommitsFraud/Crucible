//! Pictures of every scene of the window, dark and light, and one page that shows them side by side. Whoever
//! changes how something looks sees at once where else it changed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use anyhow::{Context, Result, bail};

use crate::{output, root};

/// The smallest window, so that what gets tight shows.
const SIZE: &str = "720x480";

/// The scenes whose content is the same as in a picture of the app the interface is modelled on, by the name
/// of that picture. See docs/portierung.md.
const BESIDE: &[(&str, &str)] = &[
    ("about", "einstellungen-about"),
    ("harbor", "gespraech"),
    ("harbor-add-project", "projekt-hinzufuegen"),
    ("harbor-welcome", "willkommen"),
    ("harbor-approval", "freigabe"),
    ("harbor-code", "gespraech-code"),
    ("harbor-commands", "menue-befehle"),
    ("harbor-delete", "dialog-loeschen"),
    ("harbor-details", "details-alles"),
    ("harbor-details-git", "details-git"),
    ("harbor-details-open", "details-oeffnen"),
    ("harbor-details-script", "details-skript"),
    ("harbor-details-branch", "details-zweig"),
    ("harbor-diff", "panel-diff"),
    ("harbor-diff-open", "panel-diff-offen"),
    ("harbor-diff-split", "panel-diff-geteilt"),
    ("harbor-files-tab", "panel-dateien"),
    ("harbor-file", "panel-datei"),
    ("harbor-draft", "eingabe-text"),
    ("harbor-written", "eingabe-markdown"),
    ("harbor-written-lists", "eingabe-listen"),
    ("harbor-written-code", "eingabe-block"),
    ("harbor-written-names", "eingabe-marken"),
    ("harbor-language", "eingabe-sprache"),
    ("harbor-empty", "leer"),
    ("harbor-failed", "fehler"),
    ("harbor-files", "menue-dateien"),
    ("harbor-go-to-file", "dateisuche"),
    ("harbor-hover", "zeile-schwebt"),
    ("harbor-menu", "zeile-menue"),
    ("harbor-efforts", "menue-aufwand"),
    ("harbor-models", "menue-modell"),
    ("harbor-new", "neu"),
    ("harbor-new-folder", "neu-umgebung"),
    ("harbor-new-branch", "neu-zweig"),
    ("harbor-palette", "palette"),
    ("harbor-palette-projects", "neu-projektwahl"),
    ("harbor-palette-search", "palette-suche"),
    ("harbor-plan", "plan"),
    ("harbor-providers", "einstellungen-providers"),
    ("providers-adding", "einstellungen-providers-neu"),
    ("providers-adding-identity", "einstellungen-providers-neu-angaben"),
    ("providers-adding-config", "einstellungen-providers-neu-konfig"),
    ("harbor-issue", "issue"),
    ("harbor-issues", "issues"),
    ("harbor-pull-page", "pull-request"),
    ("harbor-pull-check", "pull-request-checks"),
    ("harbor-pull-checks", "pull-request-pruefungen"),
    ("harbor-pull-code", "pull-request-code"),
    ("harbor-pull-timeline", "pull-request-timeline"),
    ("harbor-pulls-page", "pull-requests"),
    ("harbor-pulls-filter", "pull-requests-filter"),
    ("harbor-panel", "panel-neu"),
    ("harbor-pull-tab", "panel-pr"),
    ("harbor-panel-terminal", "panel-terminal"),
    ("harbor-question", "frage"),
    ("harbor-rename", "zeile-umbenennen"),
    ("harbor-rights", "menue-modus"),
    ("harbor-settings", "einstellungen-appearance"),
    ("harbor-environments", "einstellungen-connections"),
    ("harbor-access", "einstellungen-access"),
    ("harbor-settled", "erledigt"),
    ("harbor-skills", "menue-skills"),
    ("harbor-snooze", "zeile-schlummern"),
    ("harbor-terminal", "terminal"),
    ("harbor-tools", "einstellungen-tools"),
    ("harbor-usage-cost", "nutzung-cost"),
    ("harbor-usage-limits", "nutzung-limits"),
    ("harbor-usage-tokens", "nutzung-tokens"),
    ("harbor-work", "gespraech-arbeit"),
    ("harbor-working", "laeuft"),
    ("hosts-asleep", "einstellungen-machines-liste"),
    ("hosts-filled", "einstellungen-machines-neu"),
    ("hosts-menu", "einstellungen-machines-menue"),
    ("hosts-new", "einstellungen-machines-leer"),
    ("hosts-none", "einstellungen-machines"),
    ("settings-browser", "einstellungen-browser-desktop"),
];

#[derive(Default)]
struct Wanted<'a> {
    filter: Option<&'a str>,
    size: Option<&'a str>,
    /// The folder of the pictures to stand beside ours, one folder for each app in it.
    beside: Option<&'a Path>,
}

impl<'a> Wanted<'a> {
    fn read(args: &[&'a str]) -> Result<Self> {
        let mut wanted = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().copied().with_context(|| format!("{arg} needs a value"));
            match *arg {
                "--size" => wanted.size = Some(value()?),
                "--beside" => wanted.beside = Some(Path::new(value()?)),
                it if it.starts_with("--") => bail!("unknown argument {it}"),
                it => wanted.filter = Some(it),
            }
        }
        Ok(wanted)
    }
}

pub fn run(args: &[&str]) -> Result<()> {
    let Wanted { filter, size, beside } = Wanted::read(args)?;
    let size = size.unwrap_or(if beside.is_some() { "1280x820" } else { SIZE });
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
        .filter(|it| beside.is_none() || BESIDE.iter().any(|(scene, _)| scene == it))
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
                    if let Err(error) = snap(&program, &out, scene, theme, size) {
                        failed.lock().map(|mut it| it.push(format!("{scene} {theme}: {error:#}"))).ok();
                    }
                }
            });
        }
    });

    let models = beside.map(|it| models(it, &out, &scenes, size)).transpose()?.unwrap_or_default();
    std::fs::write(out.join("index.html"), page(&scenes, &models)).context("could not write the page")?;
    println!("{} pictures in {}", jobs.len(), out.join("index.html").display());
    crate::report("pictures", &failed.into_inner().unwrap_or_default())
}

/// A picture that stands beside a scene: the scene, the app and the theme it shows, and its file beside the page.
struct Model<'a> {
    scene: &'a str,
    app: String,
    theme: &'static str,
    file: String,
}

fn models<'a>(from: &Path, out: &Path, scenes: &[&'a str], size: &str) -> Result<Vec<Model<'a>>> {
    let folders = std::fs::read_dir(from).with_context(|| format!("could not read {}", from.display()))?;
    let mut apps: Vec<_> = folders.flatten().map(|it| it.path()).filter(|it| it.is_dir()).collect();
    apps.sort();
    let mut found = Vec::new();
    for scene in scenes {
        let Some((_, view)) = BESIDE.iter().find(|(it, _)| it == scene) else { continue };
        for folder in &apps {
            let app = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
            for theme in ["dark", "light"] {
                let picture = folder.join(format!("{view}-{theme}-{size}.png"));
                if picture.is_file() {
                    let file = format!("{scene}-{theme}-{app}.png");
                    std::fs::copy(&picture, out.join(&file))
                        .with_context(|| format!("could not copy {}", picture.display()))?;
                    found.push(Model { scene, app: app.clone(), theme, file });
                }
            }
        }
    }
    Ok(found)
}

fn snap(program: &str, out: &Path, scene: &str, theme: &str, size: &str) -> Result<()> {
    let file = out.join(format!("{scene}-{theme}.png"));
    let file = file.to_string_lossy();
    let args =
        ["--scene", scene, "--theme", theme, "--size", size, "--scale", "1", "--at", "1.0", "--snap", &file];
    output(out, program, &args).map(drop)
}

/// Every scene in one row, dark beside light. With pictures to hold it against, each theme has a row of its own.
fn page(scenes: &[&str], models: &[Model]) -> String {
    let image = |file: &str, says: &str| {
        format!(
            "<figure><img src=\"{file}\" alt=\"{says}\" loading=\"lazy\"><figcaption>{says}</figcaption></figure>"
        )
    };
    let rows: String = scenes
        .iter()
        .map(|scene| {
            let own = |theme| image(&format!("{scene}-{theme}.png"), &format!("{scene}, {theme}"));
            let of = |theme| -> String {
                let models = models.iter().filter(|it| it.scene == *scene && it.theme == theme);
                models.map(|it| image(&it.file, &format!("{}, {theme}", it.app))).collect()
            };
            let (dark, light) = (of("dark"), of("light"));
            let between = if dark.is_empty() && light.is_empty() { "" } else { "</div><div>" };
            format!(
                "<section id=\"{scene}\"><h2>{scene}</h2><div>{}{dark}{between}{}{light}</div></section>\n",
                own("dark"),
                own("light")
            )
        })
        .collect();
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Crucible: every scene</title>\n<style>\
         body{{margin:24px;font:13px/20px system-ui,sans-serif;background:#808080;color:#000}}\
         h2{{font-size:13px;margin:24px 0 8px}}div{{display:flex;gap:16px;flex-wrap:wrap;margin:0 0 16px}}figure{{margin:0}}\
         img{{width:720px;max-width:100%;height:auto}}</style></head>\n<body>\n{rows}</body></html>\n"
    )
}
