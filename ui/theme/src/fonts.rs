//! IBM Plex Sans 2.0.0 for the interface and OpenMono 1.001 for code, both as their makers publish them.

pub const FAMILIES: (&str, &str) = ("IBM Plex Sans", "OpenMono");

pub const FILES: &[&[u8]] = &[
    include_bytes!("../assets/fonts/IBMPlexSans-Regular.woff2"),
    include_bytes!("../assets/fonts/IBMPlexSans-Medium.woff2"),
    include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.woff2"),
    include_bytes!("../assets/fonts/OpenMono-Regular.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Bold.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Italic.ttf"),
];
