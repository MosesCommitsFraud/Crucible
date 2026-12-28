//! Which pull requests an agent opened with a command, as not every agent links them itself.

use crucible_proto::{Tool, ToolClass, ToolState};

/// The programs that open one, and what they are told to do so.
const OPENS: [[&str; 3]; 4] =
    [["gh", "pr", "create"], ["gh", "pr", "new"], ["glab", "mr", "create"], ["glab", "mr", "new"]];
/// What names others. Nobody can tell then which of them is new.
const LISTS: [&[&str]; 5] = [
    &["gh", "pr", "list"],
    &["gh", "pr", "status"],
    &["gh", "search"],
    &["gh", "api"],
    &["glab", "mr", "list"],
];
/// What may stand before a command.
const BEFORE: [&str; 9] = ["do", "then", "else", "env", "time", "nohup", "sudo", "command", "&"];

/// The addresses of the pull requests that this call opened: each on a line of its own in what it wrote. None if there
/// are more of them than were opened.
pub fn addresses(tool: &Tool) -> Vec<String> {
    let over = matches!(tool.state, ToolState::Done | ToolState::Failed);
    let Some(script) = tool.input["command"].as_str().filter(|_| over && tool.class == ToolClass::Command)
    else {
        return Vec::new();
    };
    let code = code(&without_texts(script));
    let commands: Vec<Vec<&str>> =
        code.split([';', '&', '|', '\n', '(', ')', '{', '}', '`']).map(words).collect();
    let runs = |it: &[&str]| commands.iter().filter(|words| words.starts_with(it)).count();
    let opened: usize = OPENS.iter().map(|it| runs(it)).sum();
    if opened == 0 || LISTS.iter().any(|it| runs(it) > 0) {
        return Vec::new();
    }
    let mut found: Vec<String> = Vec::new();
    for line in tool.output.lines().map(str::trim) {
        let alone = line.starts_with("https://") && !line.contains(char::is_whitespace);
        if alone && is_pull(line) && !script.contains(line) && !found.iter().any(|it| it == line) {
            found.push(line.to_owned());
        }
    }
    if found.len() > opened { Vec::new() } else { found }
}

fn is_pull(address: &str) -> bool {
    let number = ["/pull/", "/merge_requests/"].iter().find_map(|it| address.split_once(it));
    number.is_some_and(|it| !it.1.is_empty() && it.1.bytes().all(|it| it.is_ascii_digit()))
}

/// A command without what stands before it.
fn words(command: &str) -> Vec<&str> {
    let sets = |it: &str| {
        let name = it.split_once('=').map(|it| it.0);
        name.is_some_and(|it| !it.is_empty() && it.bytes().all(|it| it.is_ascii_alphanumeric() || it == b'_'))
    };
    let words = command.split_whitespace().skip_while(|it| sets(it) || BEFORE.contains(it));
    words.map(|it| it.strip_suffix(".exe").unwrap_or(it)).collect()
}

/// Without the texts of several lines that a shell is given: `<<EOF` up to `EOF`, and `@'` up to `'@` in PowerShell.
pub fn without_texts(script: &str) -> String {
    let lines: Vec<&str> = script.lines().collect();
    let (mut kept, mut at) = (Vec::new(), 0);
    while let Some(line) = lines.get(at) {
        kept.push(*line);
        at += 1;
        let Some(end) = end_of_text(line) else { continue };
        let quoted = end.ends_with('@');
        let ends = |it: &&str| if quoted { it.trim_start().starts_with(&end) } else { it.trim() == end };
        let Some(last) = lines[at..].iter().position(ends) else { continue };
        at += last + 1;
        if quoted {
            // What stands around a text of PowerShell belongs to the command.
            kept.pop();
            kept.extend([line.trim_end().trim_end_matches(['@', '\'', '"']), "_"]);
            kept.push(lines[at - 1].trim_start().trim_start_matches(&end));
        }
    }
    kept.join("\n")
}

/// How the text ends that begins after this line.
fn end_of_text(line: &str) -> Option<String> {
    let trimmed = line.trim_end();
    for quote in ['\'', '"'] {
        if trimmed.ends_with(&format!("@{quote}")) {
            return Some(format!("{quote}@"));
        }
    }
    let (before, rest) = line.split_once("<<")?;
    if before.ends_with('<') || rest.starts_with('<') {
        return None;
    }
    let rest = rest.trim_start_matches('-').trim_start().trim_start_matches(['\'', '"', '\\']);
    let name: String = rest.chars().take_while(|it| it.is_alphanumeric() || *it == '_').collect();
    (!name.is_empty()).then_some(name)
}

/// Without what is quoted. That is not run, except for a script that is given to a shell as a whole.
fn code(script: &str) -> String {
    let mut said = String::new();
    let mut letters = script.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => {
                // A line that goes on in the next one.
                if letters.next().is_some_and(|it| it != '\n') {
                    said.push('_');
                }
            }
            '\'' => {
                letters.by_ref().find(|it| *it == '\'');
                said.push('_');
            }
            '"' => {
                while let Some(it) = letters.next() {
                    match it {
                        '\\' => drop(letters.next()),
                        '"' => break,
                        _ => {}
                    }
                }
                said.push('_');
            }
            _ => said.push(letter),
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(command: &str, output: &str) -> Vec<String> {
        addresses(&Tool {
            call: "1".into(),
            name: "Bash".into(),
            class: ToolClass::Command,
            title: String::new(),
            input: serde_json::json!({ "command": command }),
            output: output.into(),
            diff: None,
            state: ToolState::Done,
            parent: None,
            images: Vec::new(),
        })
    }

    const SEVEN: &str = "https://github.com/o/r/pull/7";
    const EIGHT: &str = "https://github.com/o/r/pull/8";

    #[test]
    fn what_a_command_opened_is_found() {
        let pushed = format!(
            "remote: Create a pull request:\nremote:   https://github.com/o/r/pull/new/it\n{SEVEN}\n"
        );
        for command in [
            "gh pr create --fill",
            "git push -q && GH_PAGER= gh pr create --title \"Don't; stop\" --body-file it.md | tail -1",
            "cd /srv/it; url=$(gh pr create --fill); echo $url",
            "if true; then gh.exe pr create \\\n  --fill; fi",
            "gh pr create --title It --body \"$(cat <<'EOF'\nIt doesn't \"stop\"; gh pr list\nEOF\n)\"",
            "cat > it.md <<E\nIt doesn't\nE\ngh pr create --body-file it.md",
            "$body = @'\nIt doesn't\n'@\ngh pr create --body $body",
        ] {
            assert_eq!(opened(command, &pushed), [SEVEN], "{command}");
        }
        let two = format!("{SEVEN}\n{EIGHT}\n");
        assert_eq!(opened("gh pr create -H a; gh pr create -H b", &two), [SEVEN, EIGHT]);
        let merge = "https://git.example.org/tools/crane/-/merge_requests/5";
        assert_eq!(opened("glab mr create --fill", merge), [merge]);
    }

    #[test]
    fn what_a_command_only_names_is_not_taken() {
        let none: [String; 0] = [];
        for command in [
            "gh pr view 7 --json url -q .url",
            "echo \"gh pr create\"",
            "echo 'gh pr create'; cat links.txt",
            "cat <<EOF\ngh pr create\nEOF",
            "gh pr list; gh pr create --fill",
            "gh pr create --fill; echo https://github.com/o/r/pull/7",
        ] {
            assert_eq!(opened(command, SEVEN), none, "{command}");
        }
        assert_eq!(
            opened("gh pr create --fill", &format!("{SEVEN}\n{EIGHT}")),
            none,
            "one of them is not new"
        );
        assert_eq!(opened("gh pr create --fill", &format!("see {SEVEN}")), none);
        assert_eq!(opened("gh pr create --fill", "https://github.com/o/r/pull/new/it"), none);
    }
}
