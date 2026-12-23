//! The themes that come with Crucible: one without colour, for light and dark, and those of glass over a picture.

use rune::Color;
use serde::{Deserialize, Serialize};

use crate::palette::Both;
use crate::roles::Colors;
use crate::scene::Picture;
use crate::tokens::Tokens;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Named {
    /// Earlier versions had a grey theme besides.
    #[default]
    #[serde(alias = "monochrome")]
    Crucible,
    Cloudbreaker,
    CloudbreakerBright,
    Alpenglow,
    Ember,
    /// Earlier versions had Orchid and Ocean, in about the same colours but without a picture.
    #[serde(alias = "orchid")]
    Rose,
    Iris,
    Aurora,
    Grove,
    #[serde(alias = "ocean")]
    Carina,
    Andromeda,
    Keyhole,
    Graphite,
}

impl Named {
    pub const ALL: [Self; 13] = [
        Self::Crucible,
        Self::Cloudbreaker,
        Self::CloudbreakerBright,
        Self::Alpenglow,
        Self::Ember,
        Self::Rose,
        Self::Iris,
        Self::Aurora,
        Self::Grove,
        Self::Carina,
        Self::Andromeda,
        Self::Keyhole,
        Self::Graphite,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Crucible => "Crucible",
            Self::Cloudbreaker => "Cloudbreaker Evening",
            Self::CloudbreakerBright => "Cloudbreaker Bright",
            Self::Alpenglow => "Alpenglow",
            Self::Ember => "Ember",
            Self::Rose => "Rose",
            Self::Iris => "Iris",
            Self::Aurora => "Aurora",
            Self::Grove => "Grove",
            Self::Carina => "Carina",
            Self::Andromeda => "Andromeda",
            Self::Keyhole => "Keyhole",
            Self::Graphite => "Graphite",
        }
    }

    /// What it is made of, if it lies over a picture.
    pub(crate) fn glass(self) -> Option<&'static Glass> {
        Some(match self {
            Self::Crucible => return None,
            Self::Cloudbreaker => &CLOUDBREAKER,
            Self::CloudbreakerBright => &CLOUDBREAKER_BRIGHT,
            Self::Alpenglow => &ALPENGLOW,
            Self::Ember => &EMBER,
            Self::Rose => &ROSE,
            Self::Iris => &IRIS,
            Self::Aurora => &AURORA,
            Self::Grove => &GROVE,
            Self::Carina => &CARINA,
            Self::Andromeda => &ANDROMEDA,
            Self::Keyhole => &KEYHOLE,
            Self::Graphite => &GRAPHITE,
        })
    }

    /// The picture behind the window.
    pub fn picture(self) -> Option<&'static Picture> {
        self.glass().map(|it| &it.picture)
    }

    /// Whether it has a version for the dark, or for the light. Those with a picture are only for the dark.
    pub fn has(self, dark: bool) -> bool {
        dark || self.glass().is_none()
    }

    /// Where it has no such version, it is the first theme.
    pub fn colors(self, dark: bool) -> &'static Colors {
        match self.glass() {
            Some(it) if dark => &it.colors,
            _ => CRUCIBLE.of(dark),
        }
    }

    /// The default theme is made of veils, which its opaque colours only come close to.
    pub fn tokens(self, dark: bool) -> Tokens {
        match self.glass() {
            Some(it) if dark => Tokens {
                info: Color::srgb(it.tint.focus),
                info_foreground: Color::srgb(it.tint.info),
                mention: Color::srgb(it.tint.mention),
                ..Tokens::of(&it.colors, dark)
            },
            _ => Tokens::standard(dark),
        }
    }
}

// The values come from T3 Code and DevBench, see THIRD_PARTY_NOTICES.md. They stand in the order of the roles.

static CRUCIBLE: Both<Colors> = Both {
    dark: Colors::opaque([
        0x000000, 0x0a0a0a, 0x0a0a0a, 0xf5f5f5, 0x191919, 0x111111, 0xf5f5f5, 0x141414, 0x111111, 0x111111,
        0x111111, 0xf5f5f5, 0x818181, 0x191919, 0x1e1e1e, 0x346bf1, 0x346bf1, 0xffffff, 0x111111, 0xf5f5f5,
        0x111111, 0x818181, 0x818181, 0x818181, 0x818181, 0xfb414a, 0xff6467, 0x301214, 0xfe9a00, 0xffb900,
        0x312108, 0x346bf1, 0x51a2ff, 0x121b34, 0x141414, 0xf5f5f5, 0x141414, 0xf5f5f5, 0x346bf1, 0xffffff,
        0x3061d9, 0x111111, 0xf5f5f5, 0x8c6c1f, 0xf5f5f5, 0xeea52b, 0x21180a, 0x000000, 0xf1f3f7, 0xa3a3a3,
        0x0a0a0a, 0x131313, 0x1a1b1b, 0x111111, 0x141414, 0x0a0a0a, 0xf5f5f5, 0xb4cbff, 0x343a47, 0x222222,
        0x363636,
    ]),
    light: Colors::opaque([
        0xfcfcfc, 0xfcfcfc, 0xfcfcfc, 0x27272a, 0xe4e4e7, 0xffffff, 0x27272a, 0xf4f4f5, 0xffffff, 0xfcfcfc,
        0xffffff, 0x27272a, 0x71717b, 0xe4e4e7, 0xd4d4d8, 0x1b4ed8, 0x1b4ed8, 0xffffff, 0xfafafa, 0x27272a,
        0xfafafa, 0x71717b, 0x71717b, 0x71717b, 0x71717b, 0xfb2c36, 0xc10007, 0xfcebec, 0xfe9a00, 0xbb4d00,
        0xfcf4e8, 0x1b4ed8, 0x1b4ed8, 0xe0e6f7, 0xf4f4f5, 0x18181b, 0xf4f4f5, 0x27272a, 0x1b4ed8, 0xffffff,
        0x3160db, 0xffffff, 0x27272a, 0xffde8b, 0x21180a, 0xeea52b, 0x21180a, 0xfafafa, 0x27272a, 0x71717b,
        0xf4f4f5, 0xfcfcfc, 0xffffff, 0xffffff, 0xe4e4e7, 0xfcfcfc, 0x27272a, 0x26384e, 0xd0d6dd, 0xd6d6d6,
        0xbdbdbd,
    ]),
};

/// A theme of glass over a picture.
pub(crate) struct Glass {
    pub tint: Tint,
    pub picture: Picture,
    colors: Colors,
}

/// The colours in which such themes differ. All else in them is white, black or says something.
pub(crate) struct Tint {
    /// The glass, and the window itself for whatever has to cover something: almost black.
    pub ground: u32,
    /// Second writing.
    muted: u32,
    /// What is chosen, and the rings around it.
    focus: u32,
    /// The main action, and the same while the pointer is on it. White is written on both.
    pub accent: u32,
    hover: u32,
    /// The two ends of what a strong button goes through. The accent is its middle.
    pub from: u32,
    pub to: u32,
    /// Links and news, from the strongest to the faintest.
    ink: u32,
    mention: u32,
    info: u32,
}

/// The picture of that name with its small version.
macro_rules! picture {
    ($name:literal) => {
        Picture {
            bytes: include_bytes!(concat!("../assets/scenes/", $name, ".png")),
            small: include_bytes!(concat!("../assets/scenes/small/", $name, ".png")),
            wide: 768,
            high: 480,
        }
    };
}

impl Glass {
    /// What Cloudbreaker leaves out is as in the first theme.
    const fn new(picture: Picture, tint: Tint) -> Self {
        /// The last two digits say how much a colour covers.
        const fn part(colour: u32, covers: u32) -> u32 {
            colour << 8 | covers
        }
        const fn whole(colour: u32) -> u32 {
            part(colour, 0xff)
        }
        let Tint { ground, muted, focus, accent, hover, ink, .. } = tint;
        let (ground, muted) = (whole(ground), whole(muted));
        let colors = Colors::veiled([
            ground,
            ground,
            ground,
            0xf5f5f5ff,
            0x00000000,
            0x111111ff,
            0xf5f5f5ff,
            0xffffff0a,
            0x111111ff,
            0x111111ff,
            0x111111ff,
            0xf5f5f5ff,
            muted,
            0xffffff14,
            0xffffff1c,
            whole(focus),
            whole(accent),
            0xffffffff,
            0xffffff08,
            0xf5f5f5ff,
            0xffffff08,
            muted,
            muted,
            muted,
            muted,
            0xd9363fff,
            0xff9ea1ff,
            0xf93e4b29,
            0xfe9a00ff,
            0xffb900ff,
            0xff9b0029,
            whole(accent),
            whole(ink),
            part(accent, 0x29),
            0xffffff0a,
            0xf5f5f5ff,
            0x1e1e1eff,
            0xf5f5f5ff,
            whole(accent),
            0xffffffff,
            whole(hover),
            0x101010ff,
            0xf5f5f5ff,
            0x8c6c1fff,
            0xf5f5f5ff,
            0xeea52bff,
            0x21180aff,
            ground,
            0xf1f3f7ff,
            muted,
            0xffffff08,
            0xf2f2f214,
            0xedf6f61c,
            0xf1f1f112,
            0xffffff00,
            ground,
            0xf5f5f5ff,
            whole(ink),
            part(accent, 0x66),
            0x222222ff,
            0x363636ff,
        ]);
        Self { tint, picture, colors }
    }
}

// The first two are those of Cloudbreaker. The others take their colours from their pictures.

static CLOUDBREAKER: Glass = Glass::new(
    picture!("cloudbreaker"),
    Tint {
        ground: 0x0c0e0f,
        muted: 0xb1b6b8,
        focus: 0x7896a3,
        accent: 0x4e707f,
        hover: 0x3e5966,
        from: 0x1a2a32,
        to: 0x7896a3,
        ink: 0xc3d3da,
        mention: 0xa9cbd9,
        info: 0xd5e2e8,
    },
);

static CLOUDBREAKER_BRIGHT: Glass = Glass::new(
    picture!("cloudbreaker"),
    Tint {
        ground: 0x0c0e0f,
        muted: 0xcbd0d2,
        focus: 0x7896a3,
        accent: 0x4e707f,
        hover: 0x3e5966,
        from: 0x1a2a32,
        to: 0x7896a3,
        ink: 0xc3d3da,
        mention: 0xa9cbd9,
        info: 0xd5e2e8,
    },
);

static ALPENGLOW: Glass = Glass::new(
    picture!("alpenglow"),
    Tint {
        ground: 0x110d0f,
        muted: 0xd4cbcc,
        focus: 0xc49088,
        accent: 0x985a5f,
        hover: 0x7c474d,
        from: 0x30222d,
        to: 0xbc8075,
        ink: 0xf0cfc6,
        mention: 0xe8bcb0,
        info: 0xf6ded6,
    },
);

static EMBER: Glass = Glass::new(
    picture!("ember"),
    Tint {
        ground: 0x100d0a,
        muted: 0xd4cdc5,
        focus: 0xcd9d69,
        accent: 0x905c36,
        hover: 0x754a2a,
        from: 0x351d12,
        to: 0xb4804e,
        ink: 0xf2d3ae,
        mention: 0xe6c298,
        info: 0xf8e2c6,
    },
);

static ROSE: Glass = Glass::new(
    picture!("rose"),
    Tint {
        ground: 0x100c0f,
        muted: 0xd4cbd0,
        focus: 0xc4879f,
        accent: 0x95506e,
        hover: 0x794059,
        from: 0x371e32,
        to: 0xbe7e89,
        ink: 0xf0c8d6,
        mention: 0xe6b6c7,
        info: 0xf7dce6,
    },
);

static IRIS: Glass = Glass::new(
    picture!("iris"),
    Tint {
        ground: 0x0d0c12,
        muted: 0xd0cbd6,
        focus: 0xb891c4,
        accent: 0x814c8b,
        hover: 0x683c71,
        from: 0x201f49,
        to: 0xb579a2,
        ink: 0xecc9ee,
        mention: 0xdeb6e1,
        info: 0xf5dff6,
    },
);

static AURORA: Glass = Glass::new(
    picture!("aurora"),
    Tint {
        ground: 0x0b0f0e,
        muted: 0xc9d1cd,
        focus: 0x73ae8f,
        accent: 0x3c765c,
        hover: 0x30604a,
        from: 0x252a47,
        to: 0x5f977a,
        ink: 0xbfe6d2,
        mention: 0xa3d7bd,
        info: 0xd7f0e3,
    },
);

static GROVE: Glass = Glass::new(
    picture!("grove"),
    Tint {
        ground: 0x0c0f0d,
        muted: 0xcad0cb,
        focus: 0x8aa391,
        accent: 0x536f5b,
        hover: 0x415949,
        from: 0x18261e,
        to: 0x7c9a84,
        ink: 0xc9dccd,
        mention: 0xb4d0bb,
        info: 0xdcebdf,
    },
);

static CARINA: Glass = Glass::new(
    picture!("carina"),
    Tint {
        ground: 0x0b0d11,
        muted: 0xcbcfd5,
        focus: 0x789ec7,
        accent: 0x3f6795,
        hover: 0x325278,
        from: 0x12233e,
        to: 0x6e96c0,
        ink: 0xc4dcf4,
        mention: 0xaacae9,
        info: 0xdcebfa,
    },
);

static ANDROMEDA: Glass = Glass::new(
    picture!("andromeda"),
    Tint {
        ground: 0x0d0c11,
        muted: 0xcdcbd6,
        focus: 0x8f89c5,
        accent: 0x5a549c,
        hover: 0x494480,
        from: 0x1d1b38,
        to: 0x9781b9,
        ink: 0xd3cdf3,
        mention: 0xbcb6e5,
        info: 0xe4e0f9,
    },
);

static KEYHOLE: Glass = Glass::new(
    picture!("keyhole"),
    Tint {
        ground: 0x110c0b,
        muted: 0xd4cbc8,
        focus: 0xc2826f,
        accent: 0x974c3b,
        hover: 0x7b3c2f,
        from: 0x243137,
        to: 0xbe7c62,
        ink: 0xf2cbbd,
        mention: 0xe6b5a5,
        info: 0xf8ddd4,
    },
);

static GRAPHITE: Glass = Glass::new(
    picture!("graphite"),
    Tint {
        ground: 0x0d0d0d,
        muted: 0xcfcfcf,
        focus: 0x9b9d9f,
        accent: 0x606365,
        hover: 0x4e5052,
        from: 0x232425,
        to: 0x8b8d8f,
        ink: 0xd6d8da,
        mention: 0xc5c8cb,
        info: 0xe6e7e8,
    },
);
