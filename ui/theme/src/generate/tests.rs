use super::*;

/// What DevBench makes of the same colours: whole themes in the order of the roles, and what one change changes.
const EXPECTED: &str = include_str!("expected.txt");

fn tone(code: &str) -> Tone {
    code.parse().unwrap_or_else(|error| panic!("{error}"))
}

/// The two are rounded at different places, so one step of a channel may be missing.
fn near(got: Tone, want: Tone) -> bool {
    let off = got.rgb.bytes().iter().zip(want.rgb.bytes()).all(|(a, b)| a.abs_diff(b) <= 1);
    off && got.alpha.abs_diff(want.alpha) <= 1
}

/// Each with its head and the words of the lines below it.
fn cases(kind: &str) -> Vec<(Vec<&'static str>, Vec<&'static str>)> {
    let mut cases: Vec<(Vec<&str>, Vec<&str>)> = Vec::new();
    for line in EXPECTED.lines() {
        let words = line.split(' ');
        if line.starts_with("vivid ") || line.starts_with("family ") {
            cases.push((words.collect(), Vec::new()));
        } else if let Some((_, below)) = cases.last_mut() {
            below.extend(words);
        }
    }
    cases.retain(|(head, _)| head[0] == kind);
    cases
}

#[test]
fn two_colours_make_the_theme_they_make_in_the_reference() {
    let cases = cases("vivid");
    assert_eq!(cases.len(), 8);
    for (head, want) in cases {
        let made = Colors::vivid(head[1] == "dark", tone(head[2]).rgb, tone(head[3]).rgb);
        assert_eq!(want.len(), Role::COUNT);
        for ((role, got), want) in made.iter().zip(want) {
            let want = tone(&format!("#{want}"));
            assert!(near(got, want), "{head:?} {role:?}: {got} instead of {want}");
        }
    }
}

#[test]
fn a_change_takes_its_family_along() {
    let base = |dark: bool| {
        let (canvas, accent) = if dark { ("#101418", "#3b82f6") } else { ("#f3efe6", "#0f766e") };
        Colors::vivid(dark, tone(canvas).rgb, tone(accent).rgb)
    };
    let cases = cases("family");
    assert_eq!(cases.len(), 40);
    for (head, want) in cases {
        let before = base(head[1] == "dark");
        let role = Role::by_name(head[2]).expect("a role");
        let mut wanted = before;
        for change in want {
            let (role, code) = change.split_once('=').expect("a change");
            wanted.set(Role::by_name(role).expect("a role"), tone(&format!("#{code}")));
        }
        for ((role, got), (_, want)) in before.with_family(role, tone(head[3])).iter().zip(wanted.iter()) {
            assert!(near(got, want), "{head:?} {role:?}: {got} instead of {want}");
        }
    }
}

#[test]
fn what_is_written_in_a_made_theme_can_be_read() {
    let canvases = [0x000000, 0x101418, 0x2b1d2f, 0xf3efe6, 0xffffff];
    let accents = [0x808080, 0x3b82f6, 0xe11d48, 0xffd400, 0x00ff88, 0x6d28d9];
    for (canvas, accent) in canvases.into_iter().flat_map(|it| accents.map(|accent| (rgb(it), rgb(accent)))) {
        let made = Colors::vivid(Srgb::from(canvas).dark(), canvas, accent);
        let pairs = [
            (Role::Text, Role::Canvas),
            (Role::TextMuted, Role::Canvas),
            (Role::MutedForeground, Role::Muted),
            (Role::AccentSurfaceForeground, Role::AccentSurface),
            (Role::MessageForeground, Role::MessageSurface),
            (Role::MessageActionForeground, Role::MessageAction),
            (Role::ErrorForeground, Role::ErrorSurface),
            (Role::WarningForeground, Role::WarningSurface),
            (Role::SidebarForeground, Role::Sidebar),
            (Role::SidebarMutedForeground, Role::Sidebar),
            (Role::TerminalForeground, Role::TerminalBackground),
        ];
        for (ink, ground) in pairs {
            let reads = Srgb::from(made.get(ink).rgb).contrast(made.get(ground).rgb.into());
            assert!(reads >= 4.5, "{canvas} {accent} {ink:?}: {reads}");
        }
    }
}

#[test]
fn a_family_is_what_changes_with_its_first() {
    let family = |it: Role| it.family().collect::<Vec<_>>();
    assert_eq!(family(Role::Border), [Role::ToolbarBorder, Role::Border, Role::SidebarBorder]);
    assert_eq!(family(Role::TextMuted), [Role::TextMuted]);
    assert!(family(Role::Warning).contains(&Role::WarningSurface));
}
