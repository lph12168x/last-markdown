//! egui can grow the glyph atlas by several million pixels on a single frame
//! when a document introduces many CJK characters at multiple sizes. Convert
//! the coverage to RGBA with a lookup table before handing it to egui_glow.
use eframe::egui::{epaint::FontImage, Color32, ColorImage, Context, ImageData, TextureId};
use std::sync::LazyLock;

const STEPS: usize = 16384;
static COVERAGE: LazyLock<Vec<Color32>> = LazyLock::new(|| {
    let ramp = FontImage {
        size: [STEPS + 1, 1],
        pixels: (0..=STEPS).map(|i| i as f32 / STEPS as f32).collect(),
    };
    ramp.srgba_pixels(None).collect()
});
fn convert(image: &FontImage) -> ColorImage {
    let table = &*COVERAGE;
    // Growth doubles the atlas height, leaving many zero-filled rows.
    // Avoid per-pixel conversions for completely transparent spans.
    let mut pixels = vec![Color32::TRANSPARENT; image.pixels.len()];
    for (input, output) in image.pixels.chunks(128).zip(pixels.chunks_mut(128)) {
        if input.iter().all(|&v| v == 0.) {
            continue;
        }
        for (&v, pixel) in input.iter().zip(output) {
            let index = (v * STEPS as f32 + 0.5) as usize;
            *pixel = table[index.min(STEPS)];
        }
    }
    ColorImage {
        size: image.size,
        pixels,
    }
}
pub fn upload(ctx: &Context) {
    let Some(mut delta) = ctx.fonts(|fonts| fonts.font_image_delta()) else {
        return;
    };
    if let ImageData::Font(font) = &delta.image {
        if font.pixels.len() > 4096 {
            delta.image = ImageData::Color(convert(font).into());
        }
    }
    ctx.tex_manager().write().set(TextureId::default(), delta);
}
#[cfg(test)]
#[path = "../tests/unit/atlas.rs"]
mod tests;
