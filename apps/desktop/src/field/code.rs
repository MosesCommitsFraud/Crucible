//! The languages of code in a message, and what chooses one.

use crucible_kit::{Button, Kind as ButtonKind, Look, Size, Texts};
use crucible_theme::{icons, language_icon};
use rune::{El, icon, row};

use super::lines::{Kind, language, lines};
use crate::app::App;
use crate::choice::{Of, choice};

/// As they stand behind a fence, and what they are called.
const LANGUAGES: [(&str, &str); 42] = [
    ("asm", "Assembly"),
    ("bash", "Bash"),
    ("c", "C"),
    ("cpp", "C++"),
    ("csharp", "C#"),
    ("css", "CSS"),
    ("dart", "Dart"),
    ("diff", "Diff"),
    ("dockerfile", "Dockerfile"),
    ("elixir", "Elixir"),
    ("go", "Go"),
    ("graphql", "GraphQL"),
    ("haskell", "Haskell"),
    ("html", "HTML"),
    ("java", "Java"),
    ("javascript", "JavaScript"),
    ("json", "JSON"),
    ("jsx", "JSX"),
    ("kotlin", "Kotlin"),
    ("lua", "Lua"),
    ("markdown", "Markdown"),
    ("php", "PHP"),
    ("powershell", "PowerShell"),
    ("python", "Python"),
    ("r", "R"),
    ("ruby", "Ruby"),
    ("rust", "Rust"),
    ("scala", "Scala"),
    ("scss", "SCSS"),
    ("sql", "SQL"),
    ("svelte", "Svelte"),
    ("swift", "Swift"),
    ("systemverilog", "SystemVerilog"),
    ("toml", "TOML"),
    ("tsx", "TSX"),
    ("typescript", "TypeScript"),
    ("verilog", "Verilog"),
    ("vhdl", "VHDL"),
    ("vue", "Vue"),
    ("xml", "XML"),
    ("yaml", "YAML"),
    ("zig", "Zig"),
];

fn common(language: &str) -> &str {
    match language {
        "plaintext" | "text" | "txt" => "",
        "assembly" | "s" => "asm",
        "sh" | "shell" => "bash",
        "c++" => "cpp",
        "c#" | "cs" => "csharp",
        "js" => "javascript",
        "md" => "markdown",
        "py" => "python",
        "rb" => "ruby",
        "rs" => "rust",
        "sv" | "system-verilog" => "systemverilog",
        "ts" => "typescript",
        "yml" => "yaml",
        other => other,
    }
}

pub fn name(language: &str, texts: &Texts) -> String {
    let language = common(language);
    let known = LANGUAGES.iter().find(|it| it.0 == language).map(|it| it.1);
    if language.is_empty() { texts.plain_text.to_owned() } else { known.unwrap_or(language).to_owned() }
}

/// Where the `at`th block of code begins and ends.
fn block(text: &str, at: usize) -> Option<(usize, usize)> {
    let lines = lines(text);
    let opens = |it: &usize| lines[*it].kind == Kind::Fence { opens: true };
    let first = (0..lines.len()).filter(opens).nth(at)?;
    let inside = lines[first + 1..].iter().take_while(|it| it.kind == Kind::Code).count();
    Some((lines[first].start, lines[first + inside].end))
}

impl App {
    pub fn language_of(&self, at: usize) -> String {
        let text = &self.draft().text;
        let line = block(text, at).and_then(|it| text[it.0..].lines().next());
        common(line.and_then(language).unwrap_or_default()).to_owned()
    }

    /// The languages with this in their name. One that is not known comes first while it is chosen.
    pub fn languages(&self, at: usize, search: &str, texts: &Texts) -> Vec<String> {
        let now = self.language_of(at);
        let known = |it: &String| it.is_empty() || LANGUAGES.iter().any(|(id, _)| id == it);
        let own = Some(now).filter(|it| !known(it));
        let all = std::iter::once("").chain(LANGUAGES.iter().map(|it| it.0)).map(str::to_owned);
        let search = search.to_lowercase();
        let found = |it: &String| it.contains(&search) || name(it, texts).to_lowercase().contains(&search);
        own.into_iter().chain(all).filter(found).collect()
    }

    /// What else stands behind the fence stays there.
    pub fn choose_language(&mut self, at: usize, chosen: &str) {
        let draft = self.draft_mut();
        let Some((start, end)) = block(&draft.text, at) else { return };
        let line = draft.text[start..].lines().next().unwrap_or_default();
        let marks = line.len() - line.trim_start_matches(['`', '~']).len();
        let from = start + marks;
        let old =
            line[marks..].len() - line[marks..].trim_start().len() + language(line).unwrap_or_default().len();
        (draft.anchor, draft.focus) = (from, from + old);
        draft.insert(chosen);
        draft.set_caret(end + chosen.len() - old);
    }
}

/// Says which language a block of code is in, and opens the list to choose another.
pub fn header(app: &App, at: usize, look: &Look, layer: &mut Vec<El>) -> El {
    let language = app.language_of(at);
    let sign = language_icon(if language.is_empty() { "txt" } else { &language });
    let name = name(&language, look.texts);
    let label = look.texts.code_language.replace("{}", &name);
    let sign = icon(&sign.icon, 14.0).color(sign.color(look.theme.dark)).a11y_hidden();
    let sign = row().key("sign").size(10.0, 14.0).child(sign.absolute(-2.0, 0.0));
    let open = app.choosing.as_ref().is_some_and(|it| it.of == Of::Language(at));
    let button = Button::new(&name).kind(ButtonKind::GhostMuted).size(Size::Xs).said(&label).on(open);
    let button = button.before(sign).after(&icons::CHEVRON_DOWN).face(look).key("language");
    choice(app, Of::Language(at), button, look, layer)
}
