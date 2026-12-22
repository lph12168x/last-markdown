use super::*;
#[test]
fn embedded_images_are_decoded_locally() {
    let svg="data:image/svg+xml,%3Csvg%20xmlns=%22http://www.w3.org/2000/svg%22%20width=%224%22%20height=%228%22%3E%3C/svg%3E";
    assert!(pixels(&File::local(svg), None).is_ok());
    assert!(pixels(&File::local("data:image/png;base64,not+valid!"), None).is_err());
}
