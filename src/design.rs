//! Shared visual language for the desktop shell and document.
use crate::settings::Settings;
use eframe::egui::{text::LayoutJob, *};

#[derive(Clone, Copy, Hash)]
pub struct Colors {
    pub paper: Color32,
    pub side: Color32,
    pub well: Color32,
    pub border: Color32,
    pub ink: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub selected: Color32,
    pub hover: Color32,
    pub green: Color32,
    pub mint: Color32,
    pub purple: Color32,
    pub lilac: Color32,
    pub gold: Color32,
    pub red: Color32,
    pub button: Color32,
}
const fn c(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
impl Colors {
    const fn new(dark: bool) -> Self {
        if dark {
            Self {
                paper: c(0x191d25),
                side: c(0x151921),
                well: c(0x222833),
                border: c(0x303745),
                ink: c(0xf0f3fa),
                text: c(0xc6cfdf),
                muted: c(0x96a4bb),
                accent: c(0x86b5ff),
                selected: c(0x223959),
                hover: c(0x293343),
                green: c(0x60d8b4),
                mint: c(0x183b37),
                purple: c(0xc1a5ff),
                lilac: c(0x332c4e),
                gold: c(0xefba72),
                red: c(0xff8b96),
                button: c(0x3268df),
            }
        } else {
            Self {
                paper: c(0xffffff),
                side: c(0xf6f8fc),
                well: c(0xeff2f8),
                border: c(0xe1e6ef),
                ink: c(0x182338),
                text: c(0x35435b),
                muted: c(0x697892),
                accent: c(0x245fce),
                selected: c(0xe5efff),
                hover: c(0xe9eef7),
                green: c(0x087f70),
                mint: c(0xdef6ef),
                purple: c(0x7755c5),
                lilac: c(0xf0ebff),
                gold: c(0xc78429),
                red: c(0xc63850),
                button: c(0x2563df),
            }
        }
    }
}
// IDs are persisted. A renamed display label must not change the saved choice.
pub(crate) struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    pub colors: Colors,
}

const LIGHT: [Palette; 4] = [
    Palette {
        id: "classic",
        name: "经典",
        colors: Colors::new(false),
    },
    Palette {
        id: "paper",
        name: "暖纸",
        colors: Colors {
            paper: c(0xfff6e4),
            side: c(0xf6ebd4),
            well: c(0xf4e6ce),
            border: c(0xdfcbae),
            ink: c(0x392819),
            text: c(0x513c2b),
            muted: c(0x79634e),
            accent: c(0x9e451f),
            selected: c(0xf6dfbe),
            hover: c(0xf6e8cf),
            green: c(0x346452),
            mint: c(0xddebdc),
            purple: c(0x834c85),
            lilac: c(0xf3dfe2),
            gold: c(0x905610),
            red: c(0xac3033),
            button: c(0xa34720),
        },
    },
    Palette {
        id: "celadon",
        name: "青瓷",
        colors: Colors {
            paper: c(0xedf8f2),
            side: c(0xe1f1eb),
            well: c(0xdceee7),
            border: c(0xbedbd0),
            ink: c(0x153631),
            text: c(0x2d4b46),
            muted: c(0x4e6e67),
            accent: c(0x00695e),
            selected: c(0xc8e9df),
            hover: c(0xd7eee6),
            green: c(0x236544),
            mint: c(0xd3ebd9),
            purple: c(0x605895),
            lilac: c(0xe2e5f8),
            gold: c(0x8b5a15),
            red: c(0xae3d48),
            button: c(0x08756b),
        },
    },
    Palette {
        id: "mist",
        name: "雾紫",
        colors: Colors {
            paper: c(0xf7f3ff),
            side: c(0xeee9f9),
            well: c(0xebe4f6),
            border: c(0xd8cfea),
            ink: c(0x2e2245),
            text: c(0x463960),
            muted: c(0x6b5f82),
            accent: c(0x6642a9),
            selected: c(0xe7dbfa),
            hover: c(0xeee5fa),
            green: c(0x206657),
            mint: c(0xd6ede7),
            purple: c(0x85418c),
            lilac: c(0xf3dcf0),
            gold: c(0x905919),
            red: c(0xb2335a),
            button: c(0x704aba),
        },
    },
];
const DARK: [Palette; 4] = [
    Palette {
        id: "classic",
        name: "经典",
        colors: Colors::new(true),
    },
    Palette {
        id: "charcoal",
        name: "炭黑",
        colors: Colors {
            paper: c(0x131313),
            side: c(0x0d0d0d),
            well: c(0x202020),
            border: c(0x373737),
            ink: c(0xf6f3ee),
            text: c(0xd7d4cf),
            muted: c(0xa7a49f),
            accent: c(0xf4bb76),
            selected: c(0x443322),
            hover: c(0x292722),
            green: c(0x75d5b1),
            mint: c(0x193830),
            purple: c(0xd0b1ee),
            lilac: c(0x352a43),
            gold: c(0xf7c672),
            red: c(0xff9191),
            button: c(0x91541f),
        },
    },
    Palette {
        id: "pine",
        name: "松林",
        colors: Colors {
            paper: c(0x12241f),
            side: c(0x0c1c18),
            well: c(0x1b332c),
            border: c(0x2c4a40),
            ink: c(0xe5f6ed),
            text: c(0xbed9cc),
            muted: c(0x90b1a5),
            accent: c(0x75dfb2),
            selected: c(0x22493b),
            hover: c(0x1d3b32),
            green: c(0x9ada96),
            mint: c(0x273e29),
            purple: c(0xb9b0eb),
            lilac: c(0x332f4b),
            gold: c(0xeac17e),
            red: c(0xff9895),
            button: c(0x187151),
        },
    },
    Palette {
        id: "indigo",
        name: "靛夜",
        colors: Colors {
            paper: c(0x1b1c36),
            side: c(0x14162d),
            well: c(0x252745),
            border: c(0x383c60),
            ink: c(0xf3f1ff),
            text: c(0xd2d2ef),
            muted: c(0xa1a5ce),
            accent: c(0xb9adff),
            selected: c(0x373564),
            hover: c(0x2c2d51),
            green: c(0x77ddcb),
            mint: c(0x1c3f47),
            purple: c(0xe4a1ed),
            lilac: c(0x482e5a),
            gold: c(0xf9c17e),
            red: c(0xff97b7),
            button: c(0x6e53c3),
        },
    },
];

pub(crate) fn palettes(dark: bool) -> &'static [Palette] {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

pub(crate) fn selected_palette(cfg: &Settings, dark: bool) -> &'static Palette {
    let id = if dark {
        &cfg.dark_palette
    } else {
        &cfg.light_palette
    };
    let options = palettes(dark);
    options.iter().find(|p| p.id == id).unwrap_or(&options[0])
}

// Called on the UI thread at startup and on an explicit choice. Use separate
// entries because egui can finish painting the old mode during a mode switch.
pub(crate) fn apply_theme(ctx: &Context, cfg: &Settings) {
    for (dark, theme) in [(false, Theme::Light), (true, Theme::Dark)] {
        let palette = selected_palette(cfg, dark);
        ctx.data_mut(|d| d.insert_temp(Id::new(("palette", dark)), palette));
        ctx.style_mut_of(theme, |style| apply_visuals(&mut style.visuals, palette));
    }
    let manual = if cfg.dark { Theme::Dark } else { Theme::Light };
    ctx.options_mut(|options| {
        options.fallback_theme = manual;
        options.theme_preference = if cfg.manual_theme {
            manual.into()
        } else {
            ThemePreference::System
        };
    });
    ctx.request_repaint();
}

// Widget rendering uses the selection for this pass, or the built-in classic
// palette for an isolated UI without application settings.
pub(crate) fn active_palette(ctx: &Context, dark: bool) -> &'static Palette {
    ctx.data(|d| d.get_temp(Id::new(("palette", dark))))
        .unwrap_or_else(|| &palettes(dark)[0])
}
pub fn colors(ui: &Ui) -> Colors {
    active_palette(ui.ctx(), ui.visuals().dark_mode).colors
}
fn face() -> FontFamily {
    FontFamily::Name("Display".into())
}
pub fn strong(ui: &Ui, size: f32) -> FontId {
    if ui.ctx().data(|d| {
        d.get_temp::<bool>(Id::new("has-display"))
            .unwrap_or_default()
    }) {
        FontId::new(size, face())
    } else {
        FontId::proportional(size)
    }
}
pub fn setup(ctx: &Context, fonts: &mut FontDefinitions) {
    let mut display = vec![];
    for (id, paths) in [
        (
            "ui-regular",
            &[
                "C:/Windows/Fonts/segoeui.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ][..],
        ),
        (
            "ui-bold",
            &[
                "C:/Windows/Fonts/seguisb.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            ][..],
        ),
        (
            "cjk-bold",
            &[
                "C:/Windows/Fonts/msyhbd.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
            ][..],
        ),
        (
            "mono",
            &[
                "C:/Windows/Fonts/consola.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            ][..],
        ),
    ] {
        if let Some(data) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts
                .font_data
                .insert(id.into(), FontData::from_owned(data).into());
            match id {
                "ui-regular" => fonts
                    .families
                    .get_mut(&FontFamily::Proportional)
                    .unwrap()
                    .insert(0, id.into()),
                "mono" => fonts
                    .families
                    .get_mut(&FontFamily::Monospace)
                    .unwrap()
                    .insert(0, id.into()),
                _ => display.push(id.to_owned()),
            }
        }
    }
    display.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts.families.insert(face(), display);
    ctx.data_mut(|d| d.insert_temp(Id::new("has-display"), true));
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            let p = &palettes(theme == Theme::Dark)[0];
            style
                .text_styles
                .insert(TextStyle::Body, FontId::proportional(14.));
            style
                .text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
            style
                .text_styles
                .insert(TextStyle::Heading, FontId::new(19., face()));
            style
                .text_styles
                .insert(TextStyle::Small, FontId::proportional(12.));
            style.spacing.button_padding = vec2(11., 6.);
            style.spacing.item_spacing = vec2(6., 6.);
            style.spacing.interact_size = vec2(32., 28.);
            style.spacing.window_margin = Margin::same(18);
            style.spacing.menu_margin = Margin::same(7);
            style.spacing.scroll.floating_width = 4.;
            style.spacing.scroll.bar_width = 9.;
            style.spacing.scroll.bar_outer_margin = 2.;
            style.animation_time = 0.12;
            apply_visuals(&mut style.visuals, p);
        });
    }
}

fn apply_visuals(v: &mut Visuals, palette: &Palette) {
    let p = palette.colors;
    v.panel_fill = p.paper;
    v.window_fill = p.paper;
    v.faint_bg_color = p.side;
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.code_bg_color = p.well;
    v.extreme_bg_color = p.side;
    v.hyperlink_color = p.accent;
    v.error_fg_color = p.red;
    v.warn_fg_color = p.gold;
    v.selection.bg_fill = if palette.id != "classic" {
        p.selected.lerp_to_gamma(p.accent, 0.14)
    } else if v.dark_mode {
        c(0x2b4c80)
    } else {
        c(0xc9deff)
    };
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    let w = &mut v.widgets;
    for (item, bg, fg, line) in [
        (&mut w.noninteractive, p.side, p.text, p.border),
        (&mut w.inactive, p.well, p.text, p.border),
        (&mut w.hovered, p.hover, p.ink, p.muted),
        (&mut w.active, p.selected, p.accent, p.accent),
        (&mut w.open, p.selected, p.accent, p.border),
    ] {
        item.bg_fill = bg;
        item.weak_bg_fill = bg;
        item.fg_stroke = Stroke::new(1.4_f32, fg);
        item.bg_stroke = Stroke::new(1.0_f32, line);
        item.corner_radius = CornerRadius::same(7);
        item.expansion = 0.;
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Folder,
    Doc,
    Markdown,
    Server,
    Recent,
    Left,
    Right,
    Sun,
    Moon,
    Settings,
    Search,
    Refresh,
    Save,
    Book,
    Pen,
    Code,
    Close,
    Plus,
    Chevron,
    Down,
    Up,
    Tree,
    Locate,
    Branch,
    Image,
    File,
    Monitor,
    Pin,
    Focus,
    Exit,
    Arrow,
    Check,
    Alert,
    Files,
    Home,
    Clock,
}
pub fn glyph(p: &Painter, center: Pos2, side: f32, color: Color32, icon: Icon) {
    use Icon::*;
    let k = side / 24.;
    let o = center - vec2(side, side) * 0.5;
    let pt = |x: f32, y: f32| o + vec2(x, y) * k;
    let line = Stroke::new((1.85 * k).max(1.15), color);
    let path = |v: &[(f32, f32)]| {
        p.add(Shape::line(
            v.iter().map(|&(x, y)| pt(x, y)).collect(),
            line,
        ));
    };
    let circle = |x, y, r: f32| {
        p.circle_stroke(pt(x, y), r * k, line);
    };
    let outline = |x, y, x2, y2, r: f32| {
        p.rect_stroke(
            Rect::from_min_max(pt(x, y), pt(x2, y2)),
            r * k,
            line,
            StrokeKind::Middle,
        );
    };
    match icon {
        Folder => {
            path(&[
                (2., 19.),
                (2., 6.),
                (3., 4.5),
                (9., 4.5),
                (11., 7.),
                (20., 7.),
                (21.5, 8.),
                (21.5, 19.),
                (20., 20.),
                (3., 20.),
                (2., 19.),
            ]);
            path(&[(2., 10.), (21., 10.)]);
        }
        File | Doc => {
            path(&[
                (5., 20.),
                (5., 3.),
                (6., 2.),
                (14., 2.),
                (19., 7.),
                (19., 21.),
                (18., 22.),
                (6., 22.),
                (5., 20.),
            ]);
            path(&[(14., 2.), (14., 8.), (19., 8.)]);
            if icon == Doc {
                path(&[(8., 12.), (16., 12.)]);
                path(&[(8., 16.), (14., 16.)]);
            }
        }
        Markdown => {
            outline(1.5, 4., 22.5, 20., 2.5);
            path(&[(5., 16.), (5., 9.), (8., 13.), (11., 9.), (11., 16.)]);
            path(&[(16.5, 8.), (16.5, 15.)]);
            path(&[(14., 12.5), (16.5, 15.5), (19., 12.5)]);
        }
        Server => {
            outline(2., 3., 22., 21., 3.);
            path(&[(6., 8.), (10., 12.), (6., 16.)]);
            path(&[(12., 16.), (18., 16.)]);
        }
        Recent | Clock => {
            if icon == Clock {
                circle(12., 12., 9.)
            } else {
                path(&[(2., 4.), (2., 10.), (8., 10.)]);
                let arc: Vec<_> = (0..25)
                    .map(|i| {
                        let a = 3.38 + i as f32 * 0.21;
                        pt(12. + 9. * a.cos(), 12. + 9. * a.sin())
                    })
                    .collect();
                p.add(Shape::line(arc, line));
            }
            path(&[(12., 6.5), (12., 12.), (16., 14.5)]);
        }
        Left | Right => {
            outline(2., 3.5, 22., 20.5, 3.);
            let x = if icon == Left { 9. } else { 15. };
            path(&[(x, 4.), (x, 20.)]);
        }
        Sun => {
            circle(12., 12., 4.5);
            for i in 0..8 {
                let v = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([center + v * 7.2 * k, center + v * 10.5 * k], line);
            }
        }
        Moon => {
            path(&[
                (10., 2.8),
                (7., 4.),
                (4., 6.5),
                (2.6, 10.),
                (2.6, 14.),
                (4., 17.),
                (7., 20.),
                (11., 21.4),
                (15., 21.),
                (18., 19.5),
                (20., 17.),
                (21., 14.),
                (17., 15.),
                (13.6, 14.4),
                (11., 12.5),
                (9., 9.),
                (9., 5.5),
                (10., 2.8),
            ]);
        }
        Settings => {
            circle(12., 12., 3.3);
            let pts: Vec<_> = (0..=32)
                .map(|i| {
                    center
                        + Vec2::angled((i as f32 + 0.5) * std::f32::consts::TAU / 32.)
                            * k
                            * if i % 4 < 2 { 10. } else { 7.9 }
                })
                .collect();
            p.add(Shape::line(pts, line));
        }
        Search => {
            circle(10., 10., 7.);
            path(&[(15., 15.), (21., 21.)]);
        }
        Refresh => {
            path(&[(21., 3.), (21., 9.), (15., 9.)]);
            path(&[(3., 21.), (3., 15.), (9., 15.)]);
            for sign in [1., -1.] {
                let pts = (0..=14)
                    .map(|i| {
                        let a = 3.5 + i as f32 * 0.17;
                        center + Vec2::angled(a) * k * 9. * sign
                    })
                    .collect();
                p.add(Shape::line(pts, line));
            }
        }
        Save => {
            path(&[
                (4., 21.),
                (3., 20.),
                (3., 4.),
                (4., 3.),
                (16., 3.),
                (21., 8.),
                (21., 20.),
                (20., 21.),
                (4., 21.),
            ]);
            path(&[(7., 21.), (7., 14.), (17., 14.), (17., 21.)]);
            path(&[(7., 3.), (7., 9.), (15., 9.), (15., 3.)]);
        }
        Book => {
            path(&[
                (12., 6.),
                (8., 4.),
                (2., 4.),
                (2., 19.),
                (8., 19.),
                (12., 21.),
                (16., 19.),
                (22., 19.),
                (22., 4.),
                (16., 4.),
                (12., 6.),
                (12., 21.),
            ]);
        }
        Pen => {
            path(&[
                (3., 21.),
                (4., 15.5),
                (16.5, 3.),
                (18., 2.6),
                (21.4, 6.),
                (21., 7.5),
                (8.5, 20.),
                (3., 21.),
            ]);
            path(&[(14., 5.5), (18.5, 10.)]);
        }
        Code => {
            path(&[(7., 6.), (1.5, 12.), (7., 18.)]);
            path(&[(17., 6.), (22.5, 12.), (17., 18.)]);
            path(&[(14., 3.), (10., 21.)]);
        }
        Close => {
            path(&[(6., 6.), (18., 18.)]);
            path(&[(6., 18.), (18., 6.)]);
        }
        Plus => {
            path(&[(4., 12.), (20., 12.)]);
            path(&[(12., 4.), (12., 20.)]);
        }
        Chevron => path(&[(9., 5.), (16., 12.), (9., 19.)]),
        Down => path(&[(5., 9.), (12., 16.), (19., 9.)]),
        Up => path(&[(5., 15.), (12., 8.), (19., 15.)]),
        Tree => {
            for y in [5., 12., 19.] {
                p.circle_filled(pt(4., y), 1.4 * k, color);
                path(&[(8., y), (21., y)]);
            }
        }
        Locate => {
            circle(12., 12., 7.5);
            circle(12., 12., 2.);
            for i in 0..4 {
                let v = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_2);
                p.line_segment([center + v * 7.5 * k, center + v * 11. * k], line);
            }
        }
        Branch => {
            circle(6., 18., 2.5);
            circle(18., 6., 2.5);
            path(&[(6., 2.), (6., 15.)]);
            path(&[(18., 9.), (17., 12.), (14., 14.), (9., 15.), (8., 17.)]);
        }
        Image => {
            outline(2., 3., 22., 21., 3.);
            circle(8., 9., 1.8);
            path(&[(6., 21.), (15., 12.), (22., 18.)]);
        }
        Home => {
            path(&[(2., 11.), (12., 2.5), (22., 11.)]);
            path(&[
                (5., 9.),
                (5., 21.),
                (10., 21.),
                (10., 14.),
                (14., 14.),
                (14., 21.),
                (19., 21.),
                (19., 9.),
            ]);
        }
        Monitor => {
            outline(2., 3., 22., 17., 2.);
            path(&[(12., 17.), (12., 21.)]);
            path(&[(7., 21.), (17., 21.)]);
        }
        Focus | Exit => {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    let a = if icon == Exit { 4. } else { 9. };
                    let b = 13. - a;
                    path(&[
                        (12. + x * a, 12. + y * b),
                        (12. + x * a, 12. + y * a),
                        (12. + x * b, 12. + y * a),
                    ]);
                }
            }
        }
        Arrow => {
            path(&[(3., 12.), (21., 12.)]);
            path(&[(14., 5.), (21., 12.), (14., 19.)]);
        }
        Alert => {
            circle(12., 12., 9.);
            path(&[(12., 7.), (12., 13.)]);
            p.circle_filled(pt(12., 17.), 1.1 * k, color);
        }
        Pin => {
            path(&[
                (6., 3.),
                (18., 3.),
                (16., 5.),
                (16., 10.),
                (20., 14.),
                (20., 15.),
                (4., 15.),
                (4., 14.),
                (8., 10.),
                (8., 5.),
                (6., 3.),
            ]);
            path(&[(12., 15.), (12., 22.)]);
        }
        Check => path(&[(3., 12.), (9., 18.), (21., 5.)]),

        Files => {
            outline(8., 3., 21., 17., 2.);
            path(&[(5., 7.), (3., 7.), (3., 21.), (16., 21.), (16., 19.)]);
        }
    }
}

pub fn logo(p: &Painter, rect: Rect) {
    let u = rect.width() / 32.;
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * u;
    let palette = active_palette(p.ctx(), p.ctx().style().visuals.dark_mode);
    let fill = if palette.id == "classic" {
        c(0x2964e6)
    } else {
        palette.colors.button
    };
    p.rect_filled(rect, 7. * u, fill);
    for (x, y, w, h) in [
        (10., 8., 7., 2.),
        (12., 9., 3.2, 14.),
        (10., 22., 12., 2.),
        (20., 18., 2., 5.),
    ] {
        p.rect_filled(
            Rect::from_min_size(at(x, y), vec2(w, h) * u),
            0.,
            Color32::WHITE,
        );
    }
}
// egui counts clicks window-wide. Only consecutive clicks on the same
// document in the same control should keep a preview open.
pub(crate) fn file_double_click(r: &Response, file: &str) -> bool {
    let key = Id::new("previous-file-click");
    let target = r.id.with(file);
    let now = r.ctx.input(|i| i.time);
    let delay = r.ctx.options(|o| o.input_options.max_double_click_delay);
    r.ctx.data_mut(|data| {
        let previous = data.get_temp::<(Id, f64)>(key);
        data.insert_temp(key, (target, now));
        previous.is_some_and(|(id, when)| id == target && now - when < delay)
    })
}

pub fn fit(ui: &Ui, rect: Rect, name: &str, font: FontId, color: Color32) {
    fit_label(ui, rect, name, font, color, false)
}
pub(crate) fn fit_label(
    ui: &Ui,
    rect: Rect,
    name: &str,
    font: FontId,
    color: Color32,
    italics: bool,
) {
    if rect.width() < 6. || !ui.is_rect_visible(rect) {
        return;
    }
    let mut job = LayoutJob::simple(name.into(), font, color, rect.width());
    if let Some(section) = job.sections.first_mut() {
        section.format.italics = italics;
    }
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = ui.fonts(|f| f.layout_job(job));
    ui.painter().with_clip_rect(rect).galley(
        rect.left_center() - vec2(0., g.size().y * 0.5),
        g,
        color,
    );
}
pub fn rule(ui: &Ui, r: Rect) {
    ui.painter().hline(
        r.x_range(),
        r.bottom() - 0.5,
        Stroke::new(1.0_f32, colors(ui).border),
    );
}
pub fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(13., 20.), Sense::hover());
    ui.painter().vline(
        r.center().x,
        r.y_range(),
        Stroke::new(1.0_f32, colors(ui).border),
    );
}
pub fn bar<R>(ui: &mut Ui, h: f32, pad: f32, f: impl FnOnce(&mut Ui) -> R) -> R {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(vec2(w, h), Layout::left_to_right(Align::Center), |ui| {
        ui.set_max_width(w - pad);
        ui.spacing_mut().item_spacing.x = 4.;
        ui.add_space(pad);
        f(ui)
    })
    .inner
}
pub fn tool(ui: &mut Ui, icon: Icon, name: &str, selected: bool, hint: &str) -> Response {
    let p = colors(ui);
    let font = FontId::proportional(13.5);
    let label = ui.painter().layout_no_wrap(name.into(), font, p.text);
    let w = if name.is_empty() {
        32.
    } else {
        45. + label.size().x
    };
    let (rect, r) = ui.allocate_exact_size(vec2(w, 32.), Sense::click());
    if r.hovered() || selected || r.has_focus() {
        ui.painter()
            .rect_filled(rect, 7., if selected { p.selected } else { p.hover });
    }
    let fg = if selected {
        p.accent
    } else if r.hovered() {
        p.ink
    } else {
        p.text
    };
    let pt = if name.is_empty() {
        rect.center()
    } else {
        rect.left_center() + vec2(18., 0.)
    };
    glyph(ui.painter(), pt, 17., fg, icon);
    if !name.is_empty() {
        ui.painter().galley_with_override_text_color(
            rect.left_center() + vec2(34., -label.size().y / 2.),
            label,
            fg,
        );
    }
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    if hint.is_empty() {
        r
    } else {
        r.on_hover_text(hint)
    }
}
pub fn button(ui: &mut Ui, name: &str, primary: bool) -> bool {
    let p = colors(ui);
    let text = RichText::new(name).font(strong(ui, 14.)).color(if primary {
        Color32::WHITE
    } else {
        p.text
    });
    let b = Button::new(text).min_size(vec2(84., 34.)).corner_radius(8.);
    ui.add(if primary {
        b.fill(p.button).stroke(Stroke::NONE)
    } else {
        b
    })
    .on_hover_cursor(CursorIcon::PointingHand)
    .clicked()
}
pub fn section(ui: &mut Ui, icon: Icon, name: &str, count: usize) {
    let p = colors(ui);
    let (r, _) = ui.allocate_exact_size(vec2(18., 18.), Sense::hover());
    glyph(ui.painter(), r.center(), 17., p.muted, icon);
    ui.add_space(3.);
    ui.label(RichText::new(name).font(strong(ui, 14.5)).color(p.ink));
    if count > 0 {
        let g = ui
            .painter()
            .layout_no_wrap(count.to_string(), FontId::proportional(12.), p.muted);
        let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 13., 20.), Sense::hover());
        ui.painter().rect_filled(r, 8., p.well);
        ui.painter().galley(r.center() - g.size() / 2., g, p.muted);
    }
}
pub fn modal(ctx: &Context, id: &str) -> Modal {
    let p = active_palette(ctx, ctx.style().visuals.dark_mode).colors;
    Modal::new(Id::new(id))
        .backdrop_color(Color32::from_black_alpha(
            if ctx.style().visuals.dark_mode {
                152
            } else {
                72
            },
        ))
        .frame(
            Frame::window(&ctx.style())
                .inner_margin(24)
                .corner_radius(16)
                .fill(p.paper)
                .stroke(Stroke::new(1.0_f32, p.border)),
        )
}
pub fn dialog_heading(ui: &mut Ui, icon: Icon, name: &str, caption: &str) {
    let p = colors(ui);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(44., 44.), Sense::hover());
        ui.painter().rect_filled(rect, 12., p.selected);
        glyph(ui.painter(), rect.center(), 23., p.accent, icon);
        ui.add_space(5.);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            ui.label(RichText::new(name).font(strong(ui, 19.)).color(p.ink));
            ui.label(RichText::new(caption).size(13.).color(p.muted));
        });
    });
    ui.add_space(10.);
}
pub fn label(ui: &mut Ui, name: &str) {
    ui.label(
        RichText::new(name)
            .font(strong(ui, 13.))
            .color(colors(ui).text),
    );
}
pub fn field<'a>(text: &'a mut String, hint: &'a str, w: f32) -> TextEdit<'a> {
    TextEdit::singleline(text)
        .desired_width(w - 22.)
        .margin(Margin::symmetric(10, 8))
        .hint_text(hint)
}
pub fn file_icon(name: &str) -> Icon {
    if crate::media::picture(name) {
        Icon::Image
    } else {
        match name
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "md" | "markdown" | "mdx" => Icon::Markdown,
            "rs" | "c" | "cpp" | "ts" | "js" | "py" | "json" | "toml" => Icon::Code,
            _ => Icon::File,
        }
    }
}
// In technical manuals many adjacent files share the same long prefix.
// Keep the distinctive suffix and extension in the visible part of the row.
pub(crate) fn short_name(ui: &Ui, name: &str, font: &FontId, width: f32) -> String {
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.into(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if width < 28. || name.len() < 5 || measure(name) <= width {
        return name.into();
    }
    // Preserve the variant token before a shared suffix such as "_databook.md".
    // Paths use the same rule but always give the basename priority.
    if let Some((_, file)) = name.rsplit_once(['/', '\\']) {
        if measure(file) > width {
            return short_name(ui, file, font, width);
        }
        if measure(&format!("…/{file}")) > width {
            return file.into();
        }
    }
    let base = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    if !name.contains(['/', '\\']) {
        if let Some((prefix, _)) = base.rsplit_once(['_', '-']) {
            if let Some((_, variant)) = prefix.rsplit_once(['_', '-']) {
                if !variant.is_empty() && variant.chars().count() <= 10 {
                    let tail = &name[prefix.len() - variant.len()..];
                    let short = format!("…{tail}");
                    if measure(&short) <= width {
                        return short;
                    }
                    let mut label = format!("…{variant}");
                    for c in tail[variant.len()..].chars() {
                        if measure(&format!("{label}{c}…")) > width {
                            break;
                        }
                        label.push(c);
                    }
                    return format!("{label}…");
                }
            }
        }
    }
    let chars: Vec<_> = name.chars().collect();
    let compact = |n: usize| {
        let left = if let Some((_, file)) = name.rsplit_once(['/', '\\']) {
            (n * 2 / 5).min(n.saturating_sub(file.chars().count() + 1))
        } else {
            (n * 2 / 5).max(1)
        };
        chars[..left]
            .iter()
            .copied()
            .chain(std::iter::once('…'))
            .chain(chars[chars.len() - (n - left)..].iter().copied())
            .collect::<String>()
    };
    let mut lo = 2;
    let mut hi = chars.len();
    while hi > lo + 1 {
        let mid = (lo + hi) / 2;
        if measure(&compact(mid)) <= width {
            lo = mid
        } else {
            hi = mid
        }
    }
    compact(lo)
}
pub fn file_row(
    ui: &mut Ui,
    name: &str,
    icon: Icon,
    active: bool,
    indent: f32,
    width: f32,
    expanded: Option<bool>,
) -> Response {
    let p = colors(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(width.max(8.), 32.), Sense::click());
    if resp.hovered() || active {
        ui.painter()
            .rect_filled(r, 6., if active { p.selected } else { p.hover });
    }
    let start = r.left_center() + vec2(indent, 0.);
    if let Some(expanded) = expanded {
        glyph(
            ui.painter(),
            start + vec2(8., 0.),
            13.,
            p.muted,
            if expanded { Icon::Down } else { Icon::Chevron },
        );
    }
    let color = if active {
        p.accent
    } else {
        match icon {
            Icon::Folder => p.gold,
            Icon::Server => p.green,
            Icon::Markdown => p.accent,
            Icon::Image => p.purple,
            _ => p.muted,
        }
    };
    glyph(ui.painter(), start + vec2(26., 0.), 17., color, icon);
    let font = if active || icon == Icon::Server {
        strong(ui, 13.5)
    } else {
        FontId::proportional(13.5)
    };
    let label = r.with_min_x(start.x + 41.).with_max_x(r.right() - 7.);
    let short = if expanded.is_none() && !matches!(icon, Icon::Monitor | Icon::Server) {
        short_name(ui, name, &font, label.width())
    } else {
        name.to_owned()
    };
    fit(
        ui,
        label,
        &short,
        font,
        if active { p.accent } else { p.text },
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
