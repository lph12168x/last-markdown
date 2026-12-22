use super::*;
#[test]
fn blank_rows_and_partial_chunks_preserve_glyph_positions() {
    let mut image = FontImage {
        size: [257, 3],
        pixels: vec![0.; 771],
    };
    for i in [0, 127, 128, 511, 770] {
        image.pixels[i] = 1.;
    }
    let rgba = convert(&image);
    assert_eq!(rgba.size, image.size);
    assert_eq!(rgba.pixels, image.srgba_pixels(None).collect::<Vec<_>>());
}
#[test]
fn glyph_opacity_matches_egui() {
    let ramp = FontImage {
        size: [65536, 1],
        pixels: (0..65536).map(|i| i as f32 / 65535.).collect(),
    };
    for (a, b) in convert(&ramp).pixels.iter().zip(ramp.srgba_pixels(None)) {
        assert!(a.a().abs_diff(b.a()) <= 1);
    }
}
