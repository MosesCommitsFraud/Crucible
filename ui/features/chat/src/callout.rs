//! Quotations that say what they are for, as GitHub writes them (`> [!NOTE]`), and what Claude sets apart as an
//! insight. After DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::Look;
use crucible_theme::{font, icons};
use rune::{Color, El, Icon, col, icon, row, text};

/// What the code of one is said to be written in. The name of its kind follows.
pub(crate) const CALLOUT: &str = "callout-";
const INSIGHT: &str = "insight";
const KINDS: [&str; 5] = ["note", "tip", "important", "warning", "caution"];

/// The kind that a line begins.
pub(crate) fn begins(line: &str) -> Option<&'static str> {
    let words = unquoted(line)?.trim_end();
    let named = words.strip_prefix("[!")?.strip_suffix(']')?;
    KINDS.into_iter().find(|it| it.eq_ignore_ascii_case(named))
}

/// Whether a line below belongs to it. A paragraph goes on also without the sign.
pub(crate) fn goes_on(above: &str, line: &str) -> bool {
    unquoted(line).is_some()
        || unquoted(above).is_none_or(|it| !it.trim().is_empty())
            && begins(above).is_none()
            && line.starts_with(char::is_alphanumeric)
            && !line.starts_with(|it: char| it.is_ascii_digit())
}

pub(crate) fn begins_insight(line: &str) -> bool {
    let words = bare(line);
    words.strip_prefix("★ Insight").is_some_and(|it| it.starts_with([' ', '\t']) && is_rule(it.trim()))
}

pub(crate) fn ends_insight(line: &str) -> bool {
    is_rule(bare(line))
}

/// Claude writes both lines as code.
fn bare(line: &str) -> &str {
    let line = line.trim_end();
    let line = line.strip_prefix('`').and_then(|it| it.strip_suffix('`')).unwrap_or(line);
    line.trim_end()
}

fn is_rule(words: &str) -> bool {
    words.chars().count() >= 3 && words.chars().all(|it| it == '─')
}

/// The way it is named to the code block that stands for it.
pub(crate) fn named(kind: Option<&str>) -> String {
    format!("{CALLOUT}{}", kind.unwrap_or(INSIGHT))
}

/// What is written in it, without the line that names it and the signs of a quotation.
pub(crate) fn inside(kind: &str, source: &str) -> String {
    let lines = source.lines().skip(1);
    if kind != INSIGHT {
        let lines: Vec<_> = lines.map(|it| unquoted(it).unwrap_or(it)).collect();
        return lines.join("\n");
    }
    let lines: Vec<_> = lines.take_while(|it| !ends_insight(it)).collect();
    lines.join("\n")
}

fn unquoted(line: &str) -> Option<&str> {
    let bare = line.trim_start_matches(' ');
    let inner = bare.strip_prefix('>').filter(|_| line.len() - bare.len() < 4)?;
    Some(inner.strip_prefix(' ').unwrap_or(inner))
}

pub(crate) fn view(look: &Look, kind: &str, index: usize, said: El) -> El {
    let (t, texts, dark) = (&look.theme.t, look.texts, look.theme.dark);
    let pick = |edge: u32, in_dark: u32, in_light: u32| {
        (Color::srgb(edge).alpha(0.7), Color::srgb(if dark { in_dark } else { in_light }))
    };
    let (glyph, name, (edge, ink)): (&'static Icon, _, _) = match kind {
        "note" => (&icons::INFO, texts.callout_note, pick(0x2b7fff, 0x51a2ff, 0x155dfc)),
        "tip" => (&icons::LIGHTBULB, texts.callout_tip, pick(0x00bc7d, 0x00d492, 0x009966)),
        "important" => {
            (&icons::MESSAGE_SQUARE_WARNING, texts.callout_important, pick(0xad46ff, 0xc27aff, 0x9810fa))
        }
        "warning" => (&icons::TRIANGLE_ALERT, texts.callout_warning, pick(0xfe9a00, 0xfe9a00, 0xe17100)),
        "caution" => (&icons::OCTAGON_ALERT, texts.callout_caution, pick(0xfb2c36, 0xff6467, 0xe7000b)),
        _ => (&icons::STAR, texts.callout_insight, (t.info, t.info)),
    };
    let head = row()
        .key("name")
        .gap(6.0)
        .center_y()
        .child(icon(glyph, 14.0).color(ink).a11y_hidden())
        .child(text(name).font(font::UI_MEDIUM).color(ink));
    row()
        .key(format!("callout-{index}"))
        .w_full()
        .role("note")
        .label(name)
        .child(row().key("edge").w(2.0).h_full().fill(edge))
        .child(col().key("said").grow(1.0).min_w(0.0).pl(12.0).gap(4.0).child(head).child(said))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_what_kind_it_begins() {
        assert_eq!(begins("> [!NOTE]"), Some("note"));
        assert_eq!(begins(">[!tip] "), Some("tip"));
        for other in ["> [!NOTE] more", "[!NOTE]", "> [!OTHER]", "> note", "    > [!NOTE]"] {
            assert_eq!(begins(other), None, "{other}");
        }
        assert!(begins_insight("★ Insight ─────────"));
        assert!(begins_insight("`★ Insight ─────────`") && ends_insight("`──────`"));
        assert!(!begins_insight("★ Insight") && !ends_insight("---"));
    }

    #[test]
    fn only_what_is_said_is_left_inside() {
        assert_eq!(inside("note", "> [!NOTE]\n> One\nlazy\n>\n> - two"), "One\nlazy\n\n- two");
        assert_eq!(inside(INSIGHT, "★ Insight ─────\nOne\n\n- two\n─────"), "One\n\n- two");
    }
}
