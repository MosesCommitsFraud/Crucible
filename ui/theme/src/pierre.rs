//! Ways to the lines that a diff leaves out, in the shapes of `@pierre/diffs`. See THIRD_PARTY_NOTICES.md.

use rune::Icon;

macro_rules! icons {
    ($($name:ident $id:literal $($path:literal)+;)*) => {$(
        pub static $name: Icon = Icon {
            name: $id,
            view: 16.0,
            body: concat!($(r#"<path fill="currentColor" d=""#, $path, r#""/>"#,)+),
        };
    )*};
}

#[rustfmt::skip]
icons! {
    LINES_BELOW "pierre-expand" "M3.47 5.47a.75.75 0 0 1 1.06 0L8 8.94l3.47-3.47a.75.75 0 1 1 1.06 1.06l-4 4a.75.75 0 0 1-1.06 0l-4-4a.75.75 0 0 1 0-1.06";
    LINES_ABOVE "pierre-expand-up" "M3.47 10.53a.75.75 0 0 0 1.06 0L8 7.06l3.47 3.47a.75.75 0 1 0 1.06-1.06l-4-4a.75.75 0 0 0-1.06 0l-4 4a.75.75 0 0 0 0 1.06";
    LINES_ALL "pierre-expand-all" "M11.47 9.47a.75.75 0 1 1 1.06 1.06l-4 4a.75.75 0 0 1-1.06 0l-4-4a.75.75 0 1 1 1.06-1.06L8 12.94zM7.526 1.418a.75.75 0 0 1 1.004.052l4 4a.75.75 0 1 1-1.06 1.06L8 3.06 4.53 6.53a.75.75 0 1 1-1.06-1.06l4-4z";
}
