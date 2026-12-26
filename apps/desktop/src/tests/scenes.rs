//! What has to be true in every scene there is. These take about as long as all other tests of the window together, so
//! CI runs them in a job of their own, by the name of this module.

use super::*;

/// Every scene in the smallest window, which follows the size of the text, so the same room is there at each.
fn every_scene_fits(size: u16, language: Language) {
    for (name, prepare) in demo::SCENES {
        let smallest = Settings { size, ..Settings::default() }.smallest();
        let mut rt = window().headless_runtime(smallest, Env::new(true, 1.0));
        prepare(&mut rt.state);
        rt.state.settings.size = size;
        rt.state.settings.language = language;
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(1.0);
        let elements = rt.elements();
        let wide = crate::settings::SMALLEST.0 + 0.5;
        for key in ["/composer-field", "/controls/send", "/controls/stop", "/yes", "/trust-yes"] {
            for element in elements.iter().filter(|it| it.path.ends_with(key)) {
                let [x, y, width, height] = element.rect;
                // The page of a new thread scrolls.
                let low = y + height > 480.5 && !element.path.contains("/hero/");
                assert!(
                    x >= 0.0 && y >= 0.0 && x + width <= wide && !low,
                    "{name} at {size} % in {language:?}: {key} reaches out of the window: {:?}",
                    element.rect
                );
            }
        }
        // Nothing to press lies beside the window, but for what scrolls sideways: code, the tabs beside the
        // chat, and what goes along with a message.
        let scrolls = |path: &str| {
            path.contains("/scroll-x/")
                || path.contains("/beside/tabs/list/")
                || path.contains("/foot/chips/")
        };
        for element in elements.iter().filter(|it| it.focusable && !it.inert && it.opacity > 0.0) {
            let [x, _, width, _] = element.rect;
            assert!(
                (x >= -0.5 && x + width <= wide) || scrolls(&element.path),
                "{name} at {size} % in {language:?}: {} reaches out of the window: {:?}",
                element.path,
                element.rect
            );
        }
    }
}

// Words are longer in one language here and in the other one there. Each is a test of its own, so that they run side by
// side: together they take longer than all others.
#[test]
fn every_scene_fits_the_smallest_window_with_small_text_in_german() {
    every_scene_fits(90, Language::German);
}

#[test]
fn every_scene_fits_the_smallest_window_with_small_text_in_english() {
    every_scene_fits(90, Language::English);
}

#[test]
fn every_scene_fits_the_smallest_window_in_german() {
    every_scene_fits(100, Language::German);
}

#[test]
fn every_scene_fits_the_smallest_window_in_english() {
    every_scene_fits(100, Language::English);
}

#[test]
fn every_scene_fits_the_smallest_window_with_large_text_in_german() {
    every_scene_fits(125, Language::German);
}

#[test]
fn every_scene_fits_the_smallest_window_with_large_text_in_english() {
    every_scene_fits(125, Language::English);
}

#[test]
fn whatever_takes_the_keyboard_has_a_name_in_every_scene() {
    for (name, prepare) in demo::SCENES {
        let mut rt = window().headless_runtime((1280.0, 820.0), Env::new(true, 1.0));
        prepare(&mut rt.state);
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(1.0);
        // A screen reader says the name. Without one it says only "button". The name of a secret field is
        // kept from tests.
        for element in rt.elements().iter().filter(|it| it.focusable && !it.inert) {
            let named = element.accessible_name.as_deref().is_some_and(|it| !it.trim().is_empty());
            let secret = [
                "/value/field/",
                "password/",
                "generator-key/",
                "/token/value/",
                "/mcp-client-secret/",
                "/new-key-value/",
                "/secret-field-",
                "quota-token/",
            ]
            .iter()
            .any(|it| element.path.contains(it));
            assert!(named || secret, "{name}: {} ({}) has no name", element.path, element.role);
        }
    }
}

#[test]
fn text_that_goes_on_in_new_lines_is_not_cut_off_at_an_edge() {
    let mut cut = Vec::new();
    let (wide, _) = crate::settings::SMALLEST;
    // In the language with the longer words, and in every scene there is.
    for (name, _) in demo::SCENES {
        let mut window = Window::sized(crate::settings::SMALLEST, |app| {
            *app = scene(name);
            app.settings.language = crate::settings::Language::German;
        });
        for _ in 0..6 {
            window.frame();
        }
        // Laid out wider than what is to be seen of it, or past the edge of the window: it had no width to break at.
        let wider = |it: &&ElementInfo| {
            it.wrap
                && it.visible[2] > 0.5
                && (it.visible[2] < it.rect[2] - 1.0 || it.rect[0] + it.rect[2] > wide + 1.0)
        };
        for it in
            window.rt.elements().iter().filter(|it| it.opacity > 0.01 && it.visible[3] > 0.5).filter(wider)
        {
            cut.push(format!("{name}: {:?}", it.text.as_deref().unwrap_or_default()));
        }
    }
    assert!(cut.is_empty(), "{cut:#?}");
}

#[test]
fn everything_to_press_has_a_name_to_read_out() {
    use rune::A11yAuditRule::{FocusRoleMismatch, LabelInNameMismatch, SmallTarget};
    // What is left: a control or a picture without a name, and two beside each other with the same one.
    let rules = rune::A11yAuditOptions::new()
        .disable(FocusRoleMismatch)
        .disable(LabelInNameMismatch)
        .disable(SmallTarget);
    let mut found = Vec::new();
    for (name, _) in demo::SCENES {
        let mut window = Window::new(|app| *app = scene(name));
        for _ in 0..6 {
            window.frame();
        }
        for it in window.rt.a11y_audit_with(&rules) {
            found.push(format!("{name}: {} {} {}", it.role, it.key.as_deref().unwrap_or("-"), it.detail));
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn what_is_pressed_is_large_enough_to_hit() {
    let mut found = std::collections::BTreeSet::new();
    for (name, _) in demo::SCENES {
        let mut window = Window::new(|app| *app = scene(name));
        for _ in 0..6 {
            window.frame();
        }
        let shown =
            |it: &&rune::ElementInfo| it.visible[2] > 0.5 && it.visible[3] > 0.5 && !it.disabled && !it.inert;
        for it in window.rt.elements().iter().filter(shown) {
            let pressed =
                matches!(it.role, "button" | "link" | "tab" | "checkbox" | "switch" | "menuitem" | "radio");
            // A line of code is lower than a target, and what stands in one is as high as the line.
            let in_code = it.path.contains("/rows/") || it.path.contains("/line/gutter/");
            // A link among words is as high as their line.
            let in_words = it.role == "link" && (it.path.contains("/md-") || it.path.contains("/why#link-"));
            // So is the box of a task, and its whole line ticks it.
            let in_words = in_words || it.path.contains("/md-") && it.path.ends_with("/control");
            // The kit draws the button that closes a dialog, alone in its corner.
            let of_kit = it.path.ends_with("-dialog/header/close");
            // In a small window the marks have only what is beside the conversation.
            let marks = it.path.ends_with("/rail/turns");
            let [_, _, wide, high] = it.rect;
            let least = size::TARGET - 0.5;
            // The grip of a block has the edge of its card, where the line beside it is pressed as well.
            let grip = it.path.contains("/info/") && it.path.contains("/move-");
            // The signs beside a switch are as small as those beside a name.
            let signs = it.path.contains("/used/signs/");
            // Alone beside the name of a large image.
            let caption = it.path.contains("/enlarged-dialog/") && it.path.contains("/caption/");
            let of_others = in_code || in_words || of_kit || marks || grip || signs || caption;
            if pressed && !of_others && (wide < least || high < least) {
                let end: Vec<_> = it.path.rsplit('/').take(2).collect();
                found.insert(format!("{name}: {} {wide:.0}x{high:.0} {}", it.role, end.join(" in ")));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn everything_to_press_is_big_enough_to_hit() {
    use rune::A11yAuditRule::SmallTarget;
    // In a line of code a button is as high as the line: its neighbours are lines, not other buttons (WCAG 2.5.8).
    // What opens the lines left out between two changes is half as high as their row, and the row does it, too.
    // The one that puts a setting back has as much room around it, and so has the one that says where it comes from. A text field is hit over the whole field, the audit measures only its line. The strip of the hue comes
    // from the kit at a fixed height, and the marks beside a conversation have only what is free there. The parts of a time stand in one field, and only some languages have the last.
    let time = ["snooze-time-hour", "snooze-time-minute", "snooze-time-period"];
    // What is done with a model stands in its line, up to four signs beside each other, and the lines are higher.
    let models = ["model-up", "model-down", "model-edit", "model-remove"];
    // Alone beside the name of a large image, and the lower edge of an output, which the keyboard moves as well.
    let captions = ["draw-on-it", "add-it", "height"];
    let spared =
        [&["comment", "way-0", "way-1", "hue", "reset", "turns", "used-1"][..], &time, &models, &captions]
            .concat();
    let mut found = Vec::new();
    // The gallery also shows the smallest size there is, which only stands where nothing else is near.
    for (name, _) in demo::SCENES.iter().filter(|it| it.0 != "gallery") {
        let mut window = Window::new(|app| *app = scene(name));
        for _ in 0..6 {
            window.frame();
        }
        let small = window.rt.a11y_audit_with(&rune::A11yAuditOptions::new()).into_iter();
        for it in small.filter(|it| {
            let field = ["input", "combo-box", "spin-button"].iter().any(|role| it.role.contains(role));
            it.rule == SmallTarget && !field
        }) {
            let key = it.key.as_deref().unwrap_or("-");
            // The whole line of a task ticks its box, and is as high as its words.
            let number = key.strip_prefix('i').is_some_and(|it| it.parse::<usize>().is_ok());
            if it.role == "check-box" && key == "control" || it.role == "list-item" && number {
                continue;
            }
            // The grip of a block has only the edge of its card, and the keyboard moves the block as well.
            if !spared.contains(&key) && !key.starts_with("origin-") && !key.starts_with("move-") {
                found.push(format!("{name}: {} {key} {}", it.role, it.detail));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}
