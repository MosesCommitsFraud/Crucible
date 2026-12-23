//! The icons that Crucible draws itself, one file each in `assets/icons`: round lines as wide as those of
//! [`crate::lucide`], and mostly one filled part that says what it is about. They are read at 12 to 16 points, so they
//! have few parts.

use rune::Icon;

macro_rules! own {
    ($($(#[$said:meta])* $name:ident $id:literal;)*) => {$(
        $(#[$said])*
        pub static $name: Icon = Icon {
            name: concat!("own-", $id),
            view: 24.0,
            body: inside(include_str!(concat!("../assets/icons/", $id, ".svg"))),
        };
    )*};
}

/// What a file draws, without the `<svg>` around it.
const fn inside(file: &'static str) -> &'static str {
    let bytes = file.as_bytes();
    let (mut from, mut to) = (0, bytes.len());
    while bytes[from] != b'>' {
        from += 1;
    }
    while bytes[to - 1] != b'<' {
        to -= 1;
    }
    file.split_at(to - 1).0.split_at(from + 1).1
}

own! {
    /// An agent: a small being of embers.
    AGENT "agent";
    /// It sleeps until its limit starts over.
    AGENT_RESTS "agent-rests";
    /// It looks at its work.
    AGENT_WORKS "agent-works";
    /// It looks at the user.
    AGENT_ASKS "agent-asks";
    AGENT_DONE "agent-done";
    AGENT_FAILED "agent-failed";
    FILE_ADDED "file-added";
    FILE_MODIFIED "file-modified";
    FILE_MOVED "file-moved";
    FILE_DELETED "file-deleted";
    /// Three of one gauge, so that only the needle moves.
    GAUGE_SLOW "gauge-slow";
    GAUGE "gauge";
    GAUGE_FAST "gauge-fast";
    /// On into another computer.
    HAND_OVER "hand-over";
    /// A chip with few legs, so that it is still one at 12 points.
    CHIP "chip";
    LOCAL_SERVERS "local-servers";
    /// Through a port.
    PORT "port";
    /// Turns while something loads.
    SPINNER "spinner";
    THEME_EXPORT "theme-export";
    UPDATE "update";
    USAGE "usage";
}
