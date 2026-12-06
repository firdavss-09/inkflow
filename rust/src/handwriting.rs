//! International handwriting renderer (v0.2.0) + personal font cloning.
//!
//! Pure Rust: `ab_glyph` vector glyphs drawn with `tiny-skia`, shaped by
//! `rustybuzz` (HarfBuzz) so Arabic joins and flows right-to-left,
//! Devanagari forms conjuncts, and every script gets its correct glyphs.
//!
//! - **10 handwriting styles** (all SIL OFL, embedded with `include_bytes!`):
//!   1 Caveat, 2 Kalam, 3 Bad Script, 4 Marck Script, 5 Neucha, 6 Pangolin,
//!   7 Patrick Hand, 8 Handlee, 9 Bellota, 10 Shantell Sans. Style 0 =
//!   Random (seeded, so the same seed always picks the same style).
//! - **Automatic font fallback per script:** a style font that lacks a
//!   script hands those glyphs to the script's own handwriting face —
//!   Cyrillic -> Caveat, Arabic/Persian (RTL) -> Marhey, Devanagari ->
//!   Kalam, Korean -> Nanum Pen Script, Japanese -> Yomogi. A Latin-only
//!   style (Patrick Hand, Handlee) still renders Russian or Kazakh text
//!   correctly, just in the fallback face for those runs.
//! - **Papers:** `Lined` (every ruled line gets text, baseline touches the
//!   line), `MathGrid` (real 5x5 mm light-blue grid, red margin line on
//!   the right, text on every second grid line), `Print` (blank paper).
//! - **Real desk effect:** micro-tilt 0.5-1.2 deg, drop shadow, light
//!   paper texture, phone-photo light gradient. `--clean-white` turns it
//!   all off (pure white page, ink only) for printing on real notebook
//!   paper.
//!
//! Honest warning (printed on every generation AND embedded in the PNG
//! tEXt metadata): a printed or photocopied notebook image is immediately
//! recognizable because of the paper shading.

use anyhow::{anyhow, Context, Result};
use ab_glyph::{Font, FontArc, Glyph, GlyphId, Point, PxScale};
use rand::{Rng, SeedableRng};
use rand::rngs::StdRng;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tiny_skia::{
    Color, GradientStop, LinearGradient, Paint, Pixmap, PixmapPaint, RadialGradient, Rect,
    SpreadMode, Transform,
};

/// The honest warning, printed on every generation and embedded in PNG metadata.
pub const HANDWRITING_WARNING: &str = "Diqqat! Bu tasvir faqat raqamli yuborish (Telegram/LMS) uchun. Printerdan chiqarsangiz yoki kserokopiya qilsangiz, qog\u{2018}oz soyasi sababli darrov bilinib qoladi.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperType {
    Lined,
    MathGrid,
    Print,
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
/// Lined / Print line pitch: one text row per ruled line, no skipped rows.
const LINE_PITCH: f32 = 96.0;
/// A4 at 150 DPI: 1 mm = 150/25.4 px. Math grid cells are exactly 5x5 mm.
const MM_PX: f32 = 150.0 / 25.4;
const GRID_STEP: f32 = 5.0 * MM_PX;
const GRID_ORIGIN: f32 = 40.0;
/// Math grid: text sits on every second grid line (one row = 2 cells).
const MATH_LINE_PITCH: f32 = 2.0 * GRID_STEP;
/// Space between words, in px.
const SPACE_ADVANCE: f32 = FONT_SIZE * 0.34;

// ---------------------------------------------------------------------------
// Style registry — 10 handwriting faces, all SIL OFL from Google Fonts.
// ---------------------------------------------------------------------------

/// Which handwriting style to render with. `Random` picks 1..=10 from the
/// seed, so the same seed always picks the same style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleChoice {
    Style(u8),
    Random,
}

impl StyleChoice {
    pub fn resolve(&self, seed: u64) -> u8 {
        match self {
            StyleChoice::Style(n) => (*n).clamp(1, 10),
            StyleChoice::Random => (seed % 10) as u8 + 1,
        }
    }
}

pub struct StyleDef {
    pub id: u8,
    pub name: &'static str,
    pub file: &'static str,
    pub bytes: &'static [u8],
}

pub const STYLES: [StyleDef; 10] = [
    StyleDef { id: 1, name: "Caveat", file: "Caveat-Regular.ttf", bytes: include_bytes!("../assets/fonts/Caveat-Regular.ttf") },
    StyleDef { id: 2, name: "Kalam", file: "Kalam-Regular.ttf", bytes: include_bytes!("../assets/fonts/Kalam-Regular.ttf") },
    StyleDef { id: 3, name: "Bad Script", file: "BadScript-Regular.ttf", bytes: include_bytes!("../assets/fonts/BadScript-Regular.ttf") },
    StyleDef { id: 4, name: "Marck Script", file: "MarckScript-Regular.ttf", bytes: include_bytes!("../assets/fonts/MarckScript-Regular.ttf") },
    StyleDef { id: 5, name: "Neucha", file: "Neucha.ttf", bytes: include_bytes!("../assets/fonts/Neucha.ttf") },
    StyleDef { id: 6, name: "Pangolin", file: "Pangolin-Regular.ttf", bytes: include_bytes!("../assets/fonts/Pangolin-Regular.ttf") },
    StyleDef { id: 7, name: "Patrick Hand", file: "PatrickHand-Regular.ttf", bytes: include_bytes!("../assets/fonts/PatrickHand-Regular.ttf") },
    StyleDef { id: 8, name: "Handlee", file: "Handlee-Regular.ttf", bytes: include_bytes!("../assets/fonts/Handlee-Regular.ttf") },
    StyleDef { id: 9, name: "Bellota", file: "Bellota-Regular.ttf", bytes: include_bytes!("../assets/fonts/Bellota-Regular.ttf") },
    StyleDef { id: 10, name: "Shantell Sans", file: "ShantellSans[BNCE,INFM,SPAC,wght].ttf", bytes: include_bytes!("../assets/fonts/ShantellSans[BNCE,INFM,SPAC,wght].ttf") },
];

pub fn style_def(id: u8) -> &'static StyleDef {
    &STYLES[(id.clamp(1, 10) - 1) as usize]
}

/// Script fallback faces (SIL OFL, embedded). Used when the chosen style
/// font has no glyph for a character of that script.
const FALLBACK_ARABIC: &[u8] = include_bytes!("../assets/fonts/Marhey[wght].ttf");
const FALLBACK_HANGUL: &[u8] = include_bytes!("../assets/fonts/NanumPenScript-Regular.ttf");
const FALLBACK_JAPANESE: &[u8] = include_bytes!("../assets/fonts/Yomogi-Regular.ttf");

// ---------------------------------------------------------------------------
// Scripts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Script {
    Latin,
    Cyrillic,
    Arabic,
    Devanagari,
    Hangul,
    Hiragana,
    Katakana,
    Han,
}

pub fn script_of(ch: char) -> Script {
    let cp = ch as u32;
    match cp {
        0x0400..=0x04FF | 0x0500..=0x052F => Script::Cyrillic,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF
        | 0xFE70..=0xFEFF => Script::Arabic,
        0x0900..=0x097F => Script::Devanagari,
        0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F => Script::Hangul,
        0x3040..=0x309F => Script::Hiragana,
        0x30A0..=0x30FF => Script::Katakana,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF => Script::Han,
        _ => Script::Latin,
    }
}

fn rb_script(script: Script) -> rustybuzz::Script {
    match script {
        Script::Latin => rustybuzz::script::LATIN,
        Script::Cyrillic => rustybuzz::script::CYRILLIC,
        Script::Arabic => rustybuzz::script::ARABIC,
        Script::Devanagari => rustybuzz::script::DEVANAGARI,
        Script::Hangul => rustybuzz::script::HANGUL,
        Script::Hiragana => rustybuzz::script::HIRAGANA,
        Script::Katakana => rustybuzz::script::KATAKANA,
        Script::Han => rustybuzz::script::HAN,
    }
}

fn is_rtl(script: Script) -> bool {
    script == Script::Arabic
}

// ---------------------------------------------------------------------------
// Loaded fonts (ab_glyph for drawing + rustybuzz Face for shaping)
// ---------------------------------------------------------------------------

pub struct LoadedFont {
    pub ab: FontArc,
    pub rb: rustybuzz::Face<'static>,
}

/// Parse font bytes and apply the glyph guard: 'A' must map to a real
/// outlined glyph, not .notdef. This guards against fonts without Latin
/// glyphs and against a variable font with no usable default instance.
fn font_from_bytes(bytes: Vec<u8>) -> Option<FontArc> {
    let font = FontArc::try_from_vec(bytes).ok()?;
    let a = font.glyph_id('A');
    // Glyph 0 is .notdef by definition.
    if a == GlyphId(0) {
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

impl LoadedFont {
    fn from_bytes(bytes: &'static [u8]) -> Option<Self> {
        let ab = font_from_bytes(bytes.to_vec())?;
        let rb = rustybuzz::Face::from_slice(bytes, 0)?;
        Some(Self { ab, rb })
    }
}

fn font_has_glyph(font: &FontArc, ch: char) -> bool {
    if ch == ' ' {
        return true;
    }
    // Glyph 0 is .notdef by definition. (Do NOT compare against
    // glyph_id('\0'): some fonts map U+0000 to a real glyph id, e.g. 1.)
    font.glyph_id(ch) != GlyphId(0)
}

/// Which embedded font a glyph comes from. `Style` is the chosen style;
/// the others are the per-script fallbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum FontId {
    Style,
    Cyrillic,
    Arabic,
    Devanagari,
    Hangul,
    Japanese,
}

pub struct FontSet {
    pub style: LoadedFont,
    cyrillic: Option<LoadedFont>,
    arabic: Option<LoadedFont>,
    devanagari: Option<LoadedFont>,
    hangul: Option<LoadedFont>,
    japanese: Option<LoadedFont>,
}

impl FontSet {
    fn font(&self, id: FontId) -> &LoadedFont {
        match id {
            FontId::Style => &self.style,
            FontId::Cyrillic => self.cyrillic.as_ref().unwrap_or(&self.style),
            FontId::Arabic => self.arabic.as_ref().unwrap_or(&self.style),
            FontId::Devanagari => self.devanagari.as_ref().unwrap_or(&self.style),
            FontId::Hangul => self.hangul.as_ref().unwrap_or(&self.style),
            FontId::Japanese => self.japanese.as_ref().unwrap_or(&self.style),
        }
    }

    /// The font that actually has a glyph for `ch`: the style font when it
    /// covers the character, otherwise the script's fallback face.
    fn resolve(&self, ch: char) -> FontId {
        if font_has_glyph(&self.style.ab, ch) {
            return FontId::Style;
        }
        match script_of(ch) {
            Script::Cyrillic => FontId::Cyrillic,
            Script::Arabic => FontId::Arabic,
            Script::Devanagari => FontId::Devanagari,
            Script::Hangul => FontId::Hangul,
            Script::Hiragana | Script::Katakana | Script::Han => FontId::Japanese,
            // Latin punctuation the style font lacks (e.g. U+2018/2019
            // quotes) comes from Caveat, which covers full Latin.
            Script::Latin => FontId::Cyrillic,
        }
    }
}

/// Load the style font plus every script fallback the text actually needs.
/// `INKFLOW_FONT` overrides the style font with a .ttf from disk.
fn load_font_set(style_id: u8, text: &str) -> Result<FontSet> {
    let style = if let Ok(p) = std::env::var("INKFLOW_FONT") {
        let bytes = std::fs::read(&p)
            .with_context(|| format!("cannot read INKFLOW_FONT {}", p))?;
        let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        LoadedFont::from_bytes(leaked)
            .ok_or_else(|| anyhow!("INKFLOW_FONT {} is not a usable font", p))?
    } else {
        let def = style_def(style_id);
        LoadedFont::from_bytes(def.bytes).ok_or_else(|| {
            anyhow!("embedded style {} ({}) failed to parse", def.id, def.name)
        })?
    };
    let mut set = FontSet {
        style,
        cyrillic: None,
        arabic: None,
        devanagari: None,
        hangul: None,
        japanese: None,
    };
    // A fallback face is loaded only when the text contains a character of
    // that script which the style font does not cover.
    let mut need_cyrillic = false;
    let mut need_arabic = false;
    let mut need_devanagari = false;
    let mut need_hangul = false;
    let mut need_japanese = false;
    for ch in text.chars() {
        if font_has_glyph(&set.style.ab, ch) {
            continue;
        }
        match script_of(ch) {
            Script::Cyrillic => need_cyrillic = true,
            Script::Arabic => need_arabic = true,
            Script::Devanagari => need_devanagari = true,
            Script::Hangul => need_hangul = true,
            Script::Hiragana | Script::Katakana | Script::Han => need_japanese = true,
            Script::Latin => need_cyrillic = true, // Caveat covers Latin
        }
    }
    // Caveat (style 1) is the Cyrillic + Latin fallback face.
    if need_cyrillic {
        set.cyrillic = LoadedFont::from_bytes(STYLES[0].bytes);
    }
    if need_arabic {
        set.arabic = LoadedFont::from_bytes(FALLBACK_ARABIC);
    }
    if need_devanagari {
        set.devanagari = LoadedFont::from_bytes(STYLES[1].bytes); // Kalam
    }
    if need_hangul {
        set.hangul = LoadedFont::from_bytes(FALLBACK_HANGUL);
    }
    if need_japanese {
        set.japanese = LoadedFont::from_bytes(FALLBACK_JAPANESE);
    }
    Ok(set)
}

// ---------------------------------------------------------------------------
// Shaping (rustybuzz)
// ---------------------------------------------------------------------------

/// One shaped glyph: advances/offsets in px, `ch` is the source character
/// (first char of the cluster — used for the personal-font-sample path).
struct ShapedGlyph {
    font_id: FontId,
    glyph_id: u16,
    ch: char,
    x_advance: f32,
    x_offset: f32,
    y_offset: f32,
}

struct ShapedRun {
    font_id: FontId,
    glyphs: Vec<ShapedGlyph>,
    width: f32,
    rtl: bool,
}

struct ShapedWord {
    runs: Vec<ShapedRun>,
    width: f32,
}

/// Shape one maximal run of same (font, script) text.
fn shape_run(font: &LoadedFont, font_id: FontId, script: Script, text: &str) -> ShapedRun {
    let rtl = is_rtl(script);
    let mut buf = rustybuzz::UnicodeBuffer::new();
    buf.push_str(text);
    buf.set_direction(if rtl {
        rustybuzz::Direction::RightToLeft
    } else {
        rustybuzz::Direction::LeftToRight
    });
    buf.set_script(rb_script(script));
    let out = rustybuzz::shape(&font.rb, &[], buf);
    let scale = FONT_SIZE / font.rb.units_per_em() as f32;
    let infos = out.glyph_infos();
    let positions = out.glyph_positions();
    let chars: Vec<char> = text.chars().collect();
    let mut glyphs = Vec::with_capacity(infos.len());
    let mut width = 0.0f32;
    for (info, pos) in infos.iter().zip(positions.iter()) {
        // cluster = byte index of the first char of this glyph in the run.
        let ch = text
            .get(info.cluster as usize..)
            .and_then(|s| s.chars().next())
            .unwrap_or_else(|| chars.first().copied().unwrap_or(' '));
        glyphs.push(ShapedGlyph {
            font_id,
            glyph_id: info.glyph_id as u16,
            ch,
            x_advance: pos.x_advance as f32 * scale,
            x_offset: pos.x_offset as f32 * scale,
            y_offset: pos.y_offset as f32 * scale,
        });
        width += pos.x_advance as f32 * scale;
    }
    ShapedRun {
        font_id,
        glyphs,
        width,
        rtl,
    }
}

/// Shape one word: segment it into (font, script) runs and shape each.
fn shape_word(set: &FontSet, word: &str) -> ShapedWord {
    let mut runs: Vec<(FontId, Script, String)> = Vec::new();
    for ch in word.chars() {
        let font_id = set.resolve(ch);
        let script = script_of(ch);
        if let Some(last) = runs.last_mut() {
            if last.0 == font_id && last.1 == script {
                last.2.push(ch);
                continue;
            }
        }
        runs.push((font_id, script, ch.to_string()));
    }
    let mut shaped_runs = Vec::with_capacity(runs.len());
    let mut width = 0.0f32;
    for (font_id, script, text) in &runs {
        let font = set.font(*font_id);
        let run = shape_run(font, *font_id, *script, text);
        width += run.width;
        shaped_runs.push(run);
    }
    ShapedWord {
        runs: shaped_runs,
        width,
    }
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

pub struct HandwriteOptions {
    pub text: String,
    pub paper: PaperType,
    pub pen: Pen,
    pub seed: u64,
    pub font_sample: Option<FontSample>,
    pub handwriting_style: StyleChoice,
    pub clean_white: bool,
}

struct PlacedGlyph {
    font_id: FontId,
    glyph_id: u16,
    ch: char,
    /// pen x (left edge of the glyph advance, before x_offset)
    x: f32,
    baseline_y: f32,
    x_offset: f32,
    y_offset: f32,
}

fn line_pitch(paper: PaperType) -> f32 {
    match paper {
        PaperType::MathGrid => MATH_LINE_PITCH,
        _ => LINE_PITCH,
    }
}

fn first_baseline(paper: PaperType) -> f32 {
    match paper {
        // First grid line at or below the top margin.
        PaperType::MathGrid => {
            GRID_ORIGIN + ((MARGIN_TOP - GRID_ORIGIN) / GRID_STEP).ceil() * GRID_STEP
        }
        _ => MARGIN_TOP,
    }
}

fn paragraph_is_rtl(paragraph: &str) -> bool {
    paragraph
        .chars()
        .find(|c| c.is_alphabetic())
        .map(|c| is_rtl(script_of(c)))
        .unwrap_or(false)
}

fn place_line(
    words: &[&ShapedWord],
    line_width: f32,
    line: usize,
    rtl: bool,
    paper: PaperType,
    placed: &mut Vec<PlacedGlyph>,
) {
    let baseline_y = first_baseline(paper) + line as f32 * line_pitch(paper);
    let max_x = PAGE_WIDTH as f32 - MARGIN_RIGHT;
    let mut x = if rtl {
        max_x - line_width
    } else {
        MARGIN_LEFT
    };
    // RTL paragraph: words run right-to-left (each word internally shaped
    // RTL by rustybuzz; Latin words inside stay LTR).
    let order: Vec<&ShapedWord> = if rtl {
        words.iter().copied().rev().collect()
    } else {
        words.to_vec()
    };
    for (wi, word) in order.iter().enumerate() {
        for run in &word.runs {
            if run.rtl {
                // Glyphs arrive in output order (rightmost first): lay them
                // out from the run's right edge moving left.
                let mut pen = x + run.width;
                for g in &run.glyphs {
                    pen -= g.x_advance;
                    placed.push(PlacedGlyph {
                        font_id: run.font_id,
                        glyph_id: g.glyph_id,
                        ch: g.ch,
                        x: pen,
                        baseline_y,
                        // rustybuzz offsets point along the text direction
                        // (leftward for RTL); flip to screen coords.
                        x_offset: -g.x_offset,
                        y_offset: g.y_offset,
                    });
                }
            } else {
                let mut pen = x;
                for g in &run.glyphs {
                    placed.push(PlacedGlyph {
                        font_id: run.font_id,
                        glyph_id: g.glyph_id,
                        ch: g.ch,
                        x: pen,
                        baseline_y,
                        x_offset: g.x_offset,
                        y_offset: g.y_offset,
                    });
                    pen += g.x_advance;
                }
            }
            x += run.width;
        }
        if wi + 1 < order.len() {
            x += SPACE_ADVANCE;
        }
    }
}

/// Lay out wrapped lines; returns (placed glyphs, line count).
fn layout(set: &FontSet, text: &str, paper: PaperType) -> (Vec<PlacedGlyph>, usize) {
    let max_x = PAGE_WIDTH as f32 - MARGIN_RIGHT;
    let mut placed = Vec::new();
    let mut line = 0usize;
    for paragraph in text.split('\n') {
        let rtl = paragraph_is_rtl(paragraph);
        let words: Vec<ShapedWord> = paragraph
            .split(' ')
            .filter(|w| !w.is_empty())
            .map(|w| shape_word(set, w))
            .collect();
        if words.is_empty() {
            line += 1;
            continue;
        }
        let mut line_words: Vec<&ShapedWord> = Vec::new();
        let mut line_w = 0.0f32;
        for word in &words {
            let extra = if line_words.is_empty() {
                0.0
            } else {
                SPACE_ADVANCE
            };
            if !line_words.is_empty() && MARGIN_LEFT + line_w + extra + word.width > max_x {
                place_line(&line_words, line_w, line, rtl, paper, &mut placed);
                line += 1;
                line_words.clear();
                line_w = 0.0;
            }
            if !line_words.is_empty() {
                line_w += SPACE_ADVANCE;
            }
            line_words.push(word);
            line_w += word.width;
        }
        if !line_words.is_empty() {
            place_line(&line_words, line_w, line, rtl, paper, &mut placed);
        }
        line += 1;
    }
    (placed, line)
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
// Paper, desk effect, rendering
// ---------------------------------------------------------------------------

fn solid_paint(color: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    p
}

/// Ruled lines / grid for the paper. Lined: the baseline of every text row
/// IS the ruled line (letters sit on the line, descenders cross it — like
/// real handwriting). MathGrid: exact 5x5 mm light-blue cells plus a red
/// margin line on the right side. Print: blank.
fn draw_paper(pix: &mut Pixmap, paper: PaperType, lines: usize) {
    let height = pix.height() as f32;
    let width = pix.width() as f32;
    match paper {
        PaperType::Lined => {
            let paint = solid_paint(Color::from_rgba8(127, 179, 213, 150));
            let margin_paint = solid_paint(Color::from_rgba8(224, 120, 86, 150));
            for i in 0..=lines {
                let y = first_baseline(PaperType::Lined) + i as f32 * LINE_PITCH;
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
        PaperType::MathGrid => {
            let grid_paint = solid_paint(Color::from_rgba8(127, 179, 213, 120));
            let margin_paint = solid_paint(Color::from_rgba8(224, 120, 86, 170));
            // Snap to whole pixels and draw 1.5 px lines: a 1.0 px rect at
            // fractional coords has zero inner width, which trips a
            // debug_assert in tiny-skia's hairline rasterizer.
            let mut y = GRID_ORIGIN;
            while y < height - 20.0 {
                let yy = y.round();
                if let Some(r) = Rect::from_xywh(40.0, yy, width - 80.0, 1.5) {
                    pix.fill_rect(r, &grid_paint, Transform::identity(), None);
                }
                y += GRID_STEP;
            }
            let mut x = 40.0f32;
            while x < width - 20.0 {
                let xx = x.round();
                if let Some(r) = Rect::from_xywh(xx, 40.0, 1.5, height - 80.0) {
                    pix.fill_rect(r, &grid_paint, Transform::identity(), None);
                }
                x += GRID_STEP;
            }
            // Red margin line on the RIGHT side.
            let margin_x = width - 100.0;
            if let Some(r) = Rect::from_xywh(margin_x, 40.0, 1.5, height - 80.0) {
                pix.fill_rect(r, &margin_paint, Transform::identity(), None);
            }
        }
        PaperType::Print => {}
    }
}

/// Faint paper fibre: deterministic speckles so the page is not flat white.
fn apply_paper_texture(pix: &mut Pixmap, seed: u64) {
    let mut rng = StdRng::seed_from_u64(seed ^ 0x9E37_79B9);
    let w = pix.width() as f32;
    let h = pix.height() as f32;
    let paint = solid_paint(Color::from_rgba8(110, 110, 125, 6));
    for _ in 0..1400 {
        let x = rng.random_range(0.0..w);
        let y = rng.random_range(0.0..h);
        if let Some(r) = Rect::from_xywh(x, y, 1.0, 1.0) {
            pix.fill_rect(r, &paint, Transform::identity(), None);
        }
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

/// Camera shadow at the paper edges: darker corners, like a phone photo.
fn apply_vignette(pix: &mut Pixmap) {
    let w = pix.width() as f32;
    let h = pix.height() as f32;
    let grad = RadialGradient::new(
        tiny_skia::Point::from_xy(w / 2.0, h / 2.0),
        tiny_skia::Point::from_xy(w / 2.0, h / 2.0),
        (w * w + h * h).sqrt() / 2.0,
        vec![
            GradientStop::new(0.0, Color::from_rgba8(0, 0, 0, 0)),
            GradientStop::new(0.72, Color::from_rgba8(0, 0, 0, 0)),
            GradientStop::new(1.0, Color::from_rgba8(20, 20, 30, 30)),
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
}

/// Real desk effect: the page is micro-tilted (0.5-1.2 deg, seeded) on a
/// warm desk background, with a drop shadow behind it.
fn compose_desk(content: &Pixmap, seed: u64) -> Pixmap {
    let w = content.width();
    let h = content.height();
    let mut rng = StdRng::seed_from_u64(seed ^ 0x5DEE_CE66);
    let angle_deg: f32 = rng.random_range(0.5..=1.2) * if rng.random_bool(0.5) { 1.0 } else { -1.0 };
    let th = angle_deg.to_radians();
    let (cos, sin) = (th.cos(), th.sin());
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let e = cx * (1.0 - cos) + cy * sin;
    let f = cy * (1.0 - cos) - cx * sin;
    let rot = Transform::from_row(cos, sin, -sin, cos, e, f);
    let mut desk = Pixmap::new(w, h).expect("desk pixmap");
    desk.fill(Color::from_rgba8(232, 227, 218, 255));
    let paint = PixmapPaint::default();
    // Drop shadow: a dark page silhouette, same tilt, offset down-right.
    let mut shadow = Pixmap::new(w, h).expect("shadow pixmap");
    shadow.fill(Color::from_rgba8(60, 55, 45, 90));
    let shadow_t = Transform::from_row(cos, sin, -sin, cos, e + 14.0, f + 18.0);
    desk.draw_pixmap(0, 0, shadow.as_ref(), &paint, shadow_t, None);
    desk.draw_pixmap(0, 0, content.as_ref(), &paint, rot, None);
    desk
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

/// Draw one shaped glyph: outline it into a temp pixmap, then stamp it
/// with the per-glyph slant jitter (rotation + shear + pressure).
fn draw_shaped_glyph(
    pix: &mut Pixmap,
    font: &FontArc,
    placed: &PlacedGlyph,
    angle_deg: f32,
    shear: f32,
    pressure: f32,
    color: (u8, u8, u8),
) {
    let glyph = Glyph {
        id: GlyphId(placed.glyph_id),
        scale: PxScale::from(FONT_SIZE),
        position: Point { x: 0.0, y: 0.0 },
    };
    let Some(outlined) = font.outline_glyph(glyph) else {
        return;
    };
    let bounds = outlined.px_bounds();
    let w = bounds.width().max(1.0).ceil() as u32;
    let h = bounds.height().max(1.0).ceil() as u32;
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
    let tx = placed.x + placed.x_offset + bounds.min.x;
    let ty = placed.baseline_y - placed.y_offset + bounds.min.y;
    let transform = Transform::from_row(a, b, c, d, tx, ty);
    let paint = PixmapPaint::default();
    pix.draw_pixmap(0, 0, gp.as_ref(), &paint, transform, None);
}

/// Render handwriting to PNG bytes (warning embedded in tEXt metadata).
pub fn render(opts: &HandwriteOptions) -> Result<Vec<u8>> {
    let style_id = opts.handwriting_style.resolve(opts.seed);
    let fonts = load_font_set(style_id, &opts.text)?;
    let (placed, lines) = layout(&fonts, &opts.text, opts.paper);
    let pitch = line_pitch(opts.paper);
    let first = first_baseline(opts.paper);
    let page_height = ((first + lines.saturating_sub(1) as f32 * pitch + MARGIN_BOTTOM)
        .max(1754.0))
    .ceil() as u32;
    let mut content = Pixmap::new(PAGE_WIDTH, page_height)
        .ok_or_else(|| anyhow!("failed to allocate {}x{} pixmap", PAGE_WIDTH, page_height))?;
    if opts.clean_white {
        content.fill(Color::from_rgba8(255, 255, 255, 255));
    } else {
        content.fill(Color::from_rgba8(253, 253, 251, 255));
        draw_paper(&mut content, opts.paper, lines);
        apply_paper_texture(&mut content, opts.seed);
    }

    let mut rng = StdRng::seed_from_u64(opts.seed);
    let color = opts.pen.rgb();
    let phase: f32 = rng.random_range(0.0..6.28);
    for p in &placed {
        // Baseline wave: gentle sine + per-letter jitter.
        let wave = (p.x * 0.012 + phase).sin() * 1.8;
        let jitter_y: f32 = rng.random_range(-1.2..1.2);
        let angle: f32 = rng.random_range(-2.0..2.0);
        let shear: f32 = rng.random_range(-0.06..0.10); // handwriting leans right
        let pressure: f32 = rng.random_range(0.72..1.0);
        let mut placed_j = PlacedGlyph {
            font_id: p.font_id,
            glyph_id: p.glyph_id,
            ch: p.ch,
            x: p.x + rng.random_range(-0.8..0.8),
            baseline_y: p.baseline_y + wave + jitter_y,
            x_offset: p.x_offset,
            y_offset: p.y_offset,
        };
        let _ = &mut placed_j;
        if let Some(sample) = &opts.font_sample {
            if let Some(g) = sample.glyphs.get(&p.ch) {
                blit_sample_glyph(
                    &mut content,
                    g,
                    placed_j.x,
                    placed_j.baseline_y,
                    angle,
                    shear,
                    pressure,
                    color,
                );
                continue;
            }
        }
        if p.ch != ' ' {
            let font = fonts.font(p.font_id);
            draw_shaped_glyph(&mut content, &font.ab, &placed_j, angle, shear, pressure, color);
        }
    }
    let mut pix = if opts.clean_white {
        content
    } else {
        let mut desk = compose_desk(&content, opts.seed);
        apply_photo_light(&mut desk);
        apply_vignette(&mut desk);
        desk
    };
    let _ = &mut pix;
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

    fn test_opts(text: &str) -> HandwriteOptions {
        HandwriteOptions {
            text: text.to_string(),
            paper: PaperType::Lined,
            pen: Pen::Blue,
            seed: 42,
            font_sample: None,
            handwriting_style: StyleChoice::Style(1),
            clean_white: false,
        }
    }

    fn pixels(png: &[u8]) -> image::RgbaImage {
        image::load_from_memory(png)
            .expect("valid PNG")
            .to_rgba8()
    }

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
    fn style_registry_has_ten() {
        assert_eq!(STYLES.len(), 10);
        for (i, s) in STYLES.iter().enumerate() {
            assert_eq!(s.id, i as u8 + 1);
            assert!(!s.name.is_empty());
            assert!(s.file.ends_with(".ttf"));
        }
    }

    #[test]
    fn style_one_is_cursive_not_dejavu() {
        let caveat = LoadedFont::from_bytes(STYLES[0].bytes).expect("Caveat must parse");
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
        let (w, h) = a_bounds(&caveat.ab);
        assert!(w > 0.0 && h > 0.0);
        assert!(
            w < h * 0.85,
            "Caveat 'A' should be narrow (w={w}, h={h}), not wide like DejaVu"
        );
        if let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") {
            if let Some(dj) = font_from_bytes(bytes) {
                let (dw, _dh) = a_bounds(&dj);
                assert!(
                    dw > w * 1.2,
                    "DejaVu 'A' (w={dw}) should be much wider than Caveat 'A' (w={w})"
                );
            }
        }
    }

    #[test]
    fn render_is_deterministic() {
        let opts = test_opts("Hello world, this is a test.");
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
    fn random_style_is_deterministic_for_seed() {
        let mut a = test_opts("Salom dunyo.");
        a.handwriting_style = StyleChoice::Random;
        a.seed = 7;
        let png_a = render(&a).expect("render");
        let png_b = render(&a).expect("render");
        assert_eq!(png_a, png_b);
        // Different seeds pick different styles (almost surely different bytes).
        let mut c = test_opts("Salom dunyo.");
        c.handwriting_style = StyleChoice::Random;
        c.seed = 8;
        let png_c = render(&c).expect("render");
        assert_ne!(png_a, png_c);
        assert_eq!(StyleChoice::Random.resolve(7), StyleChoice::Random.resolve(7));
    }

    #[test]
    fn all_ten_styles_render() {
        for id in 1..=10u8 {
            let mut opts = test_opts("Salom dunyo! The quick brown fox 123.");
            opts.handwriting_style = StyleChoice::Style(id);
            let png = render(&opts).expect("render");
            assert!(png.starts_with(&[0x89, b'P', b'N', b'G']), "style {id}");
            assert!(png.len() > 1000, "style {id} too small");
        }
    }

    #[test]
    fn styles_produce_different_output() {
        let mut a = test_opts("Salom dunyo! The quick brown fox.");
        a.handwriting_style = StyleChoice::Style(1);
        let mut b = test_opts("Salom dunyo! The quick brown fox.");
        b.handwriting_style = StyleChoice::Style(7);
        assert_ne!(render(&a).unwrap(), render(&b).unwrap());
    }

    #[test]
    fn cyrillic_fallback_in_latin_only_style() {
        // Patrick Hand (7) has no Cyrillic at all: Russian must fall back
        // to Caveat and still render real glyphs, not .notdef boxes.
        let set = load_font_set(7, "Привет мир").expect("font set");
        let word = shape_word(&set, "Привет");
        let glyphs: Vec<&ShapedGlyph> =
            word.runs.iter().flat_map(|r| r.glyphs.iter()).collect();
        assert!(!glyphs.is_empty());
        assert!(glyphs.iter().all(|g| g.glyph_id != 0), "no .notdef tofu");
        assert!(
            glyphs.iter().any(|g| g.font_id == FontId::Cyrillic),
            "Cyrillic run must use the fallback face"
        );
        let mut opts = test_opts("Привет, мир! Это тестовая запись.");
        opts.handwriting_style = StyleChoice::Style(7);
        let png = render(&opts).expect("render");
        assert!(png.len() > 1000);
    }

    #[test]
    fn kazakh_letters_render_in_every_style() {
        // ә ғ қ ң ө ұ ү һ і — full Kazakh set, in every style (fallback
        // covers the styles whose own font lacks them).
        for id in 1..=10u8 {
            let mut opts = test_opts("Қазақстан: ә ғ қ ң ө ұ ү һ і.");
            opts.handwriting_style = StyleChoice::Style(id);
            let png = render(&opts).expect("render");
            assert!(png.len() > 1000, "style {id} failed Kazakh text");
        }
    }

    #[test]
    fn uzbek_apostrophes_render() {
        let mut opts = test_opts("O‘zbek tili, g‘alaba, o‘qituvchi.");
        opts.handwriting_style = StyleChoice::Style(7);
        let png = render(&opts).expect("render");
        assert!(png.len() > 1000);
    }

    #[test]
    fn arabic_rtl_shapes_and_renders() {
        let set = load_font_set(1, "السلام عليكم").expect("font set");
        let word = shape_word(&set, "السلام");
        assert!(word.runs.iter().all(|r| r.rtl), "Arabic run must be RTL");
        let glyphs: Vec<&ShapedGlyph> =
            word.runs.iter().flat_map(|r| r.glyphs.iter()).collect();
        assert!(!glyphs.is_empty());
        assert!(glyphs.iter().all(|g| g.glyph_id != 0), "no .notdef tofu");
        assert!(
            glyphs.iter().any(|g| g.font_id == FontId::Arabic),
            "Arabic run must use the Marhey fallback face"
        );
        let mut opts = test_opts("السلام عليكم، هذا اختبار للخط العربي.");
        opts.handwriting_style = StyleChoice::Random;
        opts.seed = 3;
        let png = render(&opts).expect("render");
        assert!(png.len() > 1000);
        // RTL paragraph: ink must reach the right side of the page.
        let img = pixels(&png);
        let mut ink_right = 0usize;
        for y in 100..400 {
            for x in 900..1200 {
                let p = img.get_pixel(x, y);
                if p[2] < 200 && p[0] < 200 {
                    ink_right += 1;
                }
            }
        }
        assert!(ink_right > 50, "RTL text should put ink on the right side");
    }

    #[test]
    fn hindi_devanagari_renders() {
        let set = load_font_set(1, "नमस्ते दुनिया").expect("font set");
        let word = shape_word(&set, "नमस्ते");
        let glyphs: Vec<&ShapedGlyph> =
            word.runs.iter().flat_map(|r| r.glyphs.iter()).collect();
        assert!(!glyphs.is_empty());
        assert!(glyphs.iter().all(|g| g.glyph_id != 0));
        assert!(glyphs.iter().any(|g| g.font_id == FontId::Devanagari));
        let mut opts = test_opts("नमस्ते दुनिया, यह हिंदी में एक परीक्षण है।");
        opts.handwriting_style = StyleChoice::Style(3);
        let png = render(&opts).expect("render");
        assert!(png.len() > 1000);
    }

    #[test]
    fn korean_renders() {
        let set = load_font_set(1, "안녕하세요").expect("font set");
        let word = shape_word(&set, "안녕하세요");
        let glyphs: Vec<&ShapedGlyph> =
            word.runs.iter().flat_map(|r| r.glyphs.iter()).collect();
        assert!(!glyphs.is_empty());
        assert!(glyphs.iter().all(|g| g.glyph_id != 0));
        assert!(glyphs.iter().any(|g| g.font_id == FontId::Hangul));
        let mut opts = test_opts("안녕하세요, 이것은 한국어 테스트입니다.");
        opts.handwriting_style = StyleChoice::Style(5);
        let png = render(&opts).expect("render");
        assert!(png.len() > 1000);
    }

    #[test]
    fn japanese_renders() {
        let set = load_font_set(1, "こんにちは漢字").expect("font set");
        let word = shape_word(&set, "こんにちは");
        let glyphs: Vec<&ShapedGlyph> =
            word.runs.iter().flat_map(|r| r.glyphs.iter()).collect();
        assert!(!glyphs.is_empty());
        assert!(glyphs.iter().all(|g| g.glyph_id != 0));
        assert!(glyphs.iter().any(|g| g.font_id == FontId::Japanese));
        let mut opts = test_opts("こんにちは、これは日本語のテストです。漢字も書けます。");
        opts.handwriting_style = StyleChoice::Style(9);
        let png = render(&opts).expect("render");
        assert!(png.len() > 1000);
    }

    #[test]
    fn render_papers() {
        for paper in [PaperType::MathGrid, PaperType::Print] {
            let mut opts = test_opts("Grid test 123");
            opts.paper = paper;
            let png = render(&opts).expect("render");
            assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        }
    }

    #[test]
    fn math_grid_has_grid_and_right_margin() {
        let mut opts = test_opts("a b c");
        opts.paper = PaperType::MathGrid;
        let png = render(&opts).expect("render");
        let img = pixels(&png);
        // Light-blue grid pixels somewhere in the top strip (rotation
        // shifts exact rows, so count in a band, not one pixel).
        let mut grid = 0usize;
        for y in 20..70 {
            for x in 100..1100 {
                let p = img.get_pixel(x, y);
                if p[0] < 225 && p[2] > 210 && p[2] > p[0] + 10 {
                    grid += 1;
                }
            }
        }
        assert!(grid > 100, "math grid lines missing (found {grid})");
        // Red margin line on the RIGHT side.
        let mut margin = 0usize;
        for y in 300..1700 {
            for x in 1120..1240 {
                let p = img.get_pixel(x, y);
                if p[0] > 200 && p[1] < 200 && p[2] < 200 {
                    margin += 1;
                }
            }
        }
        assert!(margin > 100, "right red margin line missing (found {margin})");
    }

    #[test]
    fn lined_baseline_touches_line() {
        let opts = test_opts("Hello world");
        let png = render(&opts).expect("render");
        let img = pixels(&png);
        // Ruled-line coloured pixels in the band around the first baseline
        // (y=130, rotation shifts it a few px at the edges).
        let lineish = |p: &image::Rgba<u8>| p[2] > 200 && p[0] < 225 && p[2] > p[0];
        let mut on_line = 0usize;
        for y in 110..150 {
            for x in 500..1100 {
                if lineish(img.get_pixel(x, y)) {
                    on_line += 1;
                }
            }
        }
        assert!(on_line > 500, "ruled line missing at baseline (found {on_line})");
        // No ruled line in the gap between line 1 (130) and line 2 (226).
        let mut in_gap = 0usize;
        for y in 160..210 {
            for x in 500..1100 {
                if lineish(img.get_pixel(x, y)) {
                    in_gap += 1;
                }
            }
        }
        assert!(in_gap < 50, "unexpected ruled line in the gap (found {in_gap})");
    }

    #[test]
    fn clean_white_has_no_lines_or_desk() {
        let mut opts = test_opts("Hello world");
        opts.clean_white = true;
        let png = render(&opts).expect("render");
        let img = pixels(&png);
        // Pure white where a ruled line would be, and at the corners
        // (no desk background, no shadow, no gradient).
        for (x, y) in [(500, 130), (5, 5), (1235, 5), (5, 1749)] {
            let p = img.get_pixel(x, y);
            assert_eq!((p[0], p[1], p[2]), (255, 255, 255), "pixel ({x},{y}) not white");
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
