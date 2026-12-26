//! What has to be true in every scene there is. Each scene is prepared and drawn once for all that is asked of it, as
//! that is what takes the time, and the scenes are shared out over several tests, so that these run side by side. CI runs
//! them in a job of their own, by the name of this module.

use rune::A11yAuditRule::{FocusRoleMismatch, LabelInNameMismatch, SmallTarget};
use rune::A11yIssue;

use super::*;

const PARTS: usize = 8;

#[test]
fn the_scenes_are_right_1() {
    look_through(0);
}

#[test]
fn the_scenes_are_right_2() {
    look_through(1);
}

#[test]
fn the_scenes_are_right_3() {
    look_through(2);
}

#[test]
fn the_scenes_are_right_4() {
    look_through(3);
}

#[test]
fn the_scenes_are_right_5() {
    look_through(4);
}

#[test]
fn the_scenes_are_right_6() {
    look_through(5);
}

#[test]
fn the_scenes_are_right_7() {
    look_through(6);
}

#[test]
fn the_scenes_are_right_8() {
    look_through(7);
}

/// Every eighth scene, so that the slow ones of one file do not all come together.
fn look_through(part: usize) {
    let mut found = Vec::new();
    for (name, prepare) in demo::SCENES.iter().skip(part).step_by(PARTS) {
        let mut window = Window::new(prepare);
        for _ in 0..6 {
            window.frame();
        }
        named_for_the_keyboard(name, &window, &mut found);
        let audit = window.rt.a11y_audit_with(&rune::A11yAuditOptions::new());
        named_to_read_out(name, &audit, &mut found);
        large_enough_to_hit(name, &window, &mut found);
        // The gallery also shows the smallest size there is, which only stands where nothing else is near.
        if *name != "gallery" {
            room_around(name, &audit, &mut found);
        }
        // The same window for all sizes: what it shows then is what a new one of that size shows.
        let mut window = Window::sized(crate::settings::SMALLEST, prepare);
        // Words are longer in one language here and in the other one there.
        for language in [Language::German, Language::English] {
            // The smallest window follows the size of the text, so the same room is there at each.
            for size in [90, 100, 125] {
                window.rt.update(|app, _| (app.settings.size, app.settings.language) = (size, language));
                window.rt.set_viewport(Settings { size, ..Settings::default() }.smallest(), 1.0);
                window.rt.step_headless(0.0);
                window.rt.settle_all();
                window.rt.step_headless(1.0);
                let at = format!("{name} at {size} % in {language:?}");
                fits(&at, &window, &mut found);
                // In the language with the longer words.
                if (size, language) == (100, Language::German) {
                    not_cut_off(&at, &window, &mut found);
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// Everything to press lies in the window.
fn fits(at: &str, window: &Window, found: &mut Vec<String>) {
    let elements = window.rt.elements();
    let wide = crate::settings::SMALLEST.0 + 0.5;
    for key in ["/composer-field", "/controls/send", "/controls/stop", "/yes", "/trust-yes"] {
        for element in elements.iter().filter(|it| it.path.ends_with(key)) {
            let [x, y, width, height] = element.rect;
            // The page of a new thread scrolls.
            let low = y + height > 480.5 && !element.path.contains("/hero/");
            if x < 0.0 || y < 0.0 || x + width > wide || low {
                found.push(format!("{at}: {key} reaches out of the window: {:?}", element.rect));
            }
        }
    }
    // Nothing to press lies beside the window, but for what scrolls sideways: code, the tabs beside the chat, and
    // what goes along with a message.
    let scrolls = |path: &str| {
        path.contains("/scroll-x/")
            || path.contains("/beside/tabs/open-tabs/")
            || path.contains("/foot/chips/")
    };
    for element in elements.iter().filter(|it| it.focusable && !it.inert && it.opacity > 0.0) {
        let [x, _, width, _] = element.rect;
        if (x < -0.5 || x + width > wide) && !scrolls(&element.path) {
            found.push(format!("{at}: {} reaches out of the window: {:?}", element.path, element.rect));
        }
    }
}

/// Text that goes on in new lines is not cut off at an edge.
fn not_cut_off(at: &str, window: &Window, found: &mut Vec<String>) {
    let (wide, _) = crate::settings::SMALLEST;
    // Laid out wider than what is to be seen of it, or past the edge of the window: it had no width to break at.
    let wider = |it: &&ElementInfo| {
        it.wrap
            && it.visible[2] > 0.5
            && (it.visible[2] < it.rect[2] - 1.0 || it.rect[0] + it.rect[2] > wide + 1.0)
    };
    for it in window.rt.elements().iter().filter(|it| it.opacity > 0.01 && it.visible[3] > 0.5).filter(wider)
    {
        found.push(format!("{at}: cut off: {:?}", it.text.as_deref().unwrap_or_default()));
    }
}

fn named_for_the_keyboard(name: &str, window: &Window, found: &mut Vec<String>) {
    // A screen reader says the name. Without one it says only "button". The name of a secret field is
    // kept from tests.
    for element in window.rt.elements().iter().filter(|it| it.focusable && !it.inert) {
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
        if !named && !secret {
            found.push(format!("{name}: {} ({}) has no name", element.path, element.role));
        }
    }
}

/// What is left of the audit: a control or a picture without a name, and two beside each other with the same one.
fn named_to_read_out(name: &str, audit: &[A11yIssue], found: &mut Vec<String>) {
    let others = [FocusRoleMismatch, LabelInNameMismatch, SmallTarget];
    for it in audit.iter().filter(|it| !others.contains(&it.rule)) {
        found.push(format!("{name}: {} {} {}", it.role, it.key.as_deref().unwrap_or("-"), it.detail));
    }
}

fn large_enough_to_hit(name: &str, window: &Window, found: &mut Vec<String>) {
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
            found.push(format!("{name}: {} {wide:.0}x{high:.0} {}", it.role, end.join(" in ")));
        }
    }
}

/// The same by the rule for screen readers, which counts the room around it as well.
fn room_around(name: &str, audit: &[A11yIssue], found: &mut Vec<String>) {
    // In a line of code a button is as high as the line: its neighbours are lines, not other buttons (WCAG 2.5.8).
    // What opens the lines left out between two changes is half as high as their row, and the row does it, too.
    // The one that puts a setting back has as much room around it, and so has the one that says where it comes from. A text field is hit over the whole field, the audit measures only its line. The strip of the hue comes
    // from the kit at a fixed height, and the marks beside a conversation have only what is free there. The parts of a time stand in one field, and only some languages have the last.
    let time = ["snooze-time-hour", "snooze-time-minute", "snooze-time-period"];
    // What is done with a model stands in its line, up to four signs beside each other, and the lines are higher.
    let models = ["model-up", "model-down", "model-edit", "model-remove"];
    // Alone beside the name of a large image, and the lower edge of an output, which the keyboard moves as well.
    let captions = ["draw-on-it", "add-it", "point-at-it", "height"];
    let spared =
        [&["comment", "way-0", "way-1", "hue", "reset", "turns", "used-1"][..], &time, &models, &captions]
            .concat();
    for it in audit.iter().filter(|it| {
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
