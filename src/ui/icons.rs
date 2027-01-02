use rune::Icon;

pub(super) static LOGO: Icon = Icon::svg("funkbild", include_str!("../../assets/logo.svg"));

macro_rules! glyph {
    ($id:ident, $path:literal) => {
        pub(super) static $id: Icon = Icon {
            name: stringify!($id),
            view: 24.,
            body: concat!(
                r#"<path fill="none" stroke="currentColor" stroke-width="2" "#,
                r#"stroke-linecap="round" stroke-linejoin="round" d=""#,
                $path,
                r#""/>"#,
            ),
        };
    };
}

macro_rules! solid {
    ($id:ident, $path:literal) => {
        pub(super) static $id: Icon = Icon {
            name: stringify!($id),
            view: 24.,
            body: concat!(
                r#"<path fill="currentColor" stroke="currentColor" stroke-width="2" "#,
                r#"stroke-linejoin="round" d=""#,
                $path,
                r#""/>"#,
            ),
        };
    };
}

glyph!(SHRINK, "M20 10H14V4M14 10L21 3M4 14H10V20M10 14L3 21");
glyph!(
    SOUND,
    "M3 9H7L12 5V19L7 15H3ZM16 8Q20 12 16 16M19 5Q26 12 19 19"
);
glyph!(SOUND_OFF, "M3 9H7L12 5V19L7 15H3ZM16 9L22 15M22 9L16 15");
glyph!(EXPAND, "M14 4H20V10M20 4L13 11M10 20H4V14M4 20L11 13");
glyph!(CLOSE, "M6 6L18 18M18 6L6 18");
glyph!(
    GAMEPAD,
    "M8 6H16Q20 6 21 11L22 17Q22 21 18 18L15 15H9L6 18Q2 21 2 17L3 11Q4 6 8 6ZM6 11H10M8 9V13M15 12H15.2M18 10H18.2"
);
glyph!(
    FOLDER,
    "M2 7V5Q2 4 4 4H9L12 7H20Q22 7 22 9V18Q22 20 20 20H4Q2 20 2 18ZM2 9H22"
);
glyph!(LEFT, "M15 5L8 12L15 19");
glyph!(RIGHT, "M9 5L16 12L9 19");
glyph!(DOWN, "M6 9L12 15L18 9");
glyph!(ARROW, "M7 17L17 7M8 7H17V16");
glyph!(
    LINK,
    "M10 14A4 4 0 0 0 15.7 14L19 10.7A4 4 0 0 0 13.3 5L12 6.3M14 10A4 4 0 0 0 8.3 10L5 13.3A4 4 0 0 0 10.7 19L12 17.7"
);
glyph!(CHECK, "M5 12.5L10 17.5L19 7");
glyph!(ALERT, "M12 4L21 20H3ZM12 10V14M12 17H12.1");
glyph!(SEARCH, "M11 4A7 7 0 1 1 11 18A7 7 0 1 1 11 4M16 16L21 21");
solid!(PAUSE, "M7 5H9V19H7ZM15 5H17V19H15Z");
solid!(PLAY, "M7 5L19 12L7 19Z");

// Standalone illustrations above the first-use prompts. Each has the same
// 16:9 frame, with a different treatment for the file, clip and transfer.
macro_rules! illustration {
    ($id:ident, $path:literal) => {
        pub(super) static $id: Icon = Icon {
            name: stringify!($id),
            view: 64.,
            body: concat!(
                r#"<path fill="none" stroke="currentColor" stroke-width="1.6" "#,
                r#"stroke-linecap="round" stroke-linejoin="round" d=""#,
                $path,
                r#""/>"#,
            ),
        };
    };
}

illustration!(
    RECORDINGS,
    "M5 47V17Q5 13 9 13H19L24 18H29
     M13 30V25Q13 22 16 22H29
     M33 29V11Q33 8 36 8H54Q57 8 57 11V29Z
     M42 14L49 18.5L42 23Z
     M5 47Q5 54 11 54H50Q54 54 55 50L60 36Q61 33 57 33H16Q12 33 11 36L6 50
     M17 47H26"
);
illustration!(
    CLIPS,
    "M17 11H47M11 17H53
     M10 23H54Q59 23 59 28V48Q59 53 54 53H10Q5 53 5 48V28Q5 23 10 23Z
     M28 32L38 38L28 44Z"
);
illustration!(
    TRANSFERS,
    "M25 14H52Q57 14 57 19V28M39 50H12Q7 50 7 45V36
     M14 13V36M6 21L14 13L22 21M50 51V28M42 43L50 51L58 43
     M26 28H38M26 36H38"
);
