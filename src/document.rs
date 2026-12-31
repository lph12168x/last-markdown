use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use regex::Regex;
use std::{collections::HashMap, ops::Range, sync::LazyLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admonition {
    Tip,
    Warning,
    Danger,
    Info,
    Details,
}

pub enum Kind {
    Text,
    Title(u8),
    Code(String),
    Picture(String),
    Rule,
    Row(Vec<String>, bool),
}
pub struct Run {
    pub range: Range<usize>,
    pub style: u8,
    pub link: Option<String>,
}
pub struct Block {
    pub line: usize,
    pub kind: Kind,
    pub text: String,
    pub runs: Vec<Run>,
    pub indent: usize,
    pub quote: bool,
    pub admonition: Option<Admonition>,
    pub admonition_title: bool,
}
impl Block {
    fn new(line: usize) -> Self {
        Self {
            line,
            kind: Kind::Text,
            text: String::new(),
            runs: Vec::new(),
            indent: 0,
            quote: false,
            admonition: None,
            admonition_title: false,
        }
    }
    fn add(&mut self, t: &str, style: u8, link: Option<&String>) {
        let start = self.text.len();
        self.text.push_str(t);
        self.runs.push(Run {
            range: start..self.text.len(),
            style,
            link: link.cloned(),
        });
    }
    fn prose(&mut self, text: &str, style: u8) {
        // Most text events (including large handbooks) have no possible
        // inline substitutions. Avoid regex work and temporary strings there.
        if !text
            .bytes()
            .any(|c| matches!(c, b'.' | b':' | b'@' | b'-' | b'"' | b'\'' | b'('))
        {
            self.add(text, style, None);
            return;
        }
        let mut pos = 0;
        for m in INLINE.find_iter(text) {
            let token = m.as_str();
            let prev = text[..m.start()]
                .chars()
                .next_back()
                .or_else(|| self.text.chars().next_back());
            let next = text[m.end()..].chars().next();
            let plain = match token {
                "---" => "—",
                "--" if prev.is_none_or(char::is_whitespace)
                    && next.is_none_or(char::is_whitespace) =>
                {
                    "–"
                }
                "--" => continue,
                "..." => "…",
                "+-" => "±",
                "(c)" | "(C)" => "©",
                "(r)" | "(R)" => "®",
                t if t.eq_ignore_ascii_case("(tm)") => "™",
                "\"" | "'" => {
                    let opening =
                        prev.is_none_or(|c| c.is_whitespace() || "([{（【「《—".contains(c));
                    match (token, opening) {
                        ("\"", true) => "“",
                        ("\"", false) => "”",
                        (_, true) => "‘",
                        _ => "’",
                    }
                }
                _ => {
                    if prev.is_some_and(|c| c.is_ascii_alphanumeric() || "_@/".contains(c)) {
                        continue;
                    }
                    let url = trim_link(token);
                    if url.is_empty() {
                        continue;
                    }
                    let (prefix, body) = if let Some((scheme, rest)) = url.split_once("://") {
                        if rest.is_empty() {
                            continue;
                        }
                        (
                            if scheme.eq_ignore_ascii_case("https") {
                                "https://"
                            } else {
                                "http://"
                            },
                            rest,
                        )
                    } else if url.split('/').next().is_some_and(|part| part.contains('@')) {
                        ("mailto:", url)
                    } else {
                        ("http://", url)
                    };
                    if pos < m.start() {
                        self.add(&text[pos..m.start()], style, None);
                    }
                    self.add(url, style, Some(&format!("{prefix}{body}")));
                    pos = m.start() + url.len();
                    continue;
                }
            };
            if pos < m.start() {
                self.add(&text[pos..m.start()], style, None);
            }
            self.add(plain, style, None);
            pos = m.end();
        }
        if pos < text.len() {
            self.add(&text[pos..], style, None);
        }
    }
    fn internal_label(&self) -> String {
        self.runs
            .iter()
            .filter(|r| r.link.as_ref().is_some_and(|l| l.starts_with('#')))
            .map(|r| &self.text[r.range.clone()])
            .collect()
    }
    pub fn image(&self) -> Option<&str> {
        match &self.kind {
            Kind::Picture(url) => Some(url),
            _ => None,
        }
    }
    fn estimate(&self, cols: usize) -> f32 {
        let lines = (self.text.len().div_ceil(cols * 2)).max(1) as f32;
        match &self.kind {
            Kind::Title(n) => {
                if *n < 3 {
                    55.
                } else {
                    40.
                }
            }
            Kind::Picture(_) => 190.,
            Kind::Code(lang) if lang == "mermaid" => 220.,
            Kind::Row(_, _) => lines * 32. + 16.,
            Kind::Code(_) => self.text.lines().count() as f32 * 19. + 28.,
            Kind::Rule => 18.,
            Kind::Text => lines * 24. + 10.,
        }
    }
}
pub struct Section {
    pub level: usize,
    pub block: usize,
}
#[derive(Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub toc: Vec<Section>,
    pub anchors: HashMap<String, usize>,
    pub lines: Vec<usize>,
    pub offsets: Vec<f32>,
    pub width: f32,
}
// Link targets are recognized before typographic substitutions, so a URL
// containing "--" or periods never changes. Explicit Markdown links and code
// bypass this step entirely.
static INLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)(?:https?://|www\.)[^\s<>"'，。；：、！？“”‘’（）【】《》]+"#,
        r"|[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}",
        r"|(?:[a-z0-9-]+\.)+(?:com|org|net|io|dev|cn|edu|gov|info|app|co|ai|me|tech|xyz)\b",
        r#"(?:[/:?#][^\s<>"'，。；：、！？“”‘’（）【】《》]*)?"#,
        r#"|---|--|\.\.\.|\+-|\((?:c|r|tm)\)|["']"#,
    ))
    .unwrap()
});

fn trim_link(token: &str) -> &str {
    let mut result = token.trim_end_matches(['.', ',', ';', ':', '!', '?']);
    for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
        if result.ends_with(close) {
            let excess = result
                .matches(close)
                .count()
                .saturating_sub(result.matches(open).count());
            let trim = result.len() - result.trim_end_matches(close).len();
            result = &result[..result.len() - excess.min(trim)];
        }
    }
    result
}
static HTML_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)^<img\s+(?:[^>]*?\s)?src\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s"'<>]+))"#)
        .unwrap()
});
static HTML_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)^<a\s+(?:[^>]*?\s)?href\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s"'<>]+))"#).unwrap()
});
fn attribute<'a>(re: &Regex, html: &'a str) -> Option<&'a str> {
    re.captures(html)?
        .iter()
        .skip(1)
        .flatten()
        .next()
        .map(|m| m.as_str())
}
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+(?:[.．]\d+)*").unwrap());
static CAPTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:图表?|表|插图|附图|附表|fig(?:ure)?\.?|table)\s*(?:[:：]|(?:[A-Z]\s*[-–—.．]?\s*)?\d)").unwrap()
});
static UNIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:[kmg]?hz|[kmgt]?b(?:it|ps)?|gb/s|gt/s)(?:[^a-z]|$)").unwrap()
});
// Exported manuals sometimes prefix a numbered caption with a second
// number from a generated list. Use the same rule for headings and links.
fn is_caption(mut text: &str) -> bool {
    while let Some(number) = NUMBER.find(text) {
        let rest = &text[number.end()..];
        let Some(separator) = rest.chars().next() else {
            return false;
        };
        if !separator.is_whitespace() && !".．、)）".contains(separator) {
            return false;
        }
        text = rest[separator.len_utf8()..].trim_start();
    }
    CAPTION.is_match(text)
}
pub fn section(text: &str) -> Option<usize> {
    let text = text.trim();
    let num = NUMBER.find(text)?.as_str();
    let rest = &text[num.len()..];
    let c = rest.chars().next()?;
    let title = if c.is_whitespace() {
        rest.trim()
    } else if ".．、)）".contains(c) {
        rest[c.len_utf8()..].trim()
    } else {
        return None;
    };
    if title.is_empty()
        || title.starts_with(['-', '–', '—'])
        || is_caption(title)
        || c.is_whitespace() && UNIT.is_match(title)
    {
        return None;
    }
    Some(1 + num.matches(['.', '．']).count())
}
pub fn slug(t: &str) -> String {
    t.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '-')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase()
}
fn push(blocks: &mut Vec<Block>, b: &mut Block) {
    if !b.text.trim().is_empty() || !matches!(b.kind, Kind::Text) {
        let line = b.line;
        blocks.push(std::mem::replace(b, Block::new(line)));
    }
}
struct Marker<'a> {
    line: usize,
    kind: Option<Admonition>,
    title: Option<&'a str>,
}

// Mask only the marker lines in a temporary parsing buffer. Preserving byte
// lengths keeps source offsets, link definitions and CRLF editing intact.
fn containers(s: &str, options: Options) -> (std::borrow::Cow<'_, str>, Vec<Marker<'_>>) {
    if !s.contains(":::") {
        return (s.into(), vec![]);
    }
    let mut protected = Parser::new_ext(s, options)
        .into_offset_iter()
        .filter_map(|(ev, r)| {
            matches!(
                ev,
                Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock) | Event::Code(_)
            )
            .then_some(r)
        })
        .peekable();
    let mut markers = Vec::new();
    let mut stack: Vec<(usize, Admonition)> = Vec::new();
    let mut masked = None;
    let mut offset = 0;
    for (line, raw) in s.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += raw.len();
        let row = raw.trim_end_matches(['\r', '\n']);
        let text = row.trim_start_matches(' ');
        if row.len() - text.len() > 3 || !text.starts_with(":::") {
            continue;
        }
        let pos = start + row.len() - text.len();
        while protected.peek().is_some_and(|r| r.end <= pos) {
            protected.next();
        }
        if protected.peek().is_some_and(|r| r.contains(&pos)) {
            continue;
        }
        let info = text.trim_start_matches(':');
        let width = text.len() - info.len();
        let info = info.trim();
        let title = if info.is_empty() {
            if !stack.last().is_some_and(|(n, _)| width >= *n) {
                continue;
            }
            stack.pop();
            None
        } else {
            let (name, title) = info.split_once(char::is_whitespace).unwrap_or((info, ""));
            let (kind, default) = match name {
                "tip" => (Admonition::Tip, "TIP"),
                "warning" => (Admonition::Warning, "WARNING"),
                "danger" => (Admonition::Danger, "DANGER"),
                "info" => (Admonition::Info, "INFO"),
                "details" => (Admonition::Details, "DETAILS"),
                _ => continue,
            };
            stack.push((width, kind));
            Some(if title.is_empty() {
                default
            } else {
                title.trim()
            })
        };
        markers.push(Marker {
            line,
            kind: stack.last().map(|&(_, k)| k),
            title,
        });
        masked.get_or_insert_with(|| s.as_bytes().to_owned())[start..start + row.len()].fill(b' ');
    }
    (
        masked
            .map(|bytes| String::from_utf8(bytes).unwrap().into())
            .unwrap_or_else(|| s.into()),
        markers,
    )
}

fn apply_containers(blocks: &mut Vec<Block>, markers: Vec<Marker<'_>>) {
    if markers.is_empty() {
        return;
    }
    let mut source = std::mem::take(blocks).into_iter().peekable();
    blocks.reserve(source.len() + markers.len());
    let mut current = None;
    for m in markers {
        while source.peek().is_some_and(|b| b.line < m.line) {
            let mut block = source.next().unwrap();
            block.admonition = current;
            blocks.push(block);
        }
        current = m.kind;
        if let Some(title) = m.title {
            let mut block = Block::new(m.line);
            block.admonition = current;
            block.admonition_title = true;
            block.add(title, 1, None);
            blocks.push(block);
        }
    }
    for mut block in source {
        block.admonition = current;
        blocks.push(block);
    }
}

impl Document {
    pub fn parse(s: &str) -> Self {
        let mut d = Self::default();
        d.lines.push(0);
        d.lines.extend(s.match_indices('\n').map(|(i, _)| i + 1));
        let mut b = Block::new(0);
        let (mut style, mut quote, mut link, mut image) = (0u8, 0usize, None, false);
        let mut lists: Vec<Option<u64>> = vec![];
        let mut cells = Vec::new();
        let mut in_row = false;
        let mut head = false;
        let mut in_code = false;
        let mut html_style = 0;
        let mut html_link = None;
        let options =
            Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
        let (markdown, markers) = containers(s, options);
        let parser = Parser::new_ext(&markdown, options);
        let mut events = pulldown_cmark::TextMergeWithOffset::new(parser.into_offset_iter());
        while let Some((ev, r)) = events.next() {
            let line = d.lines.partition_point(|x| *x <= r.start).saturating_sub(1);
            if b.text.is_empty() && !in_code {
                b.line = line;
            }
            match ev {
                Event::Start(t) => match t {
                    Tag::HtmlBlock => {
                        // Individual Html events may contain just one line. Only
                        // render an SVG that occupies the entire block.
                        let svg = s[r].trim();
                        if svg.strip_prefix("<svg").is_some_and(|rest| {
                            (rest.starts_with('>') || rest.starts_with(char::is_whitespace))
                                && rest.ends_with("</svg>")
                        }) {
                            use base64::{engine::general_purpose::STANDARD, Engine};
                            push(&mut d.blocks, &mut b);
                            b.line = line;
                            // Base64 keeps literal percent escapes and UTF-8 intact.
                            let mut url = String::from("data:image/svg+xml;base64,");
                            STANDARD.encode_string(svg, &mut url);
                            b.kind = Kind::Picture(url);
                            push(&mut d.blocks, &mut b);
                            events.find(|(e, _)| matches!(e, Event::End(TagEnd::HtmlBlock)));
                        }
                    }
                    Tag::Heading { level, .. } => {
                        push(&mut d.blocks, &mut b);
                        b.line = line;
                        b.kind = Kind::Title(level as u8);
                    }
                    Tag::BlockQuote(_) => quote += 1,
                    Tag::List(n) => lists.push(n),
                    Tag::Item => {
                        push(&mut d.blocks, &mut b);
                        b.line = line;
                        b.indent = lists.len();
                        if let Some(Some(n)) = lists.last_mut() {
                            b.add(&format!("{}. ", *n), 1, None);
                            *n += 1
                        } else {
                            b.add("•  ", 0, None)
                        }
                    }
                    Tag::Image { dest_url, .. } => {
                        push(&mut d.blocks, &mut b);
                        b.line = line;
                        b.kind = Kind::Picture(dest_url.to_string());
                        image = true;
                    }
                    Tag::Link {
                        dest_url,
                        link_type,
                        ..
                    } => {
                        link = Some(if link_type == pulldown_cmark::LinkType::Email {
                            format!("mailto:{dest_url}")
                        } else {
                            dest_url.to_string()
                        })
                    }
                    Tag::CodeBlock(k) => {
                        b.kind = Kind::Code(match k {
                            CodeBlockKind::Fenced(x) => {
                                x.split_whitespace().next().unwrap_or("").to_owned()
                            }
                            _ => String::new(),
                        });
                        in_code = true;
                    }
                    Tag::TableHead | Tag::TableRow => {
                        head = matches!(t, Tag::TableHead);
                        cells.clear();
                        in_row = true;
                    }
                    Tag::Strong => style |= 1,
                    Tag::Emphasis => style |= 2,
                    Tag::Strikethrough => style |= 8,
                    _ => {}
                },
                Event::End(t) => match t {
                    TagEnd::BlockQuote(_) => quote = quote.saturating_sub(1),
                    TagEnd::Item
                    | TagEnd::Paragraph
                    | TagEnd::Heading(_)
                    | TagEnd::CodeBlock
                    | TagEnd::Image => {
                        html_style = 0;
                        html_link = None;
                        b.quote = quote > 0;
                        in_code = false;
                        image = false;
                        push(&mut d.blocks, &mut b);
                    }
                    TagEnd::List(_) => {
                        lists.pop();
                    }
                    TagEnd::TableCell => {
                        cells.push(std::mem::take(&mut b.text));
                        b.runs.clear();
                    }
                    TagEnd::TableRow | TagEnd::TableHead => {
                        in_row = false;
                        b.text = cells.join("  ");
                        b.kind = Kind::Row(std::mem::take(&mut cells), head);
                        push(&mut d.blocks, &mut b);
                    }
                    TagEnd::Strong => style &= !1,
                    TagEnd::Emphasis => style &= !2,
                    TagEnd::Strikethrough => style &= !8,
                    TagEnd::Link => link = None,
                    _ => {}
                },
                Event::Text(t) => {
                    if !image {
                        let style = style | html_style;
                        let target = link.as_ref().or(html_link.as_ref());
                        if in_code || target.is_some() || style & 4 != 0 {
                            b.add(&t, style, target);
                        } else {
                            b.prose(&t, style);
                        }
                    }
                }
                Event::Code(t) => b.add(&t, style | 4, link.as_ref()),
                Event::SoftBreak => b.add(" ", style, link.as_ref()),
                Event::HardBreak => b.add("\n", style, link.as_ref()),
                Event::Html(x) | Event::InlineHtml(x) => {
                    // Recognize a small set of inline semantics, never execute HTML.
                    let tag = x.trim();
                    let name = tag
                        .trim_start_matches('<')
                        .split([' ', '\t', '\n', '>'])
                        .next()
                        .unwrap_or_default()
                        .trim_end_matches('/')
                        .to_ascii_lowercase();
                    match name.as_str() {
                        "br" => b.add("\n", style | html_style, None),
                        "b" | "strong" => html_style |= 1,
                        "/b" | "/strong" => html_style &= !1,
                        "i" | "em" => html_style |= 2,
                        "/i" | "/em" => html_style &= !2,
                        "code" => html_style |= 4,
                        "/code" => html_style &= !4,
                        "del" | "s" | "strike" => html_style |= 8,
                        "/del" | "/s" | "/strike" => html_style &= !8,
                        "a" => {
                            html_link = attribute(&HTML_LINK, tag)
                                .filter(|url| {
                                    url.starts_with('#')
                                        || url.starts_with("https://")
                                        || url.starts_with("http://")
                                        || url.starts_with("mailto:")
                                })
                                .map(str::to_owned)
                        }
                        "/a" => html_link = None,
                        "img" if !in_row => {
                            if let Some(url) = attribute(&HTML_IMAGE, tag) {
                                push(&mut d.blocks, &mut b);
                                b.kind = Kind::Picture(url.into());
                                push(&mut d.blocks, &mut b);
                            }
                        }
                        _ => {}
                    }
                }
                Event::Rule => {
                    b.kind = Kind::Rule;
                    push(&mut d.blocks, &mut b)
                }
                Event::TaskListMarker(done) => b.add(if done { "☑ " } else { "☐ " }, style, None),
                _ => {}
            }
        }
        push(&mut d.blocks, &mut b);
        apply_containers(&mut d.blocks, markers);
        // Only collapse a generated list of internal links under a Contents heading.
        let mut keep = vec![true; d.blocks.len()];
        for (i, blk) in d.blocks.iter().enumerate() {
            if !matches!(blk.kind, Kind::Title(_))
                || !matches!(
                    blk.text.to_lowercase().as_str(),
                    "contents"
                        | "目录"
                        | "table of contents"
                        | "contents（目录）"
                        | "目录（contents）"
                )
            {
                continue;
            }
            let mut numbered = Vec::new();
            let mut all_captions = true;
            for item in &d.blocks[i + 1..] {
                if item.indent == 0 {
                    break;
                }
                let link_text = item.internal_label();
                let label = link_text.trim();
                if !item
                    .runs
                    .iter()
                    .any(|r| r.link.as_ref().is_some_and(|l| l.starts_with('#')))
                    || item
                        .runs
                        .iter()
                        .skip(1)
                        .any(|r| r.link.is_none() && !item.text[r.range.clone()].trim().is_empty())
                {
                    numbered.clear();
                    break;
                }
                all_captions &= is_caption(label);
                numbered.push(section(label).is_some());
            }
            if !numbered.is_empty() && (numbered.contains(&true) || all_captions) {
                keep[i + 1..i + 1 + numbered.len()].copy_from_slice(&numbered)
            }
        }
        let mut k = 0;
        d.blocks.retain(|_| {
            k += 1;
            keep[k - 1]
        });
        let mut used = HashMap::<String, usize>::new();
        for (i, b) in d.blocks.iter().enumerate() {
            if let Kind::Title(_) = b.kind {
                if let Some(level) = section(&b.text) {
                    d.toc.push(Section { level, block: i });
                }
                let base = slug(&b.text);
                let next = used.entry(base.clone()).or_default();
                let mut id = base.clone();
                while d.anchors.contains_key(&id) {
                    *next += 1;
                    id = format!("{base}-{next}");
                }
                d.anchors.insert(id, i);
            }
        }
        d.layout(800.);
        d
    }
    pub fn layout(&mut self, width: f32) {
        if (self.width - width).abs() < 1. {
            return;
        }
        self.width = width;
        self.offsets.clear();
        self.offsets.push(0.);
        for b in &self.blocks {
            self.offsets
                .push(self.offsets.last().unwrap() + b.estimate((width / 8.).max(10.) as usize));
        }
    }
    pub fn at(&self, y: f32) -> usize {
        self.offsets
            .partition_point(|p| *p <= y)
            .saturating_sub(1)
            .min(self.blocks.len().saturating_sub(1))
    }
    /// Links in a contents list are destinations, not reading positions.
    /// Front matter has no active numbered heading.
    pub fn active_section(&self, block: usize) -> Option<usize> {
        self.toc
            .partition_point(|s| s.block <= block)
            .checked_sub(1)
    }
    /// For callers that need a zero-based position even before chapter one.
    pub fn section_at(&self, block: usize) -> usize {
        self.active_section(block).unwrap_or(0)
    }
    pub fn at_line(&self, line: usize) -> usize {
        self.blocks
            .partition_point(|b| b.line <= line)
            .saturating_sub(1)
    }
    pub fn adjust(&mut self, first: usize, heights: &[f32]) {
        let mut diff = 0.;
        for (k, &h) in heights.iter().enumerate() {
            let i = first + k;
            let old = self.offsets[i + 1];
            let new = self.offsets[i] + h;
            diff = new - old;
            self.offsets[i + 1] = new;
        }
        if diff.abs() > 0.1 {
            for y in &mut self.offsets[first + heights.len() + 1..] {
                *y += diff;
            }
        }
    }
}
#[cfg(test)]
#[path = "../tests/unit/document.rs"]
mod tests;
