use crate::{app::App, design::*};
use eframe::egui::*;

fn illustration(ui: &Ui, area: Rect) {
    let p = colors(ui);
    let o = area.center();
    let draw = ui.painter();
    let xy = |x, y| o + vec2(x, y);
    draw.circle_filled(o, 57., p.side);
    for (dx, dy, size) in [
        (-67., -19., 4.),
        (66., 15., 5.),
        (52., -40., 3.),
        (-59., 34., 2.7),
    ] {
        let pos = xy(dx, dy);
        for dir in [vec2(0., size), vec2(size, 0.)] {
            draw.line_segment(
                [pos - dir, pos + dir],
                Stroke::new(1.7f32, p.accent.gamma_multiply(0.66)),
            );
        }
    }
    let tilt = |x: f32, y: f32| xy(x * 0.96 + y * 0.24 - 10., y * 0.96 - x * 0.24);
    draw.add(Shape::convex_polygon(
        vec![
            tilt(-29., -40.),
            tilt(27., -40.),
            tilt(27., 34.),
            tilt(-29., 34.),
        ],
        p.accent.gamma_multiply(0.33),
        Stroke::NONE,
    ));
    let page = Rect::from_center_size(xy(4., -2.), vec2(66., 84.));
    draw.rect_filled(page.translate(vec2(0., 3.)), 9., p.border);
    draw.rect(
        page,
        9.,
        p.paper,
        Stroke::new(1.2f32, p.border),
        StrokeKind::Inside,
    );
    for (i, len) in [26., 39., 43., 31., 21.].iter().enumerate() {
        let r = Rect::from_min_size(xy(-17., -29. + i as f32 * 11.), vec2(*len, 4.));
        draw.rect_filled(r, 2., if i == 0 { p.accent } else { p.border });
    }
    let mark = Rect::from_center_size(xy(29., 26.), vec2(39., 39.));
    draw.rect_filled(mark.expand(3.), 11., p.paper);
    logo(draw, mark);
}
impl App {
    pub fn welcome(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let width = (ui.available_width() - 64.).clamp(270., 618.);
        let top = ((ui.available_height()
            - if self.cfg.recent.is_empty() {
                414.
            } else {
                564.
            })
            / 2.)
            .clamp(20., 145.);
        let compact = ui.available_width() < 600.;
        ScrollArea::vertical()
            .id_salt("welcome")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(top);
                    ui.set_max_width(width);
                    let (r, _) = ui.allocate_exact_size(vec2(width, 124.), Sense::hover());
                    illustration(ui, r);
                    ui.label(
                        RichText::new("Last Markdown")
                            .font(strong(ui, 32.))
                            .color(p.ink),
                    );
                    if self.busy > 0 {
                        ui.add_space(16.);
                        ui.spinner();
                        ui.label(RichText::new("正在打开文档…").color(p.muted));
                        return;
                    }
                    ui.label(
                        RichText::new("将文件或文件夹拖到此处，或选择打开方式")
                            .color(p.muted)
                            .size(14.),
                    );
                    ui.add_space(20.);
                    let card_width = (width - 24.) / 3.;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.;
                        for (icon, title, shortcut, fg, bg) in [
                            (
                                Icon::Doc,
                                "打开文件",
                                "Ctrl + Shift + O",
                                p.accent,
                                p.selected,
                            ),
                            (Icon::Folder, "打开目录", "Ctrl + O", p.purple, p.lilac),
                            (Icon::Server, "连接 SSH", "远程工作区", p.green, p.mint),
                        ] {
                            let (r, response) = ui.allocate_exact_size(
                                vec2(card_width, if compact { 92. } else { 114. }),
                                Sense::click(),
                            );
                            let hover = response.hovered() || response.has_focus();
                            let d = ui.painter();
                            d.rect_filled(
                                r.translate(vec2(0., 2.)),
                                12.,
                                Color32::from_black_alpha(7),
                            );
                            d.rect(
                                r,
                                12.,
                                if hover { bg } else { p.paper },
                                Stroke::new(1.0f32, if hover { fg } else { p.border }),
                                StrokeKind::Inside,
                            );
                            let origin = r.min + vec2(if compact { 10. } else { 16. }, 13.);
                            let badge = Rect::from_min_size(origin, vec2(32., 32.));
                            d.rect_filled(badge, 9., bg);
                            glyph(d, badge.center(), 18., fg, icon);
                            glyph(
                                d,
                                r.right_top() + vec2(-22., 28.),
                                16.,
                                if hover { fg } else { p.muted },
                                Icon::Arrow,
                            );
                            d.text(
                                origin + vec2(0., 42.),
                                Align2::LEFT_TOP,
                                title,
                                strong(ui, 15.),
                                p.ink,
                            );
                            if !compact {
                                d.text(
                                    origin + vec2(0., 68.),
                                    Align2::LEFT_TOP,
                                    shortcut,
                                    FontId::proportional(12.5),
                                    p.muted,
                                );
                            }
                            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                match icon {
                                    Icon::Doc => self.pick(false),
                                    Icon::Folder => self.pick(true),
                                    _ => self.ssh_dialog(None),
                                }
                            }
                        }
                    });
                    if self.cfg.recent.is_empty() && self.cfg.session.is_empty() {
                        return;
                    }
                    ui.add_space(18.);
                    bar(ui, 34., 0., |ui| {
                        ui.label(
                            RichText::new("最近打开")
                                .font(strong(ui, 14.))
                                .color(p.text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !self.cfg.session.is_empty()
                                && tool(ui, Icon::Clock, "恢复上次会话", false, "").clicked()
                            {
                                self.restore()
                            }
                        });
                    });
                    ui.spacing_mut().item_spacing.y = 2.;
                    for f in self.cfg.recent.iter().take(5).cloned().collect::<Vec<_>>() {
                        let (r, resp) = ui.allocate_exact_size(vec2(width, 44.), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 7., p.side);
                        }
                        glyph(
                            ui.painter(),
                            r.left_center() + vec2(17., 0.),
                            18.,
                            p.accent,
                            file_icon(f.name()),
                        );
                        let short = f.parent();
                        let secondary = if let Some(s) = &f.server {
                            format!("{}  /  {}", s.host, short.name())
                        } else {
                            short.name().to_string()
                        };
                        fit(
                            ui,
                            r.with_min_x(r.left() + 37.)
                                .with_max_x(r.left() + width * 0.62),
                            f.name(),
                            FontId::proportional(14.),
                            p.ink,
                        );
                        fit(
                            ui,
                            r.with_min_x(r.left() + width * 0.65)
                                .with_max_x(r.right() - 30.),
                            &secondary,
                            FontId::proportional(12.5),
                            p.muted,
                        );
                        glyph(
                            ui.painter(),
                            r.right_center() - vec2(14., 0.),
                            14.,
                            p.muted,
                            Icon::Chevron,
                        );
                        if resp
                            .on_hover_text(f.id())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.open(f)
                        }
                    }
                });
            });
    }
}
