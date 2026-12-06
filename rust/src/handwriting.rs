//! 99%-realistic handwriting renderer + personal font cloning.
//!
//! Pure Rust: `ab_glyph` vector glyphs drawn with `tiny-skia`, with
//! per-letter slant jitter, baseline wave, ink-pressure variation, natural
//! word spacing, and a light/shadow gradient like a phone photo of paper on
//! a desk. Personal font cloning renders from the user's own glyph crops
//! when a `--font-sample` directory is provided.
//!
//! Honest warning (printed on every generation AND embedded in the PNG
//! tEXt metadata): a printed or photocopied notebook image is immediately
//! recognizable because of the paper shading.

use anyhow::{anyhow, Context, Result};
use ab_glyph::{Font, FontArc, Glyph, Point, PxScale};
use rand::{Rng, SeedableRng};
use rand::rngs::StdRng;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tiny_skia::{
    Color, GradientStop, LinearGradient, Paint, Pixmap, PixmapPaint, Rect,
    SpreadMode, Transform,
};

/// The honest warning, printed on every generation and embedded in PNG metadata.
pub const HANDWRITING_WARNING: &str = "Diqqat! Bu tasvir faqat raqamli yuborish (Telegram/LMS) uchun. Printerdan chiqarsangiz yoki kserokopiya qilsangiz, qog\u{2018}oz soyasi sababli darrov bilinib qoladi.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotebookStyle {
    Lined,
    Grid,
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pen {
    Blue,
    Black,
}

impl Pen {
    pub fn rgb(&self) -> (u8, u8, u8) {
        match self {
            Pen::Blue => (30, 64, 175),
            Pen::Black => (17, 24, 39),
        }
    }
}

pub const PAGE_WIDTH: u32 = 1240;
pub const FONT_SIZE: f32 = 48.0;
const MARGIN_LEFT: f32 = 110.0;
const MARGIN_RIGHT: f32 = 80.0;
const MARGIN_TOP: f32 = 130.0;
const MARGIN_BOTTOM: f32 = 110.0;
const LINE_PITCH: f32 = 96.0;

/// Candidate system fonts, in preference order. A handwriting-style font
/// wins when one is installed; otherwise DejaVu Sans / Liberation Sans.
fn font_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("INKFLOW_FONT") {
        out.push(PathBuf::from(p));
    }
    // Prefer handwriting-style fonts when installed.
    for dir in ["/usr/share/fonts", "/usr/local/share/fonts"] {
        collect_ttf(Path::new(dir), &mut out);
    }
    let mut preferred: Vec<PathBuf> = Vec::new();
    let mut rest: Vec<PathBuf> = Vec::new();
    // Prefer handwriting-style fonts when installed. NOTE: match on full
    // family names only — a bare "script" substring also matches
    // "Inscriptional" (Noto ancient-script fonts), whose Latin glyphs are
    // just .notdef tofu boxes.
    for p in out {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name.contains("handwriting")
            || name.contains("caveat")
            || name.contains("kalam")
            || name.contains("comic")
            || name.contains("chancery")
            || name.contains("cursive")
            || name.contains("patrick-hand")
            || name.contains("shadows-into-light")
            || name.contains("gochi-hand")
            || name.contains("dancing-script")
            || name.contains("nanum-pen")
            || name.contains("sriracha")
        {
            preferred.push(p);
        } else {
            rest.push(p);
        }
    }
    // DejaVu Sans / Liberation Sans first among the rest.
    rest.sort_by_key(|p| {
        let n = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if n.contains("dejavusans") && !n.contains("bold") && !n.contains("mono") {
            0
        } else if n.contains("liberationsans-regular") {
            1
        } else if n.contains("notosans-regular") {
            2
        } else {
            3
        }
    });
    preferred.extend(rest);
    preferred
}

fn collect_ttf(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_ttf(&path, out);
        } else if path.extension().map(|e| e == "ttf" || e == "otf").unwrap_or(false) {
            out.push(path);
        }
    }
}

/// Handwriting font embedded in the binary (SIL OFL 1.1 — see
/// `assets/fonts/OFL.txt`): Caveat, a real cursive handwriting face from
/// Google Fonts. Embedded with `include_bytes!` so handwriting output is
/// cursive on any device with no system-font dependency. The file is the
/// variable font (`Caveat[wght].ttf`); `ab_glyph` renders its default
/// (Regular 400) instance.
const EMBEDDED_FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/Caveat-Regular.ttf");

/// Parse font bytes and apply the Latin-glyph guard: 'A' must map to a
/// real outlined glyph, not .notdef. This guards against fonts without
/// Latin glyphs (e.g. ancient scripts — a bare "script" substring also
/// matched "Inscriptional" Noto fonts whose Latin glyphs are just .notdef
/// tofu boxes) and against a variable font with no usable default instance.
fn font_from_bytes(bytes: Vec<u8>) -> Option<FontArc> {
    let font = FontArc::try_from_vec(bytes).ok()?;
    let a = font.glyph_id('A');
    let missing = font.glyph_id('\0');
    if a == missing {
        return None;
    }
    let glyph = Glyph {
        id: a,
        scale: PxScale::from(FONT_SIZE),
        position: Point { x: 0.0, y: 0.0 },
    };
    let outline = font.outline_glyph(glyph)?;
    if outline.px_bounds().width() > 0.0 && outline.px_bounds().height() > 0.0 {
        Some(font)
    } else {
        None
    }
}

/// The embedded handwriting font, when it parses and passes the guard.
pub fn embedded_font() -> Option<FontArc> {
    font_from_bytes(EMBEDDED_FONT_BYTES.to_vec())
}

pub fn load_system_font() -> Result<FontArc> {
    // 1. Embedded Caveat first: cursive on any device, no system dependency.
    if let Some(font) = embedded_font() {
        return Ok(font);
    }
    // 2. INKFLOW_FONT override / installed system fonts (DejaVu Sans,
    // Liberation Sans, or an installed handwriting face).
    for candidate in font_candidates() {
        if let Ok(bytes) = std::fs::read(&candidate) {
            if let Some(font) = font_from_bytes(bytes) {
                return Ok(font);
            }
        }
    }
    Err(anyhow!(
        "no usable font found: embedded Caveat failed to load and no usable system font found under /usr/share/fonts (looked for DejaVu Sans / Liberation Sans). Set INKFLOW_FONT to a .ttf path."
    ))
}

// ---------------------------------------------------------------------------
// Personal font cloning
// ---------------------------------------------------------------------------

/// One glyph cropped from the user's own handwriting sample.
#[derive(Debug, Clone)]
pub struct SampleGlyph {
    pub alpha: Vec<u8>, // grayscale alpha, row-major
    pub width: u32,
    pub height: u32,
}

pub struct FontSample {
    pub glyphs: HashMap<char, SampleGlyph>,
    pub source_files: usize,
}

fn threshold_mask(img: &image::GrayImage) -> Vec<bool> {
    // Otsu threshold.
    let mut hist = [0u32; 256];
    for p in img.pixels() {
        hist[p.0[0] as usize] += 1;
    }
    let total: u32 = hist.iter().sum();
    let mut sum: u64 = 0;
    for (i, h) in hist.iter().enumerate() {
        sum += i as u64 * *h as u64;
    }
    let mut sum_b: u64 = 0;
    let mut w_b: u32 = 0;
    let mut best_var = -1.0f64;
    let mut thresh = 180u32;
    for (i, h) in hist.iter().enumerate() {
        w_b += *h;
        if w_b == 0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0 {
            break;
        }
        sum_b += i as u64 * *h as u64;
        let m_b = sum_b as f64 / w_b as f64;
        let m_f = (sum - sum_b) as f64 / w_f as f64;
        let var = (w_b as f64) * (w_f as f64) * (m_b - m_f) * (m_b - m_f);
        if var > best_var {
            best_var = var;
            thresh = i as u32;
        }
    }
    img.pixels()
        .map(|p| (p.0[0] as u32) <= thresh)
        .collect()
}

/// Connected-component labelling (4-connectivity) on a binary mask.
/// Returns bounding boxes of components with area >= min_area.
fn components(mask: &[bool], w: u32, h: u32, min_area: usize) -> Vec<(u32, u32, u32, u32)> {
    let w = w as usize;
    let h = h as usize;
    let mut labels = vec![0u32; w * h];
    let mut next = 0u32;
    let mut boxes: Vec<(u32, u32, u32, u32, usize)> = Vec::new(); // minx,miny,maxx,maxy,area
    let mut stack: Vec<usize> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !mask[i] || labels[i] != 0 {
                continue;
            }
            next += 1;
            labels[i] = next;
            let (mut minx, mut miny, mut maxx, mut maxy) = (x, y, x, y);
            let mut area = 0usize;
            stack.push(i);
            while let Some(j) = stack.pop() {
                area += 1;
                let (jx, jy) = (j % w, j / w);
                minx = minx.min(jx);
                miny = miny.min(jy);
                maxx = maxx.max(jx);
                maxy = maxy.max(jy);
                for (nx, ny) in [
                    (jx.wrapping_sub(1), jy),
                    (jx + 1, jy),
                    (jx, jy.wrapping_sub(1)),
                    (jx, jy + 1),
                ] {
                    if nx < w && ny < h {
                        let k = ny * w + nx;
                        if mask[k] && labels[k] == 0 {
                            labels[k] = next;
                            stack.push(k);
                        }
                    }
                }
            }
            if area >= min_area {
                boxes.push((minx as u32, miny as u32, maxx as u32, maxy as u32, area));
            }
        }
    }
    boxes
        .into_iter()
        .map(|(a, b, c, d, _)| (a, b, c, d))
        .collect()
}

fn crop_glyph(img: &image::GrayImage, bbox: (u32, u32, u32, u32)) -> SampleGlyph {
    let (x0, y0, x1, y1) = bbox;
    let w = x1 - x0 + 1;
    let h = y1 - y0 + 1;
    let mut alpha = Vec::with_capacity((w * h) as usize);
    for y in y0..=y1 {
        for x in x0..=x1 {
            // Dark ink -> opaque; paper -> transparent.
            let v = img.get_pixel(x, y).0[0];
            alpha.push(255u8.saturating_sub(v));
        }
    }
    SampleGlyph {
        alpha,
        width: w,
        height: h,
    }
}

/// Load a personal font sample from a directory.
///
/// Supported layouts:
/// - one PNG per character, named `<char>.png` (e.g. `a.png`, `A.png`, `1.png`)
///   or `U+0061.png`;
/// - a single sheet image (`alphabet.png` / `sheet.png` / `sample.png`)
///   holding the alphabet in reading order, segmented by connected
///   components and mapped to `--sample-chars`.
pub fn load_font_sample(dir: &Path, sample_chars: &str) -> Result<FontSample> {
    let mut glyphs: HashMap<char, SampleGlyph> = HashMap::new();
    let mut files = 0usize;
    let entries = std::fs::read_dir(dir)
        .with_context(|| format!("cannot read font sample directory {}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in &paths {
        if path.extension().map(|e| e != "png" && e != "jpg" && e != "jpeg").unwrap_or(true) {
            continue;
        }
        files += 1;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if stem.len() == 1 {
            // Per-character file, e.g. a.png
            if let Ok(img) = image::open(path) {
                let gray = img.to_luma8();
                let mask = threshold_mask(&gray);
                let comps = components(&mask, gray.width(), gray.height(), 20);
                if let Some(b) = comps.into_iter().max_by_key(|b| {
                    (b.2 - b.0 + 1) * (b.3 - b.1 + 1)
                }) {
                    glyphs.insert(stem.chars().next().unwrap(), crop_glyph(&gray, b));
                }
            }
            continue;
        }
        if let Some(hex) = stem.strip_prefix("U+") {
            if let Ok(code) = u32::from_str_radix(hex, 16) {
                if let Some(ch) = char::from_u32(code) {
                    if let Ok(img) = image::open(path) {
                        let gray = img.to_luma8();
                        let mask = threshold_mask(&gray);
                        let comps = components(&mask, gray.width(), gray.height(), 20);
                        if let Some(b) = comps.into_iter().max_by_key(|b| {
                            (b.2 - b.0 + 1) * (b.3 - b.1 + 1)
                        }) {
                            glyphs.insert(ch, crop_glyph(&gray, b));
                        }
                    }
                }
            }
            continue;
        }
        if ["alphabet", "sheet", "sample"].contains(&stem.to_lowercase().as_str()) {
            let img = image::open(path).with_context(|| "cannot open alphabet sheet")?;
            let gray = img.to_luma8();
            let mask = threshold_mask(&gray);
            let mut comps = components(&mask, gray.width(), gray.height(), 20);
            // Reading order: group into rows by y, then sort by x.
            comps.sort_by_key(|b| (b.1 / 40, b.0));
            let mut rows: Vec<Vec<(u32, u32, u32, u32)>> = Vec::new();
            for b in comps {
                if let Some(last) = rows.last_mut() {
                    let first_y = last[0].1;
                    if (b.1 as i64 - first_y as i64).abs() < 40 {
                        last.push(b);
                        continue;
                    }
                }
                rows.push(vec![b]);
            }
            let mut ordered: Vec<(u32, u32, u32, u32)> = Vec::new();
            for mut row in rows {
                row.sort_by_key(|b| b.0);
                ordered.extend(row);
            }
            for (ch, b) in sample_chars.chars().zip(ordered.into_iter()) {
                glyphs.insert(ch, crop_glyph(&gray, b));
            }
        }
    }
    Ok(FontSample {
        glyphs,
        source_files: files,
    })
}

// ---------------------------------------------------------------------------
// PNG helpers (tEXt metadata + CRC32)
// ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

/// Insert a tEXt chunk (keyword + text) into PNG bytes, right before IEND.
pub fn png_with_text_chunk(png: &[u8], keyword: &str, text: &str) -> Vec<u8> {
    let mut chunk_data = Vec::new();
    chunk_data.extend_from_slice(b"tEXt");
    chunk_data.extend_from_slice(keyword.as_bytes());
    chunk_data.push(0);
    chunk_data.extend_from_slice(text.as_bytes());
    let crc = crc32(&chunk_data);
    let payload_len = (chunk_data.len() - 4) as u32;
    let mut out = Vec::with_capacity(png.len() + chunk_data.len() + 12);
    // Copy everything up to IEND (last 12 bytes).
    let split = png.len().saturating_sub(12);
    out.extend_from_slice(&png[..split]);
    out.extend_from_slice(&payload_len.to_be_bytes());
    out.extend_from_slice(&chunk_data);
    out.extend_from_slice(&crc.to_be_bytes());
    out.extend_from_slice(&png[split..]);
    out
}

/// Read the tEXt chunks of a PNG (keyword -> text). Used by tests.
pub fn png_text_chunks(png: &[u8]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut i = 8usize;
    while i + 8 <= png.len() {
        let len = u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]) as usize;
        let ty = &png[i + 4..i + 8];
        if ty == b"tEXt" && i + 8 + len <= png.len() {
            let data = &png[i + 8..i + 8 + len];
            if let Some(nul) = data.iter().position(|&b| b == 0) {
                let k = String::from_utf8_lossy(&data[..nul]).to_string();
                let v = String::from_utf8_lossy(&data[nul + 1..]).to_string();
                map.insert(k, v);
            }
        }
        if ty == b"IEND" {
            break;
        }
        i += 12 + len;
    }
    map
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

pub struct HandwriteOptions {
    pub text: String,
    pub style: NotebookStyle,
    pub pen: Pen,
    pub seed: u64,
    pub font_sample: Option<FontSample>,
}

struct PlacedChar {
    ch: char,
    x: f32,
    baseline_y: f32,
    /// width in px (advance)
    advance: f32,
    bounds_min_x: f32,
    bounds_min_y: f32,
    bounds_w: f32,
    bounds_h: f32,
}

fn measure_word(
    font: &FontArc,
    word: &str,
    cache: &mut HashMap<char, (f32, f32, f32, f32, f32)>,
) -> f32 {
    let mut w = 0.0f32;
    for ch in word.chars() {
        let (adv, _, _, _, _) = char_metrics(font, ch, cache);
        w += adv;
    }
    w
}

/// (advance, bounds_min_x, bounds_min_y, bounds_w, bounds_h) for a char.
fn char_metrics(
    font: &FontArc,
    ch: char,
    cache: &mut HashMap<char, (f32, f32, f32, f32, f32)>,
) -> (f32, f32, f32, f32, f32) {
    if let Some(m) = cache.get(&ch) {
        return *m;
    }
    let m = if ch == ' ' {
        (FONT_SIZE * 0.34, 0.0, 0.0, 0.0, 0.0)
    } else {
        let glyph = Glyph {
            id: font.glyph_id(ch),
            scale: PxScale::from(FONT_SIZE),
            position: Point { x: 0.0, y: 0.0 },
        };
        match font.outline_glyph(glyph) {
            Some(o) => {
                let b = o.px_bounds();
                let adv = b.max.x + FONT_SIZE * 0.10;
                (adv, b.min.x, b.min.y, b.width(), b.height())
            }
            None => (FONT_SIZE * 0.5, 0.0, 0.0, 0.0, 0.0),
        }
    };
    cache.insert(ch, m);
    m
}

/// Lay out wrapped lines; returns (placed chars, line count).
fn layout(
    font: &FontArc,
    text: &str,
    cache: &mut HashMap<char, (f32, f32, f32, f32, f32)>,
) -> (Vec<PlacedChar>, usize) {
    let max_x = PAGE_WIDTH as f32 - MARGIN_RIGHT;
    let mut placed = Vec::new();
    let mut line = 0usize;
    let mut x = MARGIN_LEFT;
    for paragraph in text.split('\n') {
        for word in paragraph.split(' ') {
            if word.is_empty() {
                // consecutive spaces
                x += FONT_SIZE * 0.34;
                continue;
            }
            let word_w = measure_word(font, word, cache);
            if x + word_w > max_x && x > MARGIN_LEFT {
                line += 1;
                x = MARGIN_LEFT;
            }
            for ch in word.chars() {
                let (adv, minx, miny, w, h) = char_metrics(font, ch, cache);
                placed.push(PlacedChar {
                    ch,
                    x,
                    baseline_y: MARGIN_TOP + line as f32 * LINE_PITCH,
                    advance: adv,
                    bounds_min_x: minx,
                    bounds_min_y: miny,
                    bounds_w: w,
                    bounds_h: h,
                });
                x += adv;
            }
            x += FONT_SIZE * 0.34; // word gap
        }
        line += 1;
        x = MARGIN_LEFT;
    }
    (placed, line)
}

fn solid_paint(color: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    p
}

fn draw_ruled_lines(pix: &mut Pixmap, style: NotebookStyle, lines: usize) {
    let line_color = Color::from_rgba8(127, 179, 213, 150);
    let grid_color = Color::from_rgba8(148, 163, 184, 110);
    let margin_color = Color::from_rgba8(224, 120, 86, 150);
    let paint = solid_paint(line_color);
    let grid_paint = solid_paint(grid_color);
    let margin_paint = solid_paint(margin_color);
    let height = pix.height() as f32;
    let width = pix.width() as f32;
    match style {
        NotebookStyle::Lined => {
            for i in 0..=lines {
                let y = MARGIN_TOP + i as f32 * LINE_PITCH + FONT_SIZE * 0.38;
                if y > height - 20.0 {
                    break;
                }
                if let Some(r) = Rect::from_xywh(40.0, y, width - 80.0, 1.5) {
                    pix.fill_rect(r, &paint, Transform::identity(), None);
                }
            }
            if let Some(r) = Rect::from_xywh(78.0, 40.0, 1.5, height - 80.0) {
                pix.fill_rect(r, &margin_paint, Transform::identity(), None);
            }
        }
        NotebookStyle::Grid => {
            let step = 48.0f32;
            let mut y = 40.0f32;
            while y < height - 20.0 {
                if let Some(r) = Rect::from_xywh(40.0, y, width - 80.0, 1.0) {
                    pix.fill_rect(r, &grid_paint, Transform::identity(), None);
                }
                y += step;
            }
            let mut x = 40.0f32;
            while x < width - 20.0 {
                if let Some(r) = Rect::from_xywh(x, 40.0, 1.0, height - 80.0) {
                    pix.fill_rect(r, &grid_paint, Transform::identity(), None);
                }
                x += step;
            }
        }
        NotebookStyle::Plain => {}
    }
}

/// Diagonal light/shadow overlay: bright top-left, slightly darker
/// bottom-right, like a phone photo of paper on a desk.
fn apply_photo_light(pix: &mut Pixmap) {
    let w = pix.width() as f32;
    let h = pix.height() as f32;
    let grad = LinearGradient::new(
        tiny_skia::Point::from_xy(0.0, 0.0),
        tiny_skia::Point::from_xy(w, h),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(255, 255, 255, 14)),
            GradientStop::new(0.55, Color::from_rgba8(255, 255, 255, 0)),
            GradientStop::new(1.0, Color::from_rgba8(30, 30, 40, 26)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    );
    if let Some(g) = grad {
        let mut paint = Paint::default();
        paint.shader = g;
        if let Some(r) = Rect::from_xywh(0.0, 0.0, w, h) {
            pix.fill_rect(r, &paint, Transform::identity(), None);
        }
    }
    // Soft top light band.
    let grad2 = LinearGradient::new(
        tiny_skia::Point::from_xy(0.0, 0.0),
        tiny_skia::Point::from_xy(0.0, h * 0.35),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(255, 255, 255, 18)),
            GradientStop::new(1.0, Color::from_rgba8(255, 255, 255, 0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    );
    if let Some(g) = grad2 {
        let mut paint = Paint::default();
        paint.shader = g;
        if let Some(r) = Rect::from_xywh(0.0, 0.0, w, h * 0.35) {
            pix.fill_rect(r, &paint, Transform::identity(), None);
        }
    }
}

/// Stamp a bitmap sample glyph with rotation + shear + pressure alpha.
/// Pixmap data is premultiplied RGBA.
fn blit_sample_glyph(
    pix: &mut Pixmap,
    glyph: &SampleGlyph,
    cx: f32,
    baseline_y: f32,
    angle_deg: f32,
    shear: f32,
    pressure: f32,
    color: (u8, u8, u8),
) {
    let scale = FONT_SIZE / glyph.height.max(1) as f32;
    let gw = glyph.width as f32 * scale;
    let gh = FONT_SIZE;
    let th = angle_deg.to_radians();
    let (cos, sin) = (th.cos(), th.sin());
    // Combined transform (shear * rotate), glyph-local origin at top-left.
    let a = cos + shear * sin;
    let b = sin;
    let c = -sin + shear * cos;
    let d = cos;
    // Destination bbox of the four corners.
    let corners = [(0.0, 0.0), (gw, 0.0), (0.0, gh), (gw, gh)];
    let mut minx = f32::MAX;
    let mut miny = f32::MAX;
    let mut maxx = f32::MIN;
    let mut maxy = f32::MIN;
    for (lx, ly) in corners {
        let dx = a * lx + c * ly;
        let dy = b * lx + d * ly;
        minx = minx.min(dx);
        miny = miny.min(dy);
        maxx = maxx.max(dx);
        maxy = maxy.max(dy);
    }
    // Determinant for inverse transform.
    let det = a * d - b * c;
    if det.abs() < 1e-6 {
        return;
    }
    let ox = cx;
    let oy = baseline_y - gh; // glyph top in page coords
    let pw = pix.width() as i32;
    let ph = pix.height() as i32;
    let x0 = (ox + minx).floor() as i32;
    let x1 = (ox + maxx).ceil() as i32;
    let y0 = (oy + miny).floor() as i32;
    let y1 = (oy + maxy).ceil() as i32;
    let data = pix.data_mut();
    for dy in y0.max(0)..=y1.min(ph - 1) {
        for dx in x0.max(0)..=x1.min(pw - 1) {
            let rx = dx as f32 - ox;
            let ry = dy as f32 - oy;
            let lx = (d * rx - c * ry) / det;
            let ly = (-b * rx + a * ry) / det;
            let sx = (lx / scale) as i32;
            let sy = (ly / scale) as i32;
            if sx < 0 || sy < 0 || sx >= glyph.width as i32 || sy >= glyph.height as i32 {
                continue;
            }
            let sa = glyph.alpha[(sy as usize) * glyph.width as usize + sx as usize] as f32
                / 255.0
                * pressure;
            if sa <= 0.01 {
                continue;
            }
            let idx = ((dy * pw + dx) * 4) as usize;
            let inv = 1.0 - sa;
            let (r, g, b) = color;
            // Premultiplied blend.
            data[idx] = ((r as f32 * sa) + data[idx] as f32 * inv).round() as u8;
            data[idx + 1] = ((g as f32 * sa) + data[idx + 1] as f32 * inv).round() as u8;
            data[idx + 2] = ((b as f32 * sa) + data[idx + 2] as f32 * inv).round() as u8;
            data[idx + 3] = (255.0f32 * sa + data[idx + 3] as f32 * inv).round() as u8;
        }
    }
}

fn draw_vector_glyph(
    pix: &mut Pixmap,
    font: &FontArc,
    ch: char,
    placed: &PlacedChar,
    angle_deg: f32,
    shear: f32,
    pressure: f32,
    color: (u8, u8, u8),
) {
    let glyph = Glyph {
        id: font.glyph_id(ch),
        scale: PxScale::from(FONT_SIZE),
        position: Point { x: 0.0, y: 0.0 },
    };
    let Some(outlined) = font.outline_glyph(glyph) else {
        return;
    };
    let w = placed.bounds_w.max(1.0).ceil() as u32;
    let h = placed.bounds_h.max(1.0).ceil() as u32;
    let Some(mut gp) = Pixmap::new(w, h) else {
        return;
    };
    {
        let data = gp.data_mut();
        outlined.draw(|x, y, v| {
            if (x as usize) < w as usize && (y as usize) < h as usize {
                let idx = ((y * w + x) * 4) as usize;
                let a = (v * 255.0 * pressure) as u8;
                // Premultiplied pen color.
                data[idx] = (color.0 as u16 * a as u16 / 255) as u8;
                data[idx + 1] = (color.1 as u16 * a as u16 / 255) as u8;
                data[idx + 2] = (color.2 as u16 * a as u16 / 255) as u8;
                data[idx + 3] = a;
            }
        });
    }
    let th = angle_deg.to_radians();
    let (cos, sin) = (th.cos(), th.sin());
    let a = cos + shear * sin;
    let b = sin;
    let c = -sin + shear * cos;
    let d = cos;
    let tx = placed.x + placed.bounds_min_x;
    let ty = placed.baseline_y + placed.bounds_min_y;
    let transform = Transform::from_row(a, b, c, d, tx, ty);
    let paint = PixmapPaint::default();
    pix.draw_pixmap(0, 0, gp.as_ref(), &paint, transform, None);
}

/// Render handwriting to PNG bytes (warning embedded in tEXt metadata).
pub fn render(opts: &HandwriteOptions) -> Result<Vec<u8>> {
    let font = load_system_font()?;
    let mut cache: HashMap<char, (f32, f32, f32, f32, f32)> = HashMap::new();
    let (placed, lines) = layout(&font, &opts.text, &mut cache);
    let page_height = ((MARGIN_TOP + lines as f32 * LINE_PITCH + MARGIN_BOTTOM).max(1754.0))
        .ceil() as u32;
    let mut pix = Pixmap::new(PAGE_WIDTH, page_height)
        .ok_or_else(|| anyhow!("failed to allocate {}x{} pixmap", PAGE_WIDTH, page_height))?;
    pix.fill(Color::from_rgba8(253, 253, 251, 255));
    draw_ruled_lines(&mut pix, opts.style, lines);

    let mut rng = StdRng::seed_from_u64(opts.seed);
    let color = opts.pen.rgb();
    let phase: f32 = rng.random_range(0.0..6.28);
    let mut char_index = 0usize;
    for p in &placed {
        // Baseline wave: gentle sine + per-letter jitter.
        let wave = (p.x * 0.012 + phase).sin() * 1.8;
        let jitter_y: f32 = rng.random_range(-1.2..1.2);
        let angle: f32 = rng.random_range(-2.0..2.0);
        let shear: f32 = rng.random_range(-0.06..0.10); // handwriting leans right
        let pressure: f32 = rng.random_range(0.72..1.0);
        let mut placed_j = PlacedChar {
            ch: p.ch,
            x: p.x,
            baseline_y: p.baseline_y + wave + jitter_y,
            advance: p.advance,
            bounds_min_x: p.bounds_min_x,
            bounds_min_y: p.bounds_min_y,
            bounds_w: p.bounds_w,
            bounds_h: p.bounds_h,
        };
        // Per-letter slant jitter on the horizontal position too.
        placed_j.x += rng.random_range(-0.8..0.8);
        if let Some(sample) = &opts.font_sample {
            if let Some(g) = sample.glyphs.get(&p.ch) {
                blit_sample_glyph(
                    &mut pix,
                    g,
                    placed_j.x,
                    placed_j.baseline_y,
                    angle,
                    shear,
                    pressure,
                    color,
                );
                char_index += 1;
                continue;
            }
        }
        if p.ch != ' ' {
            draw_vector_glyph(&mut pix, &font, p.ch, &placed_j, angle, shear, pressure, color);
        }
        char_index += 1;
    }
    let _ = char_index;
    apply_photo_light(&mut pix);
    let png = pix.encode_png().context("failed to encode PNG")?;
    Ok(png_with_text_chunk(&png, "Warning", HANDWRITING_WARNING))
}

/// Render to a file; prints the honest warning to stderr (so that stdout
/// stays machine-readable when the agent embeds the JSON report).
pub fn render_to_file(opts: &HandwriteOptions, out: &Path) -> Result<()> {
    let png = render(opts)?;
    std::fs::write(out, &png).with_context(|| format!("cannot write {}", out.display()))?;
    eprintln!("{}", HANDWRITING_WARNING);
    if let Some(sample) = &opts.font_sample {
        if sample.glyphs.len() < 10 {
            eprintln!(
                "Font sample: only {} glyphs found, falling back to system font where a glyph is missing.",
                sample.glyphs.len()
            );
        } else {
            eprintln!(
                "Personal font: rendered from your own handwriting ({} glyphs).",
                sample.glyphs.len()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warning_text_is_exact() {
        assert!(HANDWRITING_WARNING.starts_with("Diqqat!"));
        assert!(HANDWRITING_WARNING.contains("Telegram/LMS"));
        assert!(HANDWRITING_WARNING.contains("qog\u{2018}oz"));
    }

    #[test]
    fn text_chunk_round_trip() {
        let fake_png: Vec<u8> = vec![
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, // signature
            0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82, // IEND
        ];
        let out = png_with_text_chunk(&fake_png, "Warning", "hello");
        let chunks = png_text_chunks(&out);
        assert_eq!(chunks.get("Warning").map(|s| s.as_str()), Some("hello"));
    }

    #[test]
    fn render_is_deterministic() {
        let opts = HandwriteOptions {
            text: "Hello world, this is a test.".to_string(),
            style: NotebookStyle::Lined,
            pen: Pen::Blue,
            seed: 42,
            font_sample: None,
        };
        let a = render(&opts).expect("render");
        let b = render(&opts).expect("render");
        assert_eq!(a, b);
        assert!(a.len() > 1000);
        let chunks = png_text_chunks(&a);
        assert_eq!(
            chunks.get("Warning").map(|s| s.as_str()),
            Some(HANDWRITING_WARNING)
        );
    }

    #[test]
    fn embedded_font_is_cursive_not_dejavu() {
        let embedded =
            embedded_font().expect("embedded Caveat must parse and pass the Latin-glyph guard");
        // Caveat 'A' is a narrow, slanted handwriting letterform: much
        // narrower than it is tall. DejaVu Sans 'A' is almost as wide as tall.
        let a_bounds = |font: &FontArc| -> (f32, f32) {
            let glyph = Glyph {
                id: font.glyph_id('A'),
                scale: PxScale::from(FONT_SIZE),
                position: Point { x: 0.0, y: 0.0 },
            };
            let o = font.outline_glyph(glyph).expect("outlined A");
            let b = o.px_bounds();
            (b.width(), b.height())
        };
        let (w, h) = a_bounds(&embedded);
        assert!(w > 0.0 && h > 0.0);
        assert!(
            w < h * 0.85,
            "embedded 'A' should be narrow like Caveat (w={w}, h={h}), not wide like DejaVu"
        );
        // If DejaVu is installed, prove the two faces really differ.
        if let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") {
            if let Some(dj) = font_from_bytes(bytes) {
                let (dw, _dh) = a_bounds(&dj);
                assert!(
                    dw > w * 1.2,
                    "DejaVu 'A' (w={dw}) should be much wider than Caveat 'A' (w={w})"
                );
            }
        }
        // And load_system_font() must return the embedded face, not a fallback.
        let loaded = load_system_font().expect("load font");
        let (lw, _) = a_bounds(&loaded);
        assert!(
            (lw - w).abs() < 0.01,
            "load_system_font must return the embedded Caveat face"
        );
    }

    #[test]
    fn render_grid_and_plain() {
        for style in [NotebookStyle::Grid, NotebookStyle::Plain] {
            let opts = HandwriteOptions {
                text: "Grid test 123".to_string(),
                style,
                pen: Pen::Black,
                seed: 7,
                font_sample: None,
            };
            let png = render(&opts).expect("render");
            assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        }
    }

    #[test]
    fn sample_glyph_segmentation() {
        // Build a tiny sheet: two dark blobs on white.
        let mut img = image::GrayImage::from_pixel(100, 40, image::Luma([255]));
        for y in 10..30 {
            for x in 10..20 {
                img.put_pixel(x, y, image::Luma([0]));
            }
            for x in 50..60 {
                img.put_pixel(x, y, image::Luma([0]));
            }
        }
        let mask = threshold_mask(&img);
        let comps = components(&mask, 100, 40, 5);
        assert_eq!(comps.len(), 2);
    }
}

