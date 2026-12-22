//! Commands in an answer that can be run as they are.

const SHELLS: [&str; 7] = ["sh", "bash", "zsh", "fish", "shell", "powershell", "pwsh"];

/// The command in a code block, if it is a single line without anything that cannot be seen.
pub(crate) fn command(language: &str, source: &str) -> Option<String> {
    let command = source.trim();
    let runs = SHELLS.contains(&language) && !command.is_empty() && !command.ends_with('\\');
    (runs && !command.contains(is_hidden)).then(|| command.to_owned())
}

/// Letters that make a command look other than what the terminal gets.
fn is_hidden(letter: char) -> bool {
    letter.is_control()
        || matches!(letter,
            '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}' | '\u{890}'..='\u{891}'
            | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{110bd}' | '\u{110cd}'
            | '\u{13430}'..='\u{1345f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'..='\u{e007f}')
}

#[test]
fn only_a_command_that_is_what_it_looks_like_can_be_run() {
    assert_eq!(command("sh", "pnpm test\n").as_deref(), Some("pnpm test"));
    assert_eq!(command("ts", "pnpm test\n"), None);
    assert_eq!(command("sh", "cd a\npnpm test\n"), None);
    assert_eq!(command("sh", "pnpm \\\n"), None);
    assert_eq!(command("sh", "echo a\u{202e}b"), None);
    assert_eq!(command("bash", " \n"), None);
}
