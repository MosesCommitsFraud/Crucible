//! Pages of HTML that agents draw for their conversation: charts, diagrams, mock-ups. Each is kept as a file, and
//! drawn as wide and in the colours that the window has.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use crucible_proto::{Blob, Failure, FailureKind, ItemId, OwnTool, Reply};
use serde_json::{Value, json};

use crate::browser::{Browsers, Drawn, Source};

pub const PREVIEW: &str = "html_preview";
pub const RENDER: &str = "html_render";
pub const TOOLS: [&str; 2] = [PREVIEW, RENDER];

/// How wide the conversation usually is.
pub const COLUMN: u32 = 728;
const WIDTHS: (u32, u32) = (240, 1600);
const LONGEST_TITLE: usize = 200;
const LARGEST: usize = 5 * 1024 * 1024;

/// What a page looks like that says nothing itself.
const BASE: &str = include_str!("html/base.css");

/// The colours agents see in a preview, by name, light and dark.
const COLORS: [(&str, &str, &str); 41] = [
    ("background", "#fcfcfc", "#0a0a0a"),
    ("foreground", "#27272a", "#f5f5f5"),
    ("muted", "#fafafa", "#111111"),
    ("muted-foreground", "#71717b", "#818181"),
    ("card", "#ffffff", "#111111"),
    ("card-foreground", "#27272a", "#f5f5f5"),
    ("popover", "#ffffff", "#111111"),
    ("popover-foreground", "#27272a", "#f5f5f5"),
    ("secondary", "#fafafa", "#111111"),
    ("secondary-foreground", "#27272a", "#f5f5f5"),
    ("border", "#e4e4e7", "#191919"),
    ("input", "#d4d4d8", "#1e1e1e"),
    ("ring", "#1b4ed8", "#346bf1"),
    ("primary", "#1b4ed8", "#346bf1"),
    ("primary-foreground", "#ffffff", "#ffffff"),
    ("accent", "#1b4ed8", "#346bf1"),
    ("accent-foreground", "#ffffff", "#ffffff"),
    ("accent-surface", "#f4f4f5", "#141414"),
    ("accent-surface-foreground", "#18181b", "#f5f5f5"),
    ("destructive", "#fb2c36", "#fb414a"),
    ("destructive-foreground", "#c10007", "#ff6467"),
    ("destructive-surface", "#fcebec", "#301214"),
    ("warning", "#fe9a00", "#fe9a00"),
    ("warning-foreground", "#bb4d00", "#ffb900"),
    ("warning-surface", "#fcf4e8", "#312108"),
    ("success", "#10b981", "#10b981"),
    ("success-foreground", "#047857", "#34d399"),
    ("info", "#3b82f6", "#3b82f6"),
    ("info-foreground", "#1d4ed8", "#60a5fa"),
    ("code-background", "#ffffff", "#111111"),
    ("code-foreground", "#27272a", "#f5f5f5"),
    ("chart-1", "#1b4ed8", "#346bf1"),
    ("chart-2", "#0d9488", "#2dd4bf"),
    ("chart-3", "#d97706", "#fbbf24"),
    ("chart-4", "#9333ea", "#c084fc"),
    ("chart-5", "#e11d48", "#fb7185"),
    ("chart-6", "#65a30d", "#a3e635"),
    ("radius", "0.625rem", "0.625rem"),
    ("font-sans", SANS, SANS),
    ("font-mono", MONO, MONO),
    ("color-scheme", "light", "dark"),
];
const SANS: &str = "-apple-system, BlinkMacSystemFont, \"Segoe UI\", system-ui, sans-serif";
const MONO: &str = "\"SF Mono\", SFMono-Regular, Menlo, Consolas, \"Liberation Mono\", monospace";

const LAYOUT: &str = "The frame is as wide as a reply (728px, less in a narrow window), on the background of the \
    thread. Leave html, body and the outer element without a background color, outer card, border, banner title \
    or side padding. This wins over any rule that sets a page background. There is an 8px gutter around the \
    page. Use fluid widths, and wrap wide tables in overflow-x:auto divs. A box that needs its own background \
    gets 16px padding and var(--radius) corners. Give charts fixed pixel heights. Let the content set the \
    height; vh or height:100% on html/body is rejected or comes out too low.";
const THEME: &str = "Use the theme's CSS variables on :root, not fixed colors: --background, --foreground, --muted, \
    --card, --popover, --secondary, --border, --ring, --primary, --accent, --destructive, --warning, --success, \
    --info, --code-background (most have a matching -foreground; accent, destructive and warning also have \
    -surface), --chart-1 to --chart-6, --radius, --font-sans, --font-mono. The base sheet sets text and font.";

/// The tools, as the agent sees them.
pub fn tools() -> Vec<OwnTool> {
    let html = json!({ "type": "string", "description": "The whole page, if it is not in a file" });
    let path = json!({
        "type": "string",
        "description": "An .html file in the folder of this thread, instead of html",
    });
    vec![
        OwnTool {
            name: PREVIEW.into(),
            description: format!(
                "Draw an HTML page to look at it before you show it with {RENDER}: gives pictures, the height and \
                 what went wrong in it. Only you see this. {RENDER} says how a page should be made."
            ),
            schema: json!({
                "type": "object",
                "properties": {
                    "html": html,
                    "path": path,
                    "width": { "type": "integer", "minimum": WIDTHS.0, "maximum": WIDTHS.1, "description": "728 if left out" },
                    "appearance": { "enum": ["dark", "light"], "description": "dark if left out" },
                },
            }),
        },
        OwnTool {
            name: RENDER.into(),
            description: format!(
                "Show the user a finished HTML page (chart, diagram, mock-up) in this thread, above your final reply. \
                 Do not announce or restate the page. The user sees it as a picture: nothing in it can be clicked, so \
                 show at once what matters. Local images are not loaded, so put them in as data: addresses. \
                 {LAYOUT} {THEME}"
            ),
            schema: json!({
                "type": "object",
                "properties": {
                    "html": html,
                    "path": path,
                    "title": { "type": "string", "minLength": 1, "maxLength": LONGEST_TITLE },
                },
                "required": ["title"],
            }),
        },
    ]
}

fn invalid(said: impl Into<String>) -> Failure {
    Failure::new(FailureKind::Invalid, said)
}

/// The page a tool is about, from what it was given or from a file in `folder`.
pub fn given(arguments: &Value, folder: &Path) -> Result<String, Failure> {
    let text = |key: &str| arguments[key].as_str().filter(|it| !it.trim().is_empty());
    let html = match (text("html"), text("path")) {
        (Some(html), None) => html.to_owned(),
        (None, Some(path)) => read(folder, path)?,
        _ => return Err(invalid("give either html or path")),
    };
    if html.len() > LARGEST {
        return Err(invalid("the page is larger than 5 MiB"));
    }
    if let Some(found) = window_height(&html) {
        return Err(invalid(format!(
            "the page sizes itself by the window ({found}), but its frame is as high as its content. Use pixels."
        )));
    }
    Ok(html)
}

fn read(folder: &Path, path: &str) -> Result<String, Failure> {
    let found =
        std::fs::canonicalize(folder.join(path)).map_err(|_| invalid(format!("there is no {path}")))?;
    let folder = std::fs::canonicalize(folder).map_err(|error| invalid(error.to_string()))?;
    if !found.starts_with(&folder) || !is_page(&found) {
        return Err(invalid("path must be an .html file in the folder of this thread"));
    }
    if std::fs::metadata(&found).is_ok_and(|it| it.len() > LARGEST as u64) {
        return Err(invalid("the page is larger than 5 MiB"));
    }
    std::fs::read_to_string(&found).map_err(|error| invalid(format!("{path}: {error}")))
}

/// The first height in the styles of a page that depends on the window, such as `100vh`.
fn window_height(html: &str) -> Option<&str> {
    // ASCII only, so that the places stay the same.
    let low = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = low[from..].find("<style").map(|it| from + it) {
        let end = low[at..].find("</style").map_or(low.len(), |it| at + it);
        if let Some(found) = by_window(&low[at..end]) {
            return Some(&html[at..end][found]);
        }
        from = end;
    }
    for quote in ['"', '\''] {
        let begins = format!("style={quote}");
        let mut from = 0;
        while let Some(at) = low[from..].find(&begins).map(|it| from + it + begins.len()) {
            let end = low[at..].find(quote).map_or(low.len(), |it| at + it);
            if let Some(found) = by_window(&low[at..end]) {
                return Some(&html[at..end][found]);
            }
            from = end;
        }
    }
    None
}

fn by_window(css: &str) -> Option<std::ops::Range<usize>> {
    let bytes = css.as_bytes();
    let word = |it: Option<&u8>| it.is_some_and(|it| it.is_ascii_alphanumeric() || matches!(it, b'-' | b'_'));
    css.match_indices(|it: char| it.is_ascii_digit()).find_map(|(at, _)| {
        // The end of a number that stands by itself.
        let before = |it: &(usize, char)| !it.1.is_ascii_digit() && it.1 != '.';
        let start = css[..=at].char_indices().rfind(before).map_or(0, |(at, it)| at + it.len_utf8());
        if start > 0 && word(bytes.get(start - 1)) && bytes[start - 1] != b'-' {
            return None;
        }
        let unit = &css[at + 1..];
        let unit = unit.strip_prefix(['s', 'l', 'd']).unwrap_or(unit);
        let long = ["vmax", "vh", "vb"].into_iter().find(|it| unit.starts_with(it))?.len();
        let end = css.len() - unit.len() + long;
        (!word(bytes.get(end))).then_some(start..end)
    })
}

/// The page with what stands before every one. `colors` are those of the window, by the names of [`COLORS`].
fn framed(html: &str, colors: &BTreeMap<String, String>, dark: bool) -> String {
    let mut before = String::from("<!doctype html><meta charset=\"utf-8\"><style>:root{");
    for (name, light, night) in COLORS {
        let fits = |it: &&String| !it.contains([';', '{', '}', '<', '>', '\\']);
        let value = colors.get(name).filter(fits).map_or(if dark { night } else { light }, String::as_str);
        let begins = if name == "color-scheme" { "" } else { "--" };
        let _ = write!(before, "{begins}{name}:{value};");
    }
    before.push('}');
    before.push_str(BASE);
    before.push_str("</style>");
    before.push_str(html.trim_start_matches('\u{feff}'));
    before
}

/// What the agent gets to see.
pub async fn preview(
    browsers: &Browsers,
    html: &str,
    arguments: &Value,
    shots: &Path,
) -> Result<String, Failure> {
    let width = arguments["width"].as_u64().map_or(COLUMN, |it| u32::try_from(it).unwrap_or(u32::MAX));
    let width = width.clamp(WIDTHS.0, WIDTHS.1);
    let dark = arguments["appearance"] != "light";
    let ground = BTreeMap::new();
    // Agents look at it without the window behind it.
    let page = format!("{}<style>html{{background:var(--background)}}</style>", framed(html, &ground, dark));
    let drawn = browsers.draw(Source::Text(&page), width).await?;
    let pictures = keep(shots, &ItemId::new().to_string(), &drawn)?;
    let mut said = format!("The page is {} px high at a width of {width}.", drawn.height);
    let _ =
        write!(said, " Look at it with your tool for images, from the top down:\n{}", pictures.join("\n"));
    said.push_str(&complaints(&drawn));
    Ok(said)
}

/// What went wrong in a page, for the agent.
pub fn complaints(drawn: &Drawn) -> String {
    if drawn.said.is_empty() { String::new() } else { format!("\nProblems:\n{}", drawn.said.join("\n")) }
}

/// Keeps a page for as long as its thread is there.
pub fn save(folder: &Path, html: &str) -> Result<PathBuf, Failure> {
    let path = folder.join(format!("{}.html", ItemId::new()));
    std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&path, html)).map_err(internal)?;
    Ok(path)
}

/// Draws a page that was kept in `folder`, for the window.
pub async fn draw(
    browsers: &Browsers,
    folder: &Path,
    (path, width): (&str, u32),
    colors: &BTreeMap<String, String>,
    dark: bool,
) -> Result<Reply, Failure> {
    let path = Path::new(path);
    if path.parent() != Some(folder) || path.extension().is_none_or(|it| it != "html") {
        return Err(Failure::new(FailureKind::NotFound, "this is no page of a conversation"));
    }
    let html = std::fs::read_to_string(path)
        .map_err(|error| Failure::new(FailureKind::NotFound, error.to_string()))?;
    let drawn =
        browsers.draw(Source::Text(&framed(&html, colors, dark)), width.clamp(WIDTHS.0, WIDTHS.1)).await?;
    Ok(Reply::PageDrawn { pictures: drawn.parts.into_iter().map(Blob).collect(), height: drawn.height })
}

/// Draws a file of the user, with everything beside it that it uses.
pub async fn draw_file(browsers: &Browsers, path: &str, width: u32) -> Result<Reply, Failure> {
    let file = Path::new(path);
    if !file.is_absolute() || !file.is_file() || !is_page(file) {
        return Err(Failure::new(FailureKind::NotFound, "this is no page"));
    }
    let drawn = browsers.draw(Source::File(path), width.clamp(WIDTHS.0, WIDTHS.1)).await?;
    Ok(Reply::PageDrawn { pictures: drawn.parts.into_iter().map(Blob).collect(), height: drawn.height })
}

fn is_page(path: &Path) -> bool {
    path.extension().is_some_and(|it| it.eq_ignore_ascii_case("html") || it.eq_ignore_ascii_case("htm"))
}

/// Writes the pictures of a page.
fn keep(folder: &Path, name: &str, drawn: &Drawn) -> Result<Vec<String>, Failure> {
    std::fs::create_dir_all(folder).map_err(internal)?;
    let parts = drawn.parts.iter().enumerate().map(|(at, png)| {
        let path = folder.join(format!("{name}-{at}.png"));
        std::fs::write(&path, png).map_err(internal)?;
        Ok(path.to_string_lossy().into_owned())
    });
    parts.collect()
}

fn internal(error: impl ToString) -> Failure {
    Failure::new(FailureKind::Internal, error.to_string())
}

/// What a page is called, and what is said if it has no name.
pub fn title(arguments: &Value) -> Result<String, Failure> {
    let title = arguments["title"].as_str().map(str::trim).filter(|it| !it.is_empty());
    let title = title.ok_or_else(|| invalid("give the page a title"))?;
    Ok(title.chars().take(LONGEST_TITLE).collect())
}

/// The page as it is measured before it is shown.
pub async fn measured(browsers: &Browsers, html: &str) -> Result<Drawn, Failure> {
    browsers.draw(Source::Text(&framed(html, &BTreeMap::new(), true)), COLUMN).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_may_not_be_as_high_as_the_window() {
        let found = |html: &str| window_height(html).map(str::to_owned);
        assert_eq!(found("<style>.a { height: 100vh }</style>").as_deref(), Some("100vh"));
        assert_eq!(found("<STYLE>a{min-height:calc(50.5dvh - 2px)}</STYLE>").as_deref(), Some("50.5dvh"));
        assert_eq!(found("<p style='height:10vmax'>").as_deref(), Some("10vmax"));
        assert_eq!(found("<style>a{width:100vw;height:20px}</style><p>100vh is a unit</p>"), None);
        assert_eq!(found("<style>.x1vh{color:red}</style>"), None);
        assert_eq!(found("<style>/* ≥100vh */</style>").as_deref(), Some("100vh"));
    }

    #[test]
    fn a_page_has_the_colours_of_the_window() {
        let colors = |value: &str| BTreeMap::from([("card".to_owned(), value.to_owned())]);
        let page = framed("<p>Hi</p>", &colors("#123456"), true);
        assert!(page.contains("--card:#123456;") && page.contains("--background:#0a0a0a;"));
        assert!(page.contains("color-scheme:dark;") && page.ends_with("<p>Hi</p>"));
        let page = framed("", &colors("red;} </style><script>"), false);
        assert!(page.contains("--card:#ffffff;"));
    }

    #[test]
    fn only_pages_of_the_thread_are_read() {
        let folder = tempfile::tempdir().unwrap();
        let inner = folder.path().join("inner");
        std::fs::create_dir(&inner).unwrap();
        std::fs::write(folder.path().join("out.html"), "out").unwrap();
        std::fs::write(inner.join("in.html"), "in").unwrap();
        std::fs::write(inner.join("in.txt"), "in").unwrap();
        let read = |path: &str| given(&json!({ "path": path }), &inner);
        assert_eq!(read("in.html").unwrap(), "in");
        assert!(read("../out.html").is_err() && read("in.txt").is_err() && read("none.html").is_err());
        assert!(given(&json!({ "path": "in.html", "html": "x" }), &inner).is_err());
        assert!(given(&json!({}), &inner).is_err());
    }

    /// Needs a Chromium: `cargo test -p crucibled html -- --ignored`.
    #[tokio::test]
    #[ignore = "starts a Chromium"]
    async fn a_page_is_drawn_whole() {
        let folder = tempfile::tempdir().unwrap();
        let browsers = Browsers::new(folder.path().join("browser"), folder.path().join("pictures"));
        let html =
            "<div style='height:1500px;background:var(--card)'></div><script>console.error('Oh')</script>";
        let drawn = measured(&browsers, html).await.unwrap();
        assert_eq!((drawn.height, drawn.parts.len()), (1516, 2));
        assert_eq!(drawn.said, ["Oh"]);
        let first = image::load_from_memory(&drawn.parts[0]).unwrap().to_rgba8();
        assert_eq!(first.dimensions(), (1456, 2000));
        assert_eq!((first.get_pixel(2, 2)[3], first.get_pixel(700, 700).0), (0, [0x11, 0x11, 0x11, 255]));

        let kept = folder.path().join("kept");
        let path = save(&kept, html).unwrap();
        let path = path.to_str().unwrap();
        let reply = draw(&browsers, &kept, (path, 400), &BTreeMap::new(), false).await.unwrap();
        let Reply::PageDrawn { pictures, height } = reply else { panic!() };
        assert_eq!((pictures.len(), height), (2, 1516));
        // A file of the user looks like in any browser, with its styles beside it.
        std::fs::write(folder.path().join("site.css"), "body { margin: 0; background: #0000ff }").unwrap();
        let site = folder.path().join("a site.html");
        std::fs::write(&site, "<link rel=stylesheet href=site.css><p style='margin:0; height:2100px'>Hi")
            .unwrap();
        let reply = draw_file(&browsers, site.to_str().unwrap(), 400).await.unwrap();
        let Reply::PageDrawn { pictures, height } = reply else { panic!() };
        assert_eq!((pictures.len(), height), (3, 2100));
        let first = image::load_from_memory(&pictures[0].0).unwrap().to_rgba8();
        assert_eq!(first.get_pixel(700, 700).0, [0, 0, 255, 255]);
        assert!(draw_file(&browsers, "a site.html", 400).await.is_err());
        let other = folder.path().join("other.html");
        std::fs::write(&other, "").unwrap();
        assert!(
            draw(&browsers, &kept, (other.to_str().unwrap(), 400), &BTreeMap::new(), false).await.is_err()
        );
    }
}
