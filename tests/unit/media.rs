use super::*;
#[test]
fn raster_vector_and_mermaid_render_pixels() {
    let temp = tempfile::tempdir().unwrap();
    let png = File::local(temp.path().join("p.png").to_string_lossy());
    image::RgbaImage::new(8, 6).save(&png.path).unwrap();
    assert_eq!(pixels(&png, None).unwrap().size, [8, 6]);
    let svg = File::local(temp.path().join("p.svg").to_string_lossy());
    std::fs::write(&svg.path,r#"<svg xmlns="http://www.w3.org/2000/svg" width="6" height="5"><rect width="6" height="5" fill="red"/></svg>"#).unwrap();
    // Small vectors are rasterized at two times their logical dimensions.
    let vector = pixels(&svg, None).unwrap();
    assert_eq!(vector.size, [12, 10]);
    assert!(vector.pixels.iter().all(|p| *p == egui::Color32::RED));
    let diagram = pixels(&svg, Some("graph TD\n A-->B")).unwrap();
    assert!(diagram.size[0] > 1 && diagram.size[1] > 1);
}

#[test]
fn image_format_selection_and_corrupt_data() {
    for suffix in ["PNG", "jpeg", "JPG", "webp", "gif", "svg", "bmp", "ico"] {
        assert!(picture(&format!("img.{suffix}")));
    }
    assert!(!picture("photo.png.md"));
    let dir = tempfile::tempdir().unwrap();
    for name in ["bad.png", "bad.svg"] {
        let f = File::local(dir.path().join(name).to_string_lossy());
        std::fs::write(&f.path, b"not an image").unwrap();
        assert!(pixels(&f, None).is_err());
    }
}
