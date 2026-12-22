use super::*;
#[test]
fn excludes_secrets() {
    let server = Server {
        secret: "never-write".into(),
        ..Default::default()
    };
    assert!(!serde_json::to_string(&server)
        .unwrap()
        .contains("never-write"));
}
