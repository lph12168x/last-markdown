use super::*;
#[test]
fn links_only_follow_the_clicked_glyph() {
    let d = Document::parse("[甲](#a) x [乙](#b)");
    let b = &d.blocks[0];
    let ctx = Context::default();
    let _ = ctx.run(RawInput::default(), |ctx| {
        let galley = ctx.fonts(|f| {
            f.layout(
                b.text.clone(),
                FontId::proportional(14.),
                Color32::WHITE,
                28.,
            )
        });
        for row in &galley.rows {
            for g in &row.glyphs {
                let want = match g.chr {
                    '甲' => Some("#a"),
                    '乙' => Some("#b"),
                    _ => None,
                };
                assert_eq!(
                    clicked_link(b, &galley, g.logical_rect().center().to_vec2()).as_deref(),
                    want
                );
            }
        }
    });
}
#[test]
fn restoring_past_end_keeps_short_document_visible() {
    let ctx = Context::default();
    let mut media = Media::default();
    let mut t = Tab::new(File::local("sample.md"), "short\n".into());
    t.restore = Some(12_000.);
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            t.body(ui, &mut media, 16.);
        });
    });
    assert!(t.in_view > 0);
}
#[test]
fn escape_clears_just_the_focused_outline() {
    let ctx = Context::default();
    let mut t = Tab::new(File::local("sample.md"), "# 1. Test\n\n# 2. More\n".into());
    let id = Id::new(("outline-search", &t.id));
    let mut media = Media::default();
    t.find = true;
    for frame in 0..3 {
        let events = match frame {
            1 => vec![Event::Text("more".into())],
            2 => vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            _ => vec![],
        };
        let _ = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                SidePanel::right("outline").show(ctx, |ui| t.outline(ui));
                CentralPanel::default().show(ctx, |ui| {
                    t.body(ui, &mut media, 16.);
                });
                if frame == 0 {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
            },
        );
        if frame == 1 {
            assert_eq!(t.outline_hits, [1]);
        }
    }
    assert!(t.outline_hits.is_empty() && t.outline_query.is_empty());
    assert!(t.find);
}
#[test]
fn last_heading_survives_image_and_reflow() {
    let ctx = Context::default();
    let mut media = Media::default();
    let mut tab = Tab::new(
        File::local("sample.md"),
        format!(
            "# 1. First\n\n{}![](a.png)\n\n# 2. Last\n\nend",
            "para\n\n".repeat(100)
        ),
    );
    let target = tab.doc.toc[1].block;
    for i in 0..9 {
        if i == 2 {
            tab.jump(target)
        }
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(if i < 6 { 950. } else { 740. }, 560.),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                tab.body(ui, &mut media, 16.);
            });
        });
        if i >= 3 {
            assert_eq!(tab.current, target);
            assert_eq!(tab.doc.section_at(tab.current), 1);
        }
    }
}
#[test]

fn inline_picture_consumes_each_keystroke_once() {
    let ctx = Context::default();
    let mut media = Media::default();
    let mut tab = Tab::new(
        File::local("img.md"),
        "before ![image](img.png) after".into(),
    );
    assert_eq!(tab.doc.blocks.len(), 3);
    tab.switch(Mode::Edit);
    tab.begin(0, 1);
    for events in [vec![], vec![], vec![Event::Text("X".into())]] {
        let input = RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(950., 720.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                tab.body(ui, &mut media, 16.);
            });
        });
    }
    tab.flush();
    assert_eq!(tab.source.matches('X').count(), 1);
}
#[test]
fn undo_does_not_cross_tabs() {
    let ctx = Context::default();
    let mut media = Media::default();
    let mut a = Tab::new(File::local("A.md"), "alpha".to_owned());
    let mut b = Tab::new(File::local("B.md"), "beta".to_owned());
    let mut show = |t: &mut Tab, time: f64, events: Vec<Event>| {
        let input = RawInput {
            time: Some(time),
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 720.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                t.body(ui, &mut media, 16.);
            });
        });
    };
    a.switch(Mode::Edit);
    a.begin(0, 1);
    show(&mut a, 0., vec![]);
    show(&mut a, 0.1, vec![]);
    show(&mut a, 0.2, vec![Event::Text(" modified".to_string())]);
    show(&mut a, 1.5, vec![]);
    show(&mut a, 2.5, vec![]);
    assert!(a.dirty());
    b.switch(Mode::Edit);
    show(&mut b, 2.6, vec![]);
    b.begin(0, 1);
    show(&mut b, 2.8, vec![]);
    show(&mut b, 2.9, vec![]);
    let undo = Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND | Modifiers::CTRL,
    };
    show(&mut b, 3., vec![undo.clone()]);
    show(&mut b, 3.1, vec![undo]);
    b.flush();
    assert_eq!(b.source, "beta");
    assert!(!b.dirty());
}
#[test]
fn source_jump_after_insert_in_same_page() {
    let mut t = Tab::new(
        File::local("sample.md"),
        "# 1. Alpha\n\ntext\n\n# 2. Beta\n".into(),
    );
    t.switch(Mode::Source);
    let page = &mut t.edit.as_mut().unwrap().value;
    *page = page.replace("text", "one\ntwo\ntext");
    t.jump(t.doc.toc[1].block);
    assert_eq!(t.source_line, 6);
    assert_eq!(t.current, t.doc.toc[1].block);
}
#[test]
fn outline_filters_only_numbered_headings_and_resets_on_reparse() {
    let mut t = Tab::new(
        File::local("sample.md"),
        "# 1. 概述\n\nPCIe\n\n## 1.1 PCIe 设置\n\n## 图 1 PCIe\n\n# 2. 结论\n".into(),
    );
    t.outline_query = " pcIe ".into();
    t.filter_outline();
    assert_eq!(t.outline_hits, [1]);
    t.outline_query = "设置".into();
    t.filter_outline();
    assert_eq!(t.outline_hits, [1]);
    t.jump(t.doc.toc[t.outline_hits[0]].block);
    assert_eq!(t.current, t.doc.toc[1].block);
    t.switch(Mode::Source);
    assert_eq!(t.source_line, 4);
    t.source_at(0);
    t.edit.as_mut().unwrap().value = "# 1. 说明\n".into();
    t.flush();
    assert!(t.outline_query.is_empty() && t.outline_hits.is_empty());
    assert_eq!(t.doc.toc.len(), 1);
}
#[test]
fn jump_after_edit() {
    let mut t = Tab::new(
        File::local("test.md"),
        "# 1. Alpha\n\ntext\n\n# 2. Beta\n".into(),
    );
    t.begin(2, 4);
    t.edit.as_mut().unwrap().value = "one\ntwo\nthree\n\n".into();
    t.jump(t.doc.toc[1].block);
    assert_eq!(t.current, t.doc.toc[1].block);
    assert_eq!(t.doc.blocks[t.current].line, 6);
    assert!(t.source.ends_with("# 2. Beta\n"));
}
#[test]
fn last_empty_line_is_numbered_on_only_one_source_page() {
    let ctx = Context::default();
    let mut t = Tab::new(File::local("test.md"), "row\n".repeat(CHUNK));
    t.switch(Mode::Source);
    for page in 0..2 {
        t.source_at(page * CHUNK);
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700., 5000.))),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| t.source_view(ui));
        });
        let number = (CHUNK + 1).to_string();
        let last = out
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Text(text) if text.galley.text() == number));
        assert_eq!(last, page == 1);
    }
}
#[test]
fn document_find_uses_block_and_source_positions() {
    let mut t = Tab::new(
        File::local("find.md"),
        "# 1. First\n\nNeedle one\n\n# 2. Other\n\nNEEDLE two\n".into(),
    );
    t.open_find();
    t.query = "needle".into();
    t.search();
    assert_eq!(t.hits.len(), 2);
    assert_eq!(t.current, t.hits[0]);
    t.hit = 1;
    t.goto_hit();
    assert_eq!(t.doc.section_at(t.current), 1);
    t.switch(Mode::Source);
    assert_eq!(t.hits, [2, 6]);
    assert_eq!((t.hit, t.source_line), (1, 6));
    t.hit = 1;
    t.goto_hit();
    assert_eq!(t.source_line, 6);
    t.toggle_find();
    assert!(!t.find && t.hits.is_empty());
}
#[test]
fn mode_roundtrip_uses_the_visible_line_in_a_wrapped_source_page() {
    let ctx = Context::default();
    let mut t = Tab::new(
        File::local("manual.md"),
        (1..=24)
            .map(|i| {
                format!(
                    "# {i}. Section {i}\n\n{}",
                    ("A very long sentence of text with wrapping. ".repeat(5) + "\n\n").repeat(20)
                )
            })
            .collect(),
    );
    let mut media = Media::default();
    let mut render = |t: &mut Tab| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(550., 380.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    t.body(ui, &mut media, 16.);
                });
            },
        );
        assert!(t.in_view > 0);
    };
    let block = t.doc.toc[11].block;
    let line = t.doc.blocks[block].line;
    t.jump(block);
    render(&mut t);
    t.switch(Mode::Source);
    render(&mut t);
    assert_eq!((t.visible_source_line, t.current), (line, block));
    t.restore = Some(890.);
    render(&mut t);
    assert!(t.visible_source_line > line);
    let anchor = t.doc.at_line(t.visible_source_line);
    let mut refreshed = Tab::new(t.file.clone(), t.source.clone());
    refreshed.restore_from(&t);
    render(&mut refreshed);
    assert_eq!(refreshed.current, anchor);
    for mode in [Mode::Edit, Mode::Preview] {
        t.switch(mode);
        render(&mut t);
        assert_eq!(t.current, anchor);
    }
    assert_eq!(t.doc.section_at(t.current), 11);
}
#[test]
fn source_save_preserves_page() {
    let mut t = Tab::new(File::local("test.md"), "原文\r\n".repeat(340));
    t.switch(Mode::Source);
    t.source_at(170);
    t.edit.as_mut().unwrap().value = "changed\n".into();
    t.flush();
    assert_eq!(t.source_line, 170);
    assert_eq!(
        t.source,
        "原文\r\n".repeat(170).to_string() + "changed\r\n" + &"原文\r\n".repeat(10)
    );
}

#[test]
fn preview_clamps_near_eof_but_the_source_target_remains_on_screen() {
    let src = "# 1. Chapter\n\n".to_string() + &"body\n\n".repeat(70) + "LAST-TARGET\n\nend";
    let mut t = Tab::new(File::local("limit.md"), src);
    let dest = t.doc.blocks.len() - 2;
    t.switch(Mode::Source);
    t.jump(dest);
    assert_eq!(t.edit.as_ref().unwrap().value, "LAST-TARGET\n\nend");
    t.switch(Mode::Preview);
    let ctx = Context::default();
    let mut media = Media::default();
    for _ in 0..3 {
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(460., 360.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    t.body(ui, &mut media, 16.);
                });
            },
        );
        assert!(t.current < dest);
        assert!(out.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(x) if x.galley.text()=="LAST-TARGET" && t.viewport.contains(x.pos+x.galley.size()/2.))),"target not painted in visible viewport");
    }
}
#[test]
fn source_edits_preserve_crlf_and_do_not_rewrite_adjacent_pages() {
    let src: String = (0..(CHUNK * 3)).map(|i| format!("row {i}\r\n")).collect();
    let mut t = Tab::new(File::local("crlf.md"), src.clone());
    t.switch(Mode::Source);
    t.source_at(CHUNK);
    t.edit.as_mut().unwrap().value = "替换第一行\n第二行".into();
    t.switch(Mode::Preview);
    let expected = src[..src.find(&format!("row {CHUNK}\r")).unwrap()].to_owned()
        + "替换第一行\r\n第二行\r\n"
        + &src[src.find(&format!("row {}\r", CHUNK * 2)).unwrap()..];
    assert_eq!(t.source, expected);
    assert!(t.dirty());
    assert_eq!(&*t.original, src);
}
#[test]
fn missing_anchor_never_resets_the_current_section() {
    let mut t = Tab::new(File::local("anchor.md"), "# 1. First\n\n# 2. Last\n".into());
    t.jump_anchor("2. Last");
    assert_eq!(t.current, t.doc.toc[1].block);
    t.jump_anchor("not present");
    assert_eq!(t.current, t.doc.toc[1].block);
}
#[test]
fn search_reindexes_after_changes_and_clears_no_match_state() {
    let mut t = Tab::new(
        File::local("find.md"),
        "# 1. Intro\n\nneedle\n\n# 2. End\n\nNeedle".into(),
    );
    t.switch(Mode::Source);
    t.edit.as_mut().unwrap().value.push_str("\n\nNEEDLE");
    t.open_find();
    t.query = "needle".into();
    t.search();
    assert_eq!(t.hits, [2, 6, 8]);
    t.switch(Mode::Preview);
    assert_eq!(t.hits.len(), 3);
    let previous = t.current;
    for query in ["missing", ""] {
        t.query = query.into();
        t.search();
        assert!(t.hits.is_empty());
        assert_eq!(t.current, previous);
    }
}

#[test]
fn front_matter_links_do_not_activate_chapters_until_navigation() {
    let ctx = Context::default();
    let mut text = String::from("# Contents\n\n");
    for n in 1..=80 {
        text.push_str(&format!("- [{n}. Chapter](#{n}-chapter)\n"));
    }
    for n in 1..=80 {
        text.push_str(&format!("\n# {n}. Chapter\n\nBody\n"));
    }
    let mut tab = Tab::new(File::local("manual.md"), text);
    assert_eq!(tab.doc.toc.len(), 80);
    let first = tab.doc.toc[0].block;
    let last = tab.doc.toc[79].block;
    let mut media = Media::default();
    let mut render = |t: &mut Tab| {
        // The outline is drawn before the document, as in the application.
        for _ in 0..3 {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(920., 480.))),
                    ..Default::default()
                },
                |ctx| {
                    SidePanel::right("outline").show(ctx, |ui| t.outline(ui));
                    CentralPanel::default().show(ctx, |ui| {
                        t.body(ui, &mut media, 16.);
                    });
                },
            );
        }
    };
    render(&mut tab);
    for row in [1, 42, 78, 15] {
        tab.restore = Some(tab.doc.offsets[row]);
        render(&mut tab);
        assert_eq!(tab.current, row);
        assert!(tab.current < first);
        assert_eq!(tab.highlighted, None, "link on row {row}");
        assert_eq!(tab.outline_y, 0.);
    }
    tab.restore = Some(tab.doc.offsets[first]);
    render(&mut tab);
    assert_eq!(tab.highlighted, Some(first));
    tab.jump_anchor("80-chapter");
    render(&mut tab);
    assert_eq!(tab.current, last);
    assert_eq!(tab.highlighted, Some(last));
    let offset = tab.outline_y;
    assert!(offset > 0.);
    for row in [74, 18, 0] {
        tab.restore = Some(tab.doc.offsets[row]);
        render(&mut tab);
        assert_eq!(tab.highlighted, None);
        assert_eq!(tab.outline_y, offset);
    }
}

#[test]
fn clicking_an_encoded_contents_link_targets_the_repeated_heading() {
    let ctx = Context::default();
    let mut t = Tab::new(
        File::local("manual.md"),
        "# Contents\n\n- [1. Go](#1-%E4%B8%80-1)\n\n# 1. 一\n\n# 1. 一\n\nend".into(),
    );
    let expected = t.doc.anchors["1-一-1"];
    let mut media = Media::default();
    let mut render = |t: &mut Tab, events| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(930., 470.))),
                events,
                ..Default::default()
            },
            |ctx| {
                SidePanel::right("outline").show(ctx, |ui| t.outline(ui));
                CentralPanel::default().show(ctx, |ui| {
                    t.body(ui, &mut media, 16.);
                });
            },
        )
    };
    let out = render(&mut t, vec![]);
    let pos = out
        .shapes
        .iter()
        .find_map(|s| {
            let Shape::Text(text) = &s.shape else {
                return None;
            };
            text.galley
                .rows
                .iter()
                .flat_map(|r| &r.glyphs)
                .find(|g| g.chr == 'G')
                .map(|g| text.pos + g.logical_rect().center().to_vec2())
        })
        .expect("visible Go link");
    assert_eq!(t.highlighted, None);
    for pressed in [true, false] {
        render(
            &mut t,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    render(&mut t, vec![]);
    assert_eq!(t.current, expected);
    assert_eq!(t.highlighted, Some(expected));
}

#[test]
fn table_check_and_cross_have_real_distinct_glyphs() {
    let ctx = Context::default();
    crate::fonts(&ctx);
    let mut t = Tab::new(
        File::local("table.md"),
        "| Yes | No | Marker |\n| --- | --- | --- |\n| ✓ | ✗ | ❑ |\n".into(),
    );
    let mut media = Media::default();
    let out = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            t.body(ui, &mut media, 16.);
        });
    });
    let mut seen = std::collections::HashSet::new();
    for c in ['✓', '✗', '❑'] {
        let glyph = out
            .shapes
            .iter()
            .find_map(|s| {
                let Shape::Text(text) = &s.shape else {
                    return None;
                };
                text.galley
                    .rows
                    .iter()
                    .flat_map(|r| &r.glyphs)
                    .find(|g| g.chr == c)
            })
            .expect("missing table symbol");
        assert!(
            ctx.fonts(|f| f.has_glyph(&FontId::proportional(15.), c)),
            "missing {c}"
        );
        assert_ne!(glyph.uv_rect.min, glyph.uv_rect.max, "empty {c}");
        assert!(
            seen.insert(glyph.uv_rect.min),
            "shared fallback glyph at {c}"
        );
    }
}

#[test]
fn erasing_outline_filter_reveals_current_chapter() {
    let ctx = Context::default();
    let mut tab = Tab::new(
        File::local("outline.md"),
        (1..=60).map(|n| format!("# {n}. Section\n\n")).collect(),
    );
    let target = tab.doc.toc[55].block;
    tab.jump(target);
    let id = Id::new(("outline-search", &tab.id));
    let mut render = |events| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(920., 480.))),
                events,
                ..Default::default()
            },
            |ctx| {
                SidePanel::right("outline").show(ctx, |ui| tab.outline(ui));
                ctx.memory_mut(|m| m.request_focus(id));
            },
        );
        (tab.outline_query.clone(), tab.outline_y, tab.highlighted)
    };
    let (_, y, _) = render(vec![]);
    assert!(y > 0.);
    assert_eq!(
        render(vec![Event::Text("s".into())]),
        ("s".into(), 0., Some(target))
    );
    assert_eq!(
        render(vec![Event::Key {
            key: Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE
        }]),
        (String::new(), y, Some(target))
    );
}

#[test]
fn changing_palette_refreshes_editor_colors_without_resetting_edits_or_scroll() {
    for mode in [Mode::Source, Mode::Edit] {
        let ctx = Context::default();
        let mut t = Tab::new(File::local("sample.md"), "body text\n".repeat(240));
        t.continuous = true;
        t.switch(mode);
        let mut media = Media::default();
        let mut paint = |t: &mut Tab, name: &str| {
            let cfg = crate::settings::Settings {
                light_palette: name.into(),
                ..Default::default()
            };
            apply_theme(&ctx, &cfg);
            for _ in 0..3 {
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(850., 560.))),
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default().show(ctx, |ui| {
                            t.body(ui, &mut media, 16.);
                        });
                    },
                );
            }
            let (_, g) = t.layout_cache.as_ref().unwrap();
            let rendered = g.job.sections[0].format.color;
            assert_eq!(rendered, selected_palette(&cfg, cfg.dark).colors.text);
            rendered
        };
        paint(&mut t, "classic");
        let e = t.edit.as_mut().unwrap();
        e.value.push_str("unsaved");
        let id = e.id;
        t.restore = Some(610.);
        let before = paint(&mut t, "paper");
        let y = t.offsets[mode as usize];
        assert!(y > 0.);
        let after = paint(&mut t, "celadon");
        assert_ne!(before, after);
        assert_eq!(y, t.offsets[mode as usize]);
        let e = t.edit.as_ref().unwrap();
        assert_eq!(e.id, id);
        assert!(e.value.ends_with("unsaved") && t.dirty());
    }
}

// Inspect what egui actually painted. ScrollArea corrects its stored offset
// after painting, so the final offset alone cannot catch a one-frame bounce.
fn outline_frame(ctx: &Context, tab: &mut Tab, height: f32) -> Vec<(usize, i32)> {
    let out = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(920., height))),
            ..Default::default()
        },
        |ctx| {
            SidePanel::right("outline").show(ctx, |ui| tab.outline(ui));
        },
    );
    out.shapes
        .iter()
        .filter_map(|s| {
            let Shape::Text(t) = &s.shape else {
                return None;
            };
            let n = t.galley.text().strip_prefix("Row")?.parse().ok()?;
            let center = t.pos + t.galley.size() * 0.5;
            s.clip_rect
                .contains(center)
                .then_some((n, center.y.round() as i32))
        })
        .collect()
}

fn outline_document(count: usize) -> (Context, Tab) {
    let ctx = Context::default();
    let mut t = Tab::new(
        File::local("manual.md"),
        (1..=count)
            .map(|n| format!("# {n}. Row{n}\n\nText\n\n"))
            .collect(),
    );
    assert_eq!(t.doc.toc.len(), count);
    for _ in 0..2 {
        outline_frame(&ctx, &mut t, 480.);
    }
    (ctx, t)
}

#[test]
fn outline_keeps_visible_rows_stationary_when_chapters_change() {
    let (ctx, mut t) = outline_document(80);
    let initial = outline_frame(&ctx, &mut t, 480.);
    assert!(initial.len() >= 10);
    for idx in [7, 8, 7, 1, 9] {
        t.current = t.doc.toc[idx].block;
        let painted = outline_frame(&ctx, &mut t, 480.);
        assert_eq!(t.highlighted, Some(t.current));
        assert_eq!(painted, initial, "chapter {}", idx + 1);
    }
}

#[test]
fn outline_short_list_never_moves_even_for_the_last_chapter() {
    let (ctx, mut t) = outline_document(8);
    let initial = outline_frame(&ctx, &mut t, 480.);
    assert_eq!(initial.len(), 8);
    t.current = t.doc.toc[7].block;
    let first = outline_frame(&ctx, &mut t, 480.);
    let next = outline_frame(&ctx, &mut t, 480.);
    assert_eq!(first, next);
    assert_eq!(first, initial);
}

#[test]
fn outline_last_chapter_has_no_overshoot_on_first_paint_or_resize() {
    for scale in [1., 1.25, 1.5] {
        let (ctx, mut t) = outline_document(80);
        ctx.set_pixels_per_point(scale);
        outline_frame(&ctx, &mut t, 480.);
        t.jump(t.doc.toc[79].block);
        for height in [480., 720.] {
            let first = outline_frame(&ctx, &mut t, height);
            let next = outline_frame(&ctx, &mut t, height);
            assert_eq!(first, next);
            let &(last, y) = first.last().unwrap();
            assert_eq!(last, 80);
            assert!(height - (y as f32) < 50., "last row at {y}");
        }
    }
}

#[test]
fn outline_reveals_offscreen_chapters_and_stays_put_in_both_directions() {
    let (ctx, mut t) = outline_document(535);
    for idx in [39, 116, 52, 319, 180] {
        t.current = t.doc.toc[idx].block;
        let first = outline_frame(&ctx, &mut t, 480.);
        let at = first
            .iter()
            .position(|&(num, _)| num == idx + 1)
            .expect("active title visible");
        let fraction = at as f32 / first.len() as f32;
        assert!((0.25..0.5).contains(&fraction), "active row at {fraction}");
        for nearby in [idx + 1, idx, idx - 1] {
            t.current = t.doc.toc[nearby].block;
            assert_eq!(outline_frame(&ctx, &mut t, 480.), first);
            assert_eq!(t.highlighted, Some(t.current));
        }
    }
}

#[test]
fn outline_wheel_reading_and_clicks_keep_visible_titles_in_place() {
    let (ctx, mut t) = outline_document(80);
    let mut media = Media::default();
    let mut render = |t: &mut Tab, events| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(920., 480.))),
                events,
                ..Default::default()
            },
            |ctx| {
                SidePanel::right("outline").show(ctx, |ui| t.outline(ui));
                CentralPanel::default().show(ctx, |ui| {
                    t.body(ui, &mut media, 16.);
                });
            },
        )
    };
    // The right panel is painted before body() advances the visible block.
    render(&mut t, vec![]);
    let mut seen = std::collections::HashSet::new();
    for i in 0..46 {
        let pointer = t.viewport.center();
        let events = if i < 6 {
            vec![
                Event::PointerMoved(pointer),
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., -93.),
                    modifiers: Modifiers::NONE,
                },
            ]
        } else {
            vec![]
        };
        render(&mut t, events);
        seen.insert(t.highlighted);
        assert_eq!(t.outline_y, 0., "avoidable move at frame {i}");
    }
    assert!(seen.len() >= 3);
    let out = render(&mut t, vec![]);
    let pos = out
        .shapes
        .iter()
        .find_map(|s| {
            let Shape::Text(text) = &s.shape else {
                return None;
            };
            (text.galley.text() == "Row10").then(|| text.pos + text.galley.size() * 0.5)
        })
        .unwrap();
    let click = |pos| {
        [true, false].map(|pressed| {
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]
        })
    };
    for events in click(pos) {
        render(&mut t, events);
    }
    render(&mut t, vec![]);
    assert_eq!(t.highlighted, Some(t.doc.toc[9].block));
    assert_eq!(t.outline_y, 0.);

    // Scrolling just the sidebar must not change the document or snap back.
    let chapter = t.current;
    render(
        &mut t,
        vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., -630.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    for _ in 0..45 {
        render(&mut t, vec![]);
    }
    assert_eq!(t.current, chapter);
    assert!(t.outline_y > 400.);
    // Explicitly locate the current chapter using the top-right control.
    for events in click(pos2(885., 24.)) {
        render(&mut t, events);
    }
    render(&mut t, vec![]);
    assert_eq!(t.current, chapter);
    assert!(
        (100.0..180.0).contains(&t.outline_y),
        "locate offset {}",
        t.outline_y
    );
}

#[test]
fn outline_filter_shrinking_to_a_short_list_never_flashes() {
    let (ctx, mut t) = outline_document(80);
    t.jump(t.doc.toc[79].block);
    outline_frame(&ctx, &mut t, 480.);
    assert!(t.outline_y > 0.);
    // Lowercase query distinguishes the search field from the painted title.
    t.outline_query = "row80".into();
    t.filter_outline();
    let first = outline_frame(&ctx, &mut t, 480.);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].0, 80);
    assert_eq!(first, outline_frame(&ctx, &mut t, 480.));
    assert_eq!(t.outline_y, 0.);
}
