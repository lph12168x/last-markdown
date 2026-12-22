use super::*;
fn draw(t: &mut Tab, ctx: &Context, events: Vec<Event>) {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(790., 480.))),
        events,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        CentralPanel::default().show(ctx, |ui| t.source_view(ui));
    });
}
#[test]
fn jump_moves_the_real_input_caret_to_a_unicode_heading() {
    for mode in [Mode::Edit, Mode::Source] {
        let mut t = Tab::new(
            File::local("jump.md"),
            format!(
                "# 1. 头部\n\n{}# 2. 跳转\n\n{}",
                "abc中文\n".repeat(201),
                "after\n".repeat(40)
            ),
        );
        let ctx = Context::default();
        t.continuous = true;
        t.switch(mode);
        draw(&mut t, &ctx, vec![]);
        t.jump(t.doc.toc[1].block);
        for _ in 0..3 {
            draw(&mut t, &ctx, vec![]);
        }
        draw(&mut t, &ctx, vec![Event::Text("XX测试".into())]);
        t.flush();
        assert!(t.source.contains("XX测试# 2. 跳转"));
    }
}
#[test]
fn search_reads_the_unsaved_buffer_and_scrolls_to_the_second_occurrence() {
    for mode in [Mode::Edit, Mode::Source] {
        let mut t = Tab::new(
            File::local("find.md"),
            format!("needle {}", "中 other ".repeat(1200)),
        );
        let ctx = Context::default();
        t.continuous = true;
        t.switch(mode);
        t.open_find();
        draw(&mut t, &ctx, vec![]);
        t.edit.as_mut().unwrap().value.push_str("needle");
        t.query = "needle".into();
        t.search();
        assert_eq!(t.hits, [0, 0]);
        t.hit = 1;
        t.goto_hit();
        for _ in 0..4 {
            draw(&mut t, &ctx, vec![]);
        }
        assert!(t.offsets[mode as usize] > 500.);
    }
}
