//! Shared native and WebAssembly Daybook artwork and fasting phase labels.
use rune::{Color, El, Pixels, el};
use std::sync::LazyLock;

pub const PHASES: [(i64, i64, &str); 5] = [
    (0, 4, "Food energy"),
    (4, 12, "Stored glucose"),
    (12, 18, "Fat switch"),
    (18, 24, "Fat burning"),
    (24, 168, "Extended"),
];

pub static MIST: LazyLock<Pixels> = LazyLock::new(|| {
    let mut image = image::load_from_memory(include_bytes!(
        "../../../Daybook/androidApp/src/main/res/drawable-nodpi/mist_mountains.webp"
    ))
    .expect("Daybook landscape")
    .into_rgba8();
    // Daybook fades the lower 65% of the ridges into white.
    let last = (image.height() - 1) as f32;
    for (_, y, pixel) in image.enumerate_pixels_mut() {
        let opacity = ((1. - y as f32 / last) / 0.65).min(1.);
        pixel[3] = (pixel[3] as f32 * opacity) as u8;
    }
    Pixels::from_rgba(image.width(), image.height(), image.into_raw())
});

pub fn mood_color(soft: bool, level: i32) -> Color {
    // Daybook's Mist and Soft palettes, from rad to awful.
    let colors = if soft {
        [0x489477, 0x4f7c54, 0x635c42, 0x5c3a65, 0x322d59]
    } else {
        [0x5c8f8e, 0x4d7a74, 0x625b51, 0x5c3d54, 0x442945]
    };
    Color::srgb(colors[(5 - level.clamp(1, 5)) as usize])
}

macro_rules! expression {
    ($name:ident, $mouth:literal) => {
        static $name: rune::Icon = rune::Icon {
            name: concat!("daybook-", stringify!($name)),
            view: 100.,
            body: concat!(
                r#"<g fill="currentColor" stroke="none"><circle cx="34" cy="40" r="6.8"/><circle cx="66" cy="40" r="6.8"/>"#,
                $mouth,
                "</g>"
            ),
        };
    };
}
expression!(RAD, r#"<path d="M29 58Q50 96 71 58Z"/>"#);
expression!(
    GOOD,
    r#"<path fill="none" stroke="currentColor" stroke-width="7.5" stroke-linecap="round" d="M32 60Q50 78 68 60"/>"#
);
expression!(
    OKAY,
    r#"<path fill="none" stroke="currentColor" stroke-width="7.5" stroke-linecap="round" d="M34 66H66"/>"#
);
expression!(
    BAD,
    r#"<path fill="none" stroke="currentColor" stroke-width="7.5" stroke-linecap="round" d="M32 72Q50 58 68 72"/>"#
);
expression!(
    AWFUL,
    r#"<path fill="none" stroke="currentColor" stroke-width="7.5" stroke-linecap="round" d="M30 76Q50 46 70 76"/>"#
);

pub fn face(soft: bool, level: i32, size: f32) -> El {
    let icon = match level {
        5 => &RAD,
        4 => &GOOD,
        3 => &OKAY,
        2 => &BAD,
        _ => &AWFUL,
    };
    el().size(size, size)
        .radius(size / 2.)
        .fill(mood_color(soft, level))
        .center()
        .child(rune::icon(icon, size).color(Color::srgb(0xffffff)))
}

static ICONS: &[rune::Icon] = include!(concat!(env!("OUT_DIR"), "/daybook_icons.rs"));

pub fn icons() -> &'static [rune::Icon] {
    ICONS
}

pub fn activity_icon(key: &str) -> Option<&'static rune::Icon> {
    ICONS
        .binary_search_by(|icon| icon.name.cmp(key))
        .ok()
        .map(|i| &ICONS[i])
}
