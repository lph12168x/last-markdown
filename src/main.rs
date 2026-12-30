#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod app;
mod atlas;
use last_markdown::{backend, document, settings};
mod design;
mod media;
mod panels;
// Keep --bench on the same executable and rendering path as normal use.
#[path = "../tests/support/probe.rs"]
mod probe;
mod syntax;
#[cfg(target_os = "linux")]
mod system_theme;
mod view;
mod welcome;

use backend::{File, Server};
use eframe::egui::{self, FontData, FontDefinitions, FontFamily, ViewportBuilder};

fn fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // Keep the normal UI faces first. Mathematical and dingbat symbols
    // absent from them (notably ✓ and ✗) need a dedicated fallback.
    for (name, paths) in [
        (
            "cjk",
            &[
                "C:/Windows/Fonts/msyh.ttc",
                "C:/Windows/Fonts/simhei.ttf",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
                "/System/Library/Fonts/PingFang.ttc",
            ][..],
        ),
        (
            "symbols",
            &[
                "C:/Windows/Fonts/seguisym.ttf",
                "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
                "/System/Library/Fonts/Apple Symbols.ttf",
            ][..],
        ),
        // Apple Symbols and Zapf Dingbats cover different Unicode ranges.
        #[cfg(target_os = "macos")]
        (
            "dingbats",
            &[
                "/System/Library/Fonts/ZapfDingbats.ttf",
                "/System/Library/Fonts/Supplemental/ZapfDingbats.ttf",
            ][..],
        ),
    ] {
        if let Some(data) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(data).into());
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.get_mut(&family).unwrap().push(name.into());
            }
        }
    }
    design::setup(ctx, &mut fonts);
    ctx.set_fonts(fonts);
    ctx.on_end_pass("font texture", std::sync::Arc::new(atlas::upload));
}
fn main() -> eframe::Result {
    if let Ok(s) = std::env::var("LAST_MD_ASK") {
        let prompt = std::env::args()
            .nth(1)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let key = std::env::var_os("LAST_MD_PASSPHRASE").is_some();
        if std::env::var_os("SSH_ASKPASS_PROMPT").is_some()
            || (key && !prompt.starts_with("enter passphrase for key"))
            || (!key && !prompt.trim_end().ends_with("password:"))
        {
            std::process::exit(1);
        }
        println!("{s}");
        return Ok(());
    }
    let mut args = std::env::args().skip(1);
    let mut files = Vec::new();
    let mut server = None;
    let mut bench = None;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--bench" => bench = args.next(),
            "--ssh" => {
                if let Some(s) = args.next() {
                    if let Some((name, host)) = s.split_once('@') {
                        server = Some(Server {
                            host: host.into(),
                            user: name.into(),
                            port: 22,
                            ..Default::default()
                        })
                    }
                }
            }
            _ => files.push(File {
                server: server.clone(),
                path: argument,
            }),
        }
    }
    let mut cfg = if bench.is_none() {
        settings::Settings::load()
    } else {
        Default::default()
    };
    if let Some(report) = &bench {
        probe::configure(report, &mut cfg);
    }
    let size = if bench.as_ref().is_some_and(|s| s.contains("narrow")) {
        [850., 590.]
    } else if cfg.size[0] >= 850. && cfg.size[1] >= 560. {
        cfg.size
    } else {
        [1340., 860.]
    };
    let mut viewport = ViewportBuilder::default()
        .with_inner_size(size)
        .with_maximized(cfg.maximized)
        .with_min_inner_size([850., 560.]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../build/icon.png")) {
        viewport = viewport.with_icon(icon)
    }
    let opts = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        concat!("Last Markdown   •   Rust ", env!("CARGO_PKG_VERSION")),
        opts,
        Box::new(move |cc| {
            fonts(&cc.egui_ctx);
            #[cfg(target_os = "linux")]
            if bench.is_none() {
                system_theme::listen(cc.egui_ctx.clone());
            }
            Ok(Box::new(app::App::new(
                cc.egui_ctx.clone(),
                cfg,
                files,
                bench,
            )))
        }),
    )
}
