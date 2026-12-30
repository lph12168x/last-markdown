//! winit does not supply a Linux system theme. Use the desktop portal,
//! keeping D-Bus work off the UI thread.
use ashpd::desktop::settings::{ColorScheme, Settings};
use eframe::egui::{Context, Id, RawInput, Theme};
use futures_lite::StreamExt;

fn publish(ctx: &Context, scheme: ColorScheme) {
    let theme = match scheme {
        ColorScheme::PreferLight => Some(Theme::Light),
        ColorScheme::PreferDark => Some(Theme::Dark),
        ColorScheme::NoPreference => None,
    };
    ctx.data_mut(|d| d.insert_temp(Id::new("portal-theme"), theme));
    ctx.request_repaint();
}

// Started once by the native window. Subscribe before the first read so
// changes during startup are not lost. No portal means keep the manual fallback.
pub(crate) fn listen(ctx: Context) {
    let _ = std::thread::Builder::new()
        .name("desktop-theme".into())
        .spawn(move || {
            futures_lite::future::block_on(async {
                let Ok(portal) = Settings::new().await else {
                    return;
                };
                let changes = portal.receive_color_scheme_changed().await;
                if let Ok(scheme) = portal.color_scheme().await {
                    publish(&ctx, scheme);
                }
                if let Ok(changes) = changes {
                    futures_lite::pin!(changes);
                    while let Some(scheme) = changes.next().await {
                        publish(&ctx, scheme);
                    }
                    publish(&ctx, ColorScheme::NoPreference);
                }
            });
        });
}

// UI input hook. Never override a theme provided by the window backend.
pub(crate) fn fill(ctx: &Context, input: &mut RawInput) {
    if input.system_theme.is_none() {
        input.system_theme = ctx.data(|d| d.get_temp(Id::new("portal-theme"))).flatten();
    }
}

#[cfg(test)]
#[path = "../tests/unit/linux_theme.rs"]
mod tests;
