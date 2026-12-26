//! Offline STIX Two Math. Keep the original formula as selectable text.
use super::*;
use latex_rust::{Dim, MathFont, MathStyle, ParseOptions, PngOptions};
use std::cell::RefCell;

#[derive(Default)]
pub(in crate::ui) struct Cache(RefCell<std::collections::VecDeque<Formula>>);
struct Formula {
    source: String,
    display: bool,
    dark: bool,
    limit: f32,
    image: Option<rune::InlineImage>,
}

impl Cache {
    pub(super) fn get(
        &self,
        source: &str,
        display: bool,
        dark: bool,
        limit: f32,
    ) -> Option<rune::InlineImage> {
        if source.is_empty() || source.len() > 4096 {
            return None;
        }
        let mut cache = self.0.borrow_mut();
        if let Some(hit) = cache.iter().find(|f| {
            f.limit == limit && f.display == display && f.dark == dark && f.source == source
        }) {
            return hit.image.clone();
        }
        let image = typeset(source, display, dark, limit);
        if cache.len() >= 48 {
            cache.pop_front();
        }
        cache.push_back(Formula {
            source: source.into(),
            display,
            dark,
            limit,
            image: image.clone(),
        });
        image
    }
}

fn typeset(source: &str, display: bool, dark: bool, limit: f32) -> Option<rune::InlineImage> {
    static FONT: LazyLock<Option<MathFont>> = LazyLock::new(|| MathFont::stix_two_math().ok());
    let font = FONT.as_ref()?;
    let mut options = ParseOptions::default();
    options.max_depth = 32;
    let (ast, _) = latex_rust::parse_with_options(source, &options).ok()?;
    let tree = latex_rust::layout(
        &ast,
        font,
        if display {
            MathStyle::Display
        } else {
            MathStyle::Text
        },
    )
    .ok()?;
    let points = if display { 21 } else { 17 };
    let px = |d: &Dim| f32::from_bits(d.to_ieee32_bits()) * points as f32;
    let (width, up, down) = (px(&tree.width), px(&tree.height), px(&tree.depth));
    if !(0.0..=1400.).contains(&width)
        || !(0.0..=400.).contains(&up)
        || !(0.0..=400.).contains(&down)
        || width * (up + down) > 100_000.
    {
        return None;
    }
    let options = PngOptions {
        font_size_pt: Dim::from_i64(points),
        display,
        color: if dark {
            latex_rust::Color::rgb(245, 245, 238)
        } else {
            latex_rust::Color::rgb(24, 42, 41)
        },
        ..Default::default()
    };
    let png = latex_rust::render_png(&tree, font, &options).ok()?;
    let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let pixels = Pixels::from_rgba(img.width(), img.height(), img.into_raw());
    let scale = (limit / width).min(1.);
    Some(
        rune::InlineImage::new(pixels, width * scale, up * scale, down * scale)
            .label(source)
            .help(source),
    )
}

#[test]
fn typesets_inline_and_display_equations() {
    let cache = Cache::default();
    for (expr, display) in [
        (r"e^{2i\pi} = 1", false),
        (r"\begin{vmatrix}a & b\\ c & d\end{vmatrix}=ad-bc", true),
        (r"\frac{\sqrt{x}}{2}", false),
    ] {
        for _ in 0..2 {
            assert!(cache.get(expr, display, true, 300.).is_some(), "{expr}");
        }
    }
    assert_eq!(cache.0.borrow().len(), 3);
    assert!(cache.get(r"\frac{", false, true, 300.).is_none());
}
