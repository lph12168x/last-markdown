use super::*;

impl App {
    pub(crate) fn save_test_file(&mut self) {
        self.save(false)
    }
    pub(crate) fn click_test_command(&mut self, command: &str) {
        assert!(self.is_remote());
        let ctx = self.ctx.clone();
        let mut pos = None;
        for i in 0..3 {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.))),
                ..Default::default()
            };
            if i != 0 {
                let pos = pos.expect("open action must be visible");
                input.events.push(Event::PointerMoved(pos));
                input.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: i == 1,
                    modifiers: Modifiers::NONE,
                });
            }
            let out = ctx.run(input, |ctx| {
                TopBottomPanel::top("header")
                    .exact_height(52.)
                    .show(ctx, |ui| self.header(ui));
            });
            for shape in out.shapes {
                if let Shape::Text(t) = shape.shape {
                    if t.galley.text() == command {
                        pos = Some(t.pos + 0.5 * t.galley.size());
                    }
                }
            }
        }
    }
    pub(crate) fn hold_result(&mut self) -> impl FnOnce(&mut Self) + 'static {
        let done = self.rx.recv_timeout(Duration::from_secs(15)).unwrap();
        self.busy -= 1;
        move |app| {
            app.busy += 1;
            done(app);
        }
    }
    pub(crate) fn finish_jobs(&mut self) {
        while self.busy > 0 {
            let done = self.rx.recv_timeout(Duration::from_secs(15)).unwrap();
            done(self)
        }
    }
}
