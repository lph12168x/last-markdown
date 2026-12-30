//! Actual eframe process. Keep desktop, network and performance checks opt-in.
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

struct Desktop {
    run: TempDir,
}
impl Desktop {
    fn new() -> Self {
        let out = if let Some(dir) = env::var_os("LAST_MD_TEST_ARTIFACTS") {
            fs::create_dir_all(&dir).unwrap();
            tempfile::Builder::new()
                .prefix("last-md-")
                .tempdir_in(dir)
                .unwrap()
        } else {
            tempfile::tempdir().unwrap()
        };
        Self { run: out }
    }
    fn file(&self, name: &str) -> PathBuf {
        self.run.path().join(name)
    }
    fn sample(&self) -> &'static str {
        let mut data = String::from("# Contents\n\n- [图 1](#pic)\n- [1. Chapter](#1-chapter)\n\n");
        for n in 1..=535 {
            data.push_str(&format!("# {n}. Chapter\n\n###### 图 {n}-1 Caption\n\n"));
            data.push_str(
                &"First paragraph 中文 0123456789 abcdefghijklmnopqrstuvwxyz.\n\n".repeat(15),
            );
        }
        // Keep enough trailing material for a source line to become the very top
        // of the preview. The separate end-of-file test checks clamped scrolling.
        data.push_str(&"final body\n\n".repeat(160));
        fs::write(self.file("sample.md"), data).unwrap();
        "sample.md"
    }
    fn launch(&self, name: &str, args: &[&str]) -> Value {
        let report = format!("{name}.json");
        let error = self.file(&format!("{name}.stderr"));
        let exe = env::var_os("LAST_MD_TEST_EXE")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_last-markdown").into());
        let mut child = Command::new(fs::canonicalize(exe).expect("missing test executable"))
            .current_dir(self.run.path())
            .env_remove("LAST_MD_ASK")
            .env_remove("LAST_MD_PASSPHRASE")
            .arg("--bench")
            .arg(&report)
            .args(args)
            .stderr(Stdio::from(fs::File::create(&error).unwrap()))
            .spawn()
            .unwrap();
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if start.elapsed() > Duration::from_secs(90) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("timeout: {name}");
            }
            thread::sleep(Duration::from_millis(40));
        };
        let raw = fs::read_to_string(self.file(&report)).unwrap_or_default();
        assert!(
            status.success(),
            "{name}: {} {raw}",
            fs::read_to_string(error).unwrap()
        );
        let json: Value = serde_json::from_str(&raw).unwrap_or_else(|_| panic!("{name}: {raw}"));
        if !name.contains("home") {
            assert_eq!(json["empty"], 0, "{name}: {raw}");
        }
        json
    }
    fn screenshot(&self, name: &str) {
        let img = image::open(self.file(name))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .into_rgb8();
        assert!(img.width() >= 600 && img.height() >= 400);
        let (min, max) = img
            .pixels()
            .step_by(37)
            .map(|p| p.0[1])
            .fold((255, 0), |(a, b), x| (a.min(x), b.max(x)));
        assert!(max - min > 60, "blank screenshot {name}");
    }
    fn verify_reading(&self, name: &str, r: &Value) {
        assert_eq!(r["sections"], 535);
        assert!(r["drag_peak"].as_f64().unwrap() > 0.99, "{name}: {r}");
        assert!(r["drag_samples"].as_u64().unwrap() >= 100, "{name}: {r}");
        assert_eq!(r["drag_returned"], true);
        assert!(r["landed"].is_u64());
        assert_eq!(r["landed"], r["last_section"]);
        assert_eq!(r["highlighted"], r["landed"]);
        let toc = fs::read_to_string(self.file(&format!("{name}.json.toc"))).unwrap();
        assert_eq!(toc.lines().count(), 535);
        let mut seen = std::collections::HashSet::new();
        // Independent of the application's section classifier.
        let caption = regex::Regex::new(r"(?i)^(?:图表?|附图|附表|插图|表|fig(?:ure)?\.?|table)\s*(?:[:：]|[A-Z]?\s*[-–—.．]?\s*[0-9])").unwrap();
        for line in toc.lines() {
            let (label, title) = line.split_once(char::is_whitespace).unwrap();
            let key = label.trim_end_matches('.');
            assert!(
                key.split('.').all(|n| n.parse::<usize>().is_ok()) && seen.insert(key),
                "{line}"
            );
            assert!(!caption.is_match(title.trim()), "{line}");
            assert!(!title.trim().is_empty());
        }
        assert_eq!(r["drag_read_jump"].as_array().unwrap().len(), 3);
        assert!(r["first_visible_layout_ms"].as_f64().unwrap() > 0.);
    }
    fn verify_modes(&self, name: &str, r: &Value) {
        let frames = r["transitions"].as_array().unwrap();
        assert_eq!(frames.len(), 8);
        for (i, f) in frames.iter().enumerate() {
            assert_eq!(f["frame"], 469 + i);
            assert_eq!(f["source"], (1..=4).contains(&i));
            assert!(f["visible"].as_u64().unwrap() > 0);
            assert_eq!(f["section"], f["highlight"]);
            assert_eq!(f["block"], f["from_line"]);
        }
        assert_eq!(frames[0]["line"], frames[1]["line"]);
        assert_eq!(frames[1]["line"], frames[2]["line"]);
        assert!(frames[4]["line"].as_u64().unwrap() > frames[1]["line"].as_u64().unwrap());
        for f in &frames[5..] {
            assert_eq!(f["block"], frames[4]["from_line"]);
        }
        for frame in [470, 472, 474, 476] {
            self.screenshot(&format!("{name}.json-{frame}.png"));
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        if env::var_os("LAST_MD_TEST_ARTIFACTS").is_some() {
            self.run.disable_cleanup(true);
            eprintln!("artifacts: {}", self.run.path().display());
        }
    }
}

#[test]
#[ignore = "requires an interactive display or Xvfb"]
fn desktop_wheel_scales_only_line_events() {
    let d = Desktop::new();
    let file = d.sample();
    for (name, expected) in [("wheel-1x", 40.), ("wheel", 120.)] {
        let r = d.launch(name, &[file]);
        assert_eq!(r["sections"], 535);
        assert!(
            (r["scroll_y"].as_f64().unwrap() - expected).abs() < 1.,
            "{r}"
        );
    }
}
#[test]
#[ignore = "requires an interactive display or Xvfb"]
fn desktop_generated_manual_drag_jump_and_source_roundtrip() {
    let d = Desktop::new();
    let name = "snap-source-narrow";
    let r = d.launch(name, &[d.sample()]);
    d.verify_reading(name, &r);
    d.verify_modes(name, &r);
    let toc = fs::read_to_string(d.file(&format!("{name}.json.toc"))).unwrap();
    assert!(toc.lines().eq((1..=535).map(|n| format!("{n}. Chapter"))));
}
#[test]
#[ignore = "requires an interactive display or Xvfb"]
fn desktop_themes_home_and_settings() {
    let d = Desktop::new();
    for name in ["snap-home", "snap-home-dark"] {
        d.launch(name, &[]);
        d.screenshot(&format!("{name}.json.png"));
    }
    let brightness = |name: &str| {
        image::open(d.file(name))
            .unwrap()
            .thumbnail(40, 40)
            .into_luma8()
            .pixels()
            .map(|p| u32::from(p[0]))
            .sum::<u32>()
    };
    assert!(brightness("snap-home.json.png") > brightness("snap-home-dark.json.png"));
    let r = d.launch("snap-settings-dark", &[d.sample()]);
    assert_eq!(r["dialog"]["settings"], true);
    assert!(r["dialog"]["remote_folder"].is_null());
    d.screenshot("snap-settings-dark.json-dialog.png");
}
#[test]
#[ignore = "requires SSH, a display and the specified PCIe reference manual"]
fn pcie_reference_manual_over_ssh() {
    let ssh = env::var("LAST_MD_TEST_SSH").unwrap();
    let manual = env::var("LAST_MD_TEST_MANUAL").unwrap();
    assert!(manual.starts_with('/') && Path::new(&manual).extension().is_some_and(|s| s == "md"));
    let args = ["--ssh", &ssh, &manual];
    let d = Desktop::new();
    let mut outline = None;
    let mut regressions = Vec::new();
    for n in 1..=3 {
        let name = format!("pcie-{n}");
        let r = d.launch(&name, &args);
        d.verify_reading(&name, &r);
        assert_eq!(
            r["lines"], 18642,
            "reference manual changed; check fixture revision"
        );
        let front = r["front_rows"].as_array().unwrap();
        let blocks: std::collections::HashSet<_> =
            front.iter().map(|row| row[0].as_u64().unwrap()).collect();
        assert!(
            blocks.len() >= 80,
            "too few distinct contents rows: {}",
            blocks.len()
        );
        let start_y = front[0][1].as_f64().unwrap();
        for row in front {
            assert_eq!(
                row[1].as_f64().unwrap(),
                start_y,
                "{name}: outline moved at {row}"
            );
            assert!(
                row[2].is_null(),
                "{name}: unexpected active chapter at {row}"
            );
        }
        let toc = fs::read_to_string(d.file(&format!("{name}.json.toc"))).unwrap();
        assert!(toc.lines().last().unwrap().starts_with("11.3 "));
        assert_eq!(outline.get_or_insert_with(|| toc.clone()), &toc);
        let first = r["first_visible_layout_ms"].as_f64().unwrap();
        let mut p95 = 0_f64;
        let mut slow = 0;
        for phase in r["drag_read_jump"].as_array().unwrap() {
            p95 = p95.max(phase["p95_ms"].as_f64().unwrap());
            slow += phase["over_50"].as_u64().unwrap();
        }
        eprintln!("{name}: first layout {first:.2} ms, max P95 {p95:.2} ms, >50 ms: {slow}");
        if first >= 1000. || p95 >= 25. || slow > 0 {
            regressions.push(format!(
                "{name}: first {first:.2} ms, P95 {p95:.2} ms, >50 ms: {slow}, slow samples {}",
                r["slow"]
            ));
        }
    }
    let name = "pcie-snap-source-narrow";
    let r = d.launch(name, &args);
    d.verify_reading(name, &r);
    d.verify_modes(name, &r);
    assert_eq!(r["transitions"][1]["line"], 14884);
    let picker = d.launch("pcie-snap-picker-narrow", &args);
    let parent = manual.rsplit_once('/').unwrap().0;
    let parent = if parent.is_empty() { "/" } else { parent };
    assert_eq!(
        picker["dialog"]["remote_folder"],
        format!("ssh://{ssh}:22{parent}")
    );
    assert_eq!(picker["dialog"]["settings"], false);
    d.screenshot("pcie-snap-picker-narrow.json-dialog.png");
    assert!(
        regressions.is_empty(),
        "performance regression: {regressions:?}"
    );
}

#[test]
#[ignore = "requires a desktop"]
fn desktop_rich_editing_and_dark_ssh_dialog() {
    let d = Desktop::new();
    let input="# 1. 标题\n\n**粗体** and *italic* and ~~deleted~~\n\n## 1.1 次级标题\n\n`code` and [link](https://example.invalid)\n\n> 引用\n\n- 项目\n- [ ] 任务\n";
    fs::write(d.file("sample.md"), input).unwrap();
    let rich = d.launch("snap-rich", &["sample.md"]);
    assert_eq!(rich["rich"], true);
    assert_eq!(rich["sections"], 2);
    d.screenshot("snap-rich.json-dialog.png");
    d.launch("snap-login-narrow-dark", &["sample.md"]);
    d.screenshot("snap-login-narrow-dark.json-dialog.png");
    assert_eq!(fs::read_to_string(d.file("sample.md")).unwrap(), input);
}

#[test]
#[ignore = "requires an interactive display or Xvfb"]
fn desktop_reading_palettes_color_document_and_sidebar() {
    let d = Desktop::new();
    fs::write(
        d.file("palette.md"),
        "# 1. Sample\n\nText with **emphasis** and `code`.\n",
    )
    .unwrap();
    for (name, paper, side) in [
        ("classic", 0xffffff, 0xf6f8fc),
        ("paper", 0xfff6e4, 0xf6ebd4),
        ("celadon", 0xedf8f2, 0xe1f1eb),
        ("mist", 0xf7f3ff, 0xeee9f9),
        ("classic-dark", 0x191d25, 0x151921),
        ("charcoal-dark", 0x131313, 0x0d0d0d),
        ("pine-dark", 0x12241f, 0x0c1c18),
        ("indigo-dark", 0x1b1c36, 0x14162d),
    ] {
        let report = format!("snap-palette-{name}");
        d.launch(&report, &["palette.md"]);
        let img = image::open(d.file(&format!("{report}.json-dialog.png")))
            .unwrap()
            .into_rgb8();
        for (fraction, expected) in [(0.5, paper), (0.94, side)] {
            let x = (img.width() as f32 * fraction) as u32;
            let [r, g, b] = img.get_pixel(x, img.height() * 3 / 4).0;
            assert_eq!(
                u32::from_be_bytes([0, r, g, b]),
                expected,
                "palette {name} at {fraction}"
            );
        }
    }
}

#[test]
#[ignore = "requires an interactive display or Xvfb"]
fn desktop_automatic_theme_and_single_vs_batch_tabs() {
    let d = Desktop::new();
    for file in ["first.md", "second.md"] {
        fs::write(d.file(file), "# 1. Test\n\nRead me").unwrap();
    }
    let single = d.launch("snap-settings-follow-system-narrow", &["first.md"]);
    assert_eq!(single["preview_tab"], true);
    assert_eq!(single["follows_system"], true);
    assert_eq!(
        single["dark"],
        single["system_dark"].as_bool().unwrap_or(false)
    );
    d.screenshot("snap-settings-follow-system-narrow.json-dialog.png");
    let multiple = d.launch("snap-palette-paper", &["first.md", "second.md"]);
    assert_eq!(multiple["preview_tab"], false);
    assert_eq!(multiple["follows_system"], false);
    assert_eq!(multiple["dark"], false);
}
