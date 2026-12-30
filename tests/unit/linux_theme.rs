use super::*;

#[test]
fn portal_switches_and_yields_to_window_backend() {
    let ctx = Context::default();
    for (scheme, expected) in [
        (ColorScheme::PreferDark, Some(Theme::Dark)),
        (ColorScheme::PreferLight, Some(Theme::Light)),
        (ColorScheme::NoPreference, None),
    ] {
        publish(&ctx, scheme);
        let mut raw = RawInput::default();
        fill(&ctx, &mut raw);
        assert_eq!(raw.system_theme, expected);
        raw.system_theme = Some(Theme::Dark);
        fill(&ctx, &mut raw);
        assert_eq!(raw.system_theme, Some(Theme::Dark));
    }
}
