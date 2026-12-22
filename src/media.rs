use crate::backend::{File, Res};
use eframe::egui::{self, ColorImage, TextureHandle};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
    time::{Duration, Instant},
};

pub fn picture(path: &str) -> bool {
    matches!(
        path.rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "svg" | "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico"
    )
}
pub fn pixels(file: &File, diagram: Option<&str>) -> Res<ColorImage> {
    let embedded = file.path.strip_prefix("data:image/");
    let bytes = || -> Res<Vec<u8>> {
        if let Some(src) = embedded {
            let (info, encoded) = src.split_once(',').ok_or("无效的内嵌图片")?;
            if encoded.len() > 24 * 1024 * 1024 {
                return Err("内嵌图片过大".into());
            }
            if info.ends_with(";base64") {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|e| e.to_string())
            } else {
                Ok(percent_encoding::percent_decode_str(encoded).collect())
            }
        } else {
            file.read()
        }
    };
    if diagram.is_some()
        || embedded.is_some_and(|s| s.starts_with("svg+xml"))
        || (embedded.is_none() && file.path.to_lowercase().ends_with(".svg"))
    {
        let data = if let Some(source) = diagram {
            mermaid_rs_renderer::render(source)
                .map_err(|e| e.to_string())?
                .into_bytes()
        } else {
            bytes()?
        };
        let mut options = resvg::usvg::Options::default();
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        options.fontdb_mut().load_system_fonts();
        let tree = resvg::usvg::Tree::from_data(&data, &options).map_err(|e| e.to_string())?;
        let size = tree.size();
        let scale = (1800. / size.width().max(size.height())).min(2.);
        let mut px = resvg::tiny_skia::Pixmap::new(
            (size.width() * scale).ceil() as u32,
            (size.height() * scale).ceil() as u32,
        )
        .ok_or("无效 SVG")?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut px.as_mut(),
        );
        return Ok(ColorImage::from_rgba_premultiplied(
            [px.width() as _, px.height() as _],
            px.data(),
        ));
    }
    let bytes = bytes()?;
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let img = if img.width().max(img.height()) > 2400 {
        img.thumbnail(2400, 2400)
    } else {
        img
    }
    .into_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}

struct Request {
    key: String,
    file: File,
    diagram: Option<String>,
    ctx: egui::Context,
}
struct Cached {
    texture: Res<TextureHandle>,
    used: Instant,
}
pub struct Media {
    pub syntax: crate::syntax::Cache,
    tx: mpsc::SyncSender<Request>,
    rx: mpsc::Receiver<(String, Res<ColorImage>)>,
    pending: HashSet<String>,
    cache: HashMap<String, Cached>,
    seen: HashMap<String, Instant>,
    bytes: usize,
}
impl Default for Media {
    fn default() -> Self {
        let (tx, jobs) = mpsc::sync_channel::<Request>(4);
        let (done, rx) = mpsc::channel();
        let jobs = std::sync::Arc::new(std::sync::Mutex::new(jobs));
        for _ in 0..3 {
            let jobs = jobs.clone();
            let done = done.clone();
            std::thread::spawn(move || loop {
                let req = jobs.lock().unwrap().recv();
                let Ok(req) = req else { break };
                let result = std::panic::catch_unwind(|| pixels(&req.file, req.diagram.as_deref()))
                    .unwrap_or_else(|_| Err("图片解码失败".into()));
                if done.send((req.key, result)).is_err() {
                    break;
                }
                req.ctx.request_repaint();
            });
        }
        Self {
            syntax: Default::default(),
            tx,
            rx,
            pending: HashSet::new(),
            cache: HashMap::new(),
            seen: HashMap::new(),
            bytes: 0,
        }
    }
}
impl Media {
    pub fn poll(&mut self, ctx: &egui::Context) {
        // Limit uploads so a batch of decoded SSH images cannot stall one frame.
        if let Ok((key, img)) = self.rx.try_recv() {
            self.pending.remove(&key);
            let texture = img.map(|img| {
                self.bytes += img.pixels.len() * 4;
                ctx.load_texture(&key, img, egui::TextureOptions::LINEAR)
            });
            self.cache.insert(
                key,
                Cached {
                    texture,
                    used: Instant::now(),
                },
            );
            while self.bytes > 96 * 1024 * 1024 || self.cache.len() > 128 {
                let Some(key) = self
                    .cache
                    .iter()
                    .min_by_key(|(_, v)| v.used)
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                if let Some(Cached {
                    texture: Ok(tex), ..
                }) = self.cache.remove(&key)
                {
                    self.bytes = self.bytes.saturating_sub(tex.size()[0] * tex.size()[1] * 4);
                }
            }
            ctx.request_repaint();
        }
        self.seen.retain(|_, at| at.elapsed().as_secs() < 2);
    }
    pub fn paint(&mut self, ui: &mut egui::Ui, file: &File, diagram: Option<&str>, width: f32) {
        self.paint_inner(ui, file, diagram, width, false);
    }
    pub fn fit(&mut self, ui: &mut egui::Ui, file: &File) {
        self.paint_inner(ui, file, None, ui.available_width(), true);
    }
    fn paint_inner(
        &mut self,
        ui: &mut egui::Ui,
        file: &File,
        diagram: Option<&str>,
        width: f32,
        fit: bool,
    ) {
        use std::hash::{Hash, Hasher};
        let name = if file.path.starts_with("data:image/") {
            "内嵌图片"
        } else {
            file.name()
        };
        let mut key = if file.path.starts_with("data:image/") {
            let mut h = std::hash::DefaultHasher::new();
            file.path.hash(&mut h);
            format!("data:{:x}", h.finish())
        } else {
            file.id()
        };
        if let Some(text) = diagram {
            let mut h = std::hash::DefaultHasher::new();
            text.hash(&mut h);
            key.push_str(&format!(":{}", h.finish()));
        }
        if let Some(cached) = self.cache.get_mut(&key) {
            cached.used = Instant::now();
            match &cached.texture {
                Ok(t) => {
                    let size = t.size_vec2();
                    let max = if fit {
                        (ui.available_height() / size.y).min(1.)
                    } else {
                        1.
                    };
                    let scale = (width / size.x).min(max);
                    ui.add(egui::Image::new((t.id(), size * scale)));
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, format!("{} · {}", name, e));
                }
            }
            return;
        }
        if !self.pending.contains(&key) {
            let since = *self.seen.entry(key.clone()).or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_millis(90)
                && self
                    .tx
                    .try_send(Request {
                        key: key.clone(),
                        file: file.clone(),
                        diagram: diagram.map(String::from),
                        ctx: ui.ctx().clone(),
                    })
                    .is_ok()
            {
                self.pending.insert(key.clone());
                self.seen.remove(&key);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 168.), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 5., ui.visuals().faint_bg_color);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            if diagram.is_some() {
                "Mermaid …"
            } else {
                name
            },
            egui::FontId::proportional(13.),
            ui.visuals().weak_text_color(),
        );
    }
}

#[cfg(test)]
#[path = "../tests/unit/media_embedded.rs"]
mod embedded_tests;
#[cfg(test)]
#[path = "../tests/unit/media.rs"]
mod tests;
