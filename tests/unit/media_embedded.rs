use super::*;
#[test]
fn embedded_images_are_decoded_locally() {
    let svg="data:image/svg+xml,%3Csvg%20xmlns=%22http://www.w3.org/2000/svg%22%20width=%224%22%20height=%228%22%3E%3C/svg%3E";
    assert!(pixels(&File::local(svg), None).is_ok());
    assert!(pixels(&File::local("data:image/png;base64,not+valid!"), None).is_err());
}

#[test]
fn standalone_svg_with_percentage_width_renders_visible_pixels() {
    let source = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 84 30" width="100%" role="img">
  <title>Example</title>
  <g>
    <rect width="84" height="30" fill="#127abc"/>
  </g>
</svg>"##;
    let doc = crate::document::Document::parse(source);
    let image = doc.blocks[0].image().expect("standalone SVG");
    let bitmap = pixels(&File::local(image), None).unwrap();
    assert_eq!(bitmap.size, [168, 60]);
    assert_eq!(bitmap[(84, 30)], egui::Color32::from_rgb(0x12, 0x7a, 0xbc));
}
