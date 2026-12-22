use super::*;

/// What DevBench makes of the same colours: a file, and below it the theme in the order of the roles.
const EXPECTED: &str = include_str!("expected.txt");

type Case = (Option<bool>, Vec<(&'static str, &'static str)>, bool, Vec<&'static str>);

fn appearance(name: &str) -> Option<bool> {
    match name {
        "dark" | "hc-black" => Some(true),
        "light" | "hc-light" => Some(false),
        _ => None,
    }
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    for line in EXPECTED.lines() {
        let (first, rest) = line.split_once(' ').expect("two words");
        match (first, cases.last_mut()) {
            ("file", _) => cases.push((appearance(rest), Vec::new(), false, Vec::new())),
            ("gives", Some(case)) => case.2 = rest == "dark",
            (_, Some(case)) if rest.starts_with("color(") || rest.starts_with('#') => {
                case.1.push((first, rest))
            }
            (_, Some(case)) => case.3.extend(line.split(' ')),
            _ => unreachable!("a file comes first"),
        }
    }
    cases
}

fn theme(dark: Option<bool>, colors: &[(&str, &str)]) -> Option<(bool, Colors)> {
    let named = |name: &str| colors.iter().find(|it| it.0 == name).and_then(|it| vscode_tone(it.1));
    Colors::of_vscode(dark, named)
}

#[test]
fn a_theme_of_vscode_becomes_what_it_becomes_elsewhere() {
    let cases = cases();
    assert_eq!(cases.len(), 9);
    for (asked, colors, dark, want) in cases {
        let (is_dark, made) = theme(asked, &colors).expect("a ground");
        assert_eq!((is_dark, want.len()), (dark, Role::COUNT), "{colors:?}");
        for ((role, got), want) in made.iter().zip(want) {
            let want = vscode_tone(want).expect("a colour");
            let off = got.rgb.bytes().iter().zip(want.rgb.bytes()).all(|(a, b)| a.abs_diff(b) <= 1);
            assert!(off && got.alpha == want.alpha, "{role:?} of {colors:?}: {got} instead of {want}");
        }
    }
}

#[test]
fn a_file_without_a_ground_is_no_theme() {
    assert_eq!(theme(Some(true), &[("editor.foreground", "#ffffff")]), None);
    assert_eq!(theme(None, &[("editor.background", "red")]), None);
}

#[test]
fn a_colour_is_read_with_and_without_its_sign() {
    for (code, want) in [
        ("1f1F1f", Some("#1f1f1f")),
        ("#abc8", Some("#aabbcc88")),
        ("color(srgb 0.2 0.4 0.6)", Some("#336699")),
        ("red", None),
        ("rgb(1 2 3)", None),
        ("", None),
    ] {
        assert_eq!(vscode_tone(code).map(|it| it.to_string()).as_deref(), want, "{code}");
    }
}
