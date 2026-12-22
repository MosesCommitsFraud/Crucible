//! What a server will say about a commit or a push, told before it happens.

use crucible_kit::{Look, Texts};
use crucible_proto::{LargeFile, Outgoing};
use crucible_theme::font;
use rune::{Color, El, text};

/// How many files are named.
const SHOWN: usize = 3;

fn note(key: &str, said: String, color: Color) -> El {
    text(said).key(key.to_owned()).font(font::SMALL).color(color).wrap().w_full()
}

/// What GitHub makes of a push to this branch.
pub fn guarded(found: &Outgoing, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let (said, color) = if found.guarded?.pulls_only {
        (texts.guarded_pulls_only, theme.error)
    } else {
        (texts.guarded_protected, theme.t.muted_foreground)
    };
    Some(note("guarded", said.replacen("{}", found.branch.as_deref()?, 1), color))
}

/// These files with their sizes, after what is said about them.
fn listed(said: &str, files: &[&LargeFile], texts: &Texts) -> String {
    let named = |it: &&LargeFile| format!("{} ({})", it.path, crate::storage::bytes(it.bytes, texts));
    let names: Vec<_> = files.iter().take(SHOWN).map(named).collect();
    let more = files.len().saturating_sub(SHOWN);
    let more = if more > 0 { format!(" +{more}") } else { String::new() };
    format!("{said} {}{more}", names.join(", "))
}

/// The files in commits that are not on the server yet for which GitHub would refuse a push.
pub fn in_commits(found: &Outgoing, texts: &Texts) -> Option<String> {
    let refused: Vec<_> = found.pushed_large.iter().filter(|it| it.refused()).collect();
    (!refused.is_empty()).then(|| listed(texts.large_in_commits, &refused, texts))
}

/// The files that GitHub would refuse or warn about, as far as they go along.
pub fn large(found: &Outgoing, goes: impl Fn(&str) -> bool, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let line = |refused: bool| {
        let files: Vec<_> =
            found.large.iter().filter(|it| it.refused() == refused && goes(&it.path)).collect();
        let (key, said, color) = if refused {
            ("refused", texts.large_refused, theme.error)
        } else {
            ("warned", texts.large_warned, theme.t.muted_foreground)
        };
        (!files.is_empty()).then(|| note(key, listed(said, &files, texts), color))
    };
    [true, false].into_iter().filter_map(line).collect()
}
