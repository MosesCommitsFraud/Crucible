//! The browser tools, as an agent sees them.

use crucible_proto::OwnTool;
use serde_json::{Value, json};

pub const OPEN: &str = "browser_open";
pub const TABS: &str = "browser_tabs";
pub const READ: &str = "browser_read";
pub const CLICK: &str = "browser_click";
pub const TYPE: &str = "browser_type";
pub const WAIT: &str = "browser_wait";
pub const SCRIPT: &str = "browser_script";
pub const SHOT: &str = "browser_screenshot";
pub const CONSOLE: &str = "browser_console";

pub const GO: &str = "browser_go";
pub const ACT: &str = "browser_act";
pub const DIALOG: &str = "browser_dialog";
pub const VIEW: &str = "browser_view";
pub const CLOSE: &str = "browser_close";
pub const FILM: &str = "browser_record_start";
pub const FILMED: &str = "browser_record_stop";

pub const ALL: [&str; 16] =
    [OPEN, GO, TABS, CLOSE, READ, CLICK, TYPE, ACT, DIALOG, WAIT, SCRIPT, SHOT, FILM, FILMED, VIEW, CONSOLE];

/// The tools, as the agent sees them.
pub fn tools() -> Vec<OwnTool> {
    let tab = json!({ "type": "string", "description": "The tab's id; the one used last if left out" });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| OwnTool {
        name: name.into(),
        description: description.into(),
        schema: json!({ "type": "object", "properties": properties, "required": required }),
    };
    vec![
        tool(
            OPEN,
            "Open an address in a new tab of this project's browser, which runs on the computer this thread works \
             on, so localhost is yours. The user sees the tab beside the chat. Waits until it has loaded.",
            json!({
                "url": { "type": "string", "description": "Such as localhost:3000 or https://example.com" },
                "background": { "type": "boolean", "description": "Do not show it to the user now" },
            }),
            &["url"],
        ),
        tool(
            GO,
            "Go to an address in a tab that is open, or back, forward, or load it again. Give either url or to.",
            json!({
                "url": { "type": "string" },
                "to": { "type": "string", "enum": ["back", "forward", "reload"] },
                "tab": tab,
            }),
            &[],
        ),
        tool(TABS, "List the tabs of this project's browser.", json!({}), &[]),
        tool(CLOSE, "Close a tab.", json!({ "tab": tab }), &["tab"]),
        tool(
            READ,
            "Read a tab: its title, address, text, and the elements that can be clicked or typed into, each \
             with a number. Read again after the page changed: the numbers are only good until then.",
            json!({ "tab": tab }),
            &[],
        ),
        tool(
            CLICK,
            "Click an element of a tab by its number from browser_read, as the user would with the mouse.",
            json!({ "element": { "type": "integer" }, "tab": tab }),
            &["element"],
        ),
        tool(
            TYPE,
            "Type text into a tab, into the element of that number from browser_read if given, else where the \
             keyboard is. With enter, press Enter after it.",
            json!({ "text": { "type": "string" }, "element": { "type": "integer" }, "enter": { "type": "boolean" }, "tab": tab }),
            &["text"],
        ),
        tool(
            ACT,
            "Do something else in a tab. Elements are numbers from browser_read. hover: element, shows menus and \
             tooltips. press: one key such as Enter, Escape, ArrowDown or a, with modifiers, to what has the \
             keyboard. scroll: by down and right in points, negative the other way, the page or the element. \
             select: values of a native select, by value or label. drag: element onto onto. upload: absolute \
             paths into a file input.",
            json!({
                "do": { "type": "string", "enum": ["hover", "press", "scroll", "select", "drag", "upload"] },
                "element": { "type": "integer" },
                "key": { "type": "string" },
                "modifiers": {
                    "type": "array",
                    "items": { "type": "string", "enum": ["alt", "ctrl", "meta", "shift"] },
                },
                "down": { "type": "number" },
                "right": { "type": "number" },
                "values": { "type": "array", "items": { "type": "string" } },
                "onto": { "type": "integer" },
                "paths": { "type": "array", "items": { "type": "string" } },
                "tab": tab,
            }),
            &["do"],
        ),
        tool(
            DIALOG,
            "Answer the dialog a page shows: an alert, a confirm, a prompt, or whether to leave. Nothing else goes \
             on in the tab before. A sign-in is only the user's to answer.",
            json!({
                "accept": { "type": "boolean" },
                "text": { "type": "string", "description": "For a prompt" },
                "tab": tab,
            }),
            &["accept"],
        ),
        tool(
            WAIT,
            "Wait until a tab has loaded and, if given, shows the text. At most 30 seconds.",
            json!({ "text": { "type": "string" }, "seconds": { "type": "integer" }, "tab": tab }),
            &[],
        ),
        tool(
            SCRIPT,
            "Run JavaScript in a tab and get its value as JSON. A promise is waited for.",
            json!({ "script": { "type": "string" }, "tab": tab }),
            &["script"],
        ),
        tool(
            SHOT,
            "Take a picture of what a tab shows. Gives the path of a PNG file to look at.",
            json!({ "tab": tab }),
            &[],
        ),
        tool(FILM, "Start recording a video of a tab, with where you point.", json!({ "tab": tab }), &[]),
        tool(
            FILMED,
            "End the recording of a tab. Gives the path of the video, which has at most 50 MiB.",
            json!({ "tab": tab }),
            &[],
        ),
        tool(
            VIEW,
            "Give a tab a size in points and light or dark colors, also where the user sees it. Leave out \
             what stays.",
            json!({
                "width": { "type": "integer" },
                "height": { "type": "integer" },
                "fill": { "type": "boolean", "description": "As large as its place" },
                "colors": { "type": "string", "enum": ["light", "dark", "system"] },
                "tab": tab,
            }),
            &[],
        ),
        tool(
            CONSOLE,
            "What a tab's page wrote to its console since it loaded: warnings, errors, uncaught exceptions \
             and requests that failed. Plain logs only where the browser kept them.",
            json!({
                "errors": { "type": "boolean", "description": "Only warnings and errors" },
                "tab": tab,
            }),
            &[],
        ),
    ]
}
