//! Full Document Studio: PDF tools, smart scanner, academic .docx and
//! .pptx builders. All OOXML is built by hand with the `zip` crate —
//! no external office dependency, no templates.

use anyhow::{anyhow, Context, Result};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use std::io::Write;
use std::path::Path;

// ---------------------------------------------------------------------------
// PDF helpers
// ---------------------------------------------------------------------------

pub fn pdf_page_count(path: &Path) -> Result<u32> {
    let doc = Document::load(path).with_context(|| format!("cannot load PDF {}", path.display()))?;
    Ok(doc.get_pages().len() as u32)
}

fn load_pdf(path: &Path) -> Result<Document> {
    Document::load(path).with_context(|| format!("cannot load PDF {}", path.display()))
}

/// Split: keep only `pages` (1-based), drop the rest.
pub fn pdf_split(input: &Path, pages: &[u32], out: &Path) -> Result<u32> {
    let mut doc = load_pdf(input)?;
    let total = doc.get_pages().len() as u32;
    for p in pages {
        if *p == 0 || *p > total {
            return Err(anyhow!(
                "page {} out of range (document has {} pages)",
                p,
                total
            ));
        }
    }
    let keep: std::collections::HashSet<u32> = pages.iter().copied().collect();
    let drop: Vec<u32> = (1..=total).filter(|p| !keep.contains(p)).collect();
    doc.delete_pages(&drop);
    doc.save(out)
        .with_context(|| format!("cannot save {}", out.display()))?;
    Ok(pages.len() as u32)
}

/// Merge several PDFs into one (adapted from the lopdf merge example).
pub fn pdf_merge(inputs: &[&Path], out: &Path) -> Result<u32> {
    if inputs.is_empty() {
        return Err(anyhow!("pdf-merge needs at least one input file"));
    }
    let mut merged = Document::with_version("1.5");
    let mut max_id = 1u32;
    let mut total_pages = 0u32;
    let mut pages_map: std::collections::BTreeMap<lopdf::ObjectId, Object> =
        std::collections::BTreeMap::new();
    let mut catalog: Option<(lopdf::ObjectId, Object)> = None;
    let mut pages_root: Option<(lopdf::ObjectId, Object)> = None;

    for input in inputs {
        let mut doc = load_pdf(input)?;
        let n = doc.get_pages().len() as u32;
        total_pages += n;
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;
        for (page_num, page_id) in doc.get_pages() {
            let _ = page_num;
            if let Ok(obj) = doc.get_object(page_id) {
                pages_map.insert(page_id, obj.clone());
            }
        }
        for (id, object) in doc.objects.into_iter() {
            match object.type_name().unwrap_or(b"") {
                b"Catalog" => {
                    if catalog.is_none() {
                        catalog = Some((id, object));
                    }
                }
                b"Pages" => {
                    if pages_root.is_none() {
                        pages_root = Some((id, object));
                    }
                }
                b"Page" => {} // handled via pages_map
                b"Outlines" | b"Outline" => {}
                _ => {
                    merged.objects.insert(id, object);
                }
            }
        }
    }
    let (pages_id, pages_obj) = pages_root.ok_or_else(|| anyhow!("no Pages root found"))?;
    let (catalog_id, catalog_obj) = catalog.ok_or_else(|| anyhow!("no Catalog found"))?;
    for (page_id, object) in pages_map.iter() {
        if let Ok(mut dict) = object.as_dict().cloned() {
            dict.set("Parent", pages_id);
            merged
                .objects
                .insert(*page_id, Object::Dictionary(dict));
        }
    }
    if let Ok(dict) = pages_obj.as_dict() {
        let mut dict = dict.clone();
        dict.set("Count", total_pages);
        dict.set(
            "Kids",
            pages_map
                .keys()
                .map(|id| Object::Reference(*id))
                .collect::<Vec<_>>(),
        );
        merged.objects.insert(pages_id, Object::Dictionary(dict));
    }
    if let Ok(dict) = catalog_obj.as_dict() {
        let mut dict = dict.clone();
        dict.set("Pages", pages_id);
        dict.remove(b"Outlines");
        merged.objects.insert(catalog_id, Object::Dictionary(dict));
    }
    merged.trailer.set("Root", catalog_id);
    merged.max_id = merged.objects.len() as u32;
    merged.renumber_objects();
    merged
        .save(out)
        .with_context(|| format!("cannot save {}", out.display()))?;
    Ok(total_pages)
}

/// Re-save with object-stream compression. The output is guaranteed to be
/// no larger than the input: if compressing would grow the file (possible
/// for tiny already-compressed streams), the plain re-save is used instead.
/// Returns (before, after) sizes.
pub fn pdf_compress(input: &Path, out: &Path) -> Result<(u64, u64)> {
    let before = std::fs::metadata(input)?.len();
    let mut compressed = load_pdf(input)?;
    compressed.compress();
    let mut compressed_bytes: Vec<u8> = Vec::new();
    compressed
        .save_to(&mut compressed_bytes)
        .context("cannot serialize compressed PDF")?;
    let mut plain = load_pdf(input)?;
    let mut plain_bytes: Vec<u8> = Vec::new();
    plain
        .save_to(&mut plain_bytes)
        .context("cannot serialize PDF")?;
    // The input may already be fully compressed; never make it bigger.
    let original_bytes = std::fs::read(input)?;
    let mut chosen = original_bytes;
    if compressed_bytes.len() < chosen.len() {
        chosen = compressed_bytes;
    }
    if plain_bytes.len() < chosen.len() {
        chosen = plain_bytes;
    }
    std::fs::write(out, &chosen).with_context(|| format!("cannot save {}", out.display()))?;
    let after = std::fs::metadata(out)?.len();
    Ok((before, after))
}

/// Build a multi-page PDF from images (one image per page, JPEG DCT stream).
pub fn pdf_from_images(inputs: &[&Path], out: &Path) -> Result<u32> {
    if inputs.is_empty() {
        return Err(anyhow!("pdf-from-images needs at least one image"));
    }
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for (i, input) in inputs.iter().enumerate() {
        let img = image::open(input)
            .with_context(|| format!("cannot open image {}", input.display()))?;
        let rgb = img.to_rgb8();
        let (w, h) = (rgb.width(), rgb.height());
        // Encode as JPEG (quality 88) for a compact DCT stream.
        let mut jpeg: Vec<u8> = Vec::new();
        {
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 88);
            enc.encode_image(&rgb)
                .context("failed to encode JPEG for PDF")?;
        }
        // Fit the image onto an A4 page, preserving aspect.
        let page_w = 595.0f32;
        let page_h = 842.0f32;
        let scale = (page_w / w as f32).min(page_h / h as f32);
        let draw_w = w as f32 * scale;
        let draw_h = h as f32 * scale;
        let x = (page_w - draw_w) / 2.0;
        let y = (page_h - draw_h) / 2.0;
        let image_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => w,
                "Height" => h,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            jpeg,
        ));
        let resources_id = doc.add_object(dictionary! {
            "XObject" => dictionary! {
                "Im1" => image_id,
            },
        });
        let content = Content {
            operations: vec![
                Operation::new("q", vec![]),
                Operation::new(
                    "cm",
                    vec![
                        draw_w.into(),
                        0.into(),
                        0.into(),
                        draw_h.into(),
                        x.into(),
                        y.into(),
                    ],
                ),
                Operation::new("Do", vec!["Im1".into()]),
                Operation::new("Q", vec![]),
            ],
        };
        let content_id =
            doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        kids.push(page_id.into());
        let _ = i;
    }
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => kids,
        "Count" => inputs.len() as u32,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.compress();
    doc.save(out)
        .with_context(|| format!("cannot save {}", out.display()))?;
    Ok(inputs.len() as u32)
}

// ---------------------------------------------------------------------------
// Smart scanner filter
// ---------------------------------------------------------------------------

/// Rotate a grayscale image by `angle_deg` (bilinear sampling, white fill).
fn rotate_gray(img: &image::GrayImage, angle_deg: f32) -> image::GrayImage {
    let (w, h) = img.dimensions();
    let th = angle_deg.to_radians();
    let (cos, sin) = (th.cos(), th.sin());
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let mut out = image::GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            // Inverse rotation.
            let sx = cos * dx + sin * dy + cx;
            let sy = -sin * dx + cos * dy + cy;
            let x0 = sx.floor() as i32;
            let y0 = sy.floor() as i32;
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;
            let sample = |xx: i32, yy: i32| -> f32 {
                if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                    255.0
                } else {
                    img.get_pixel(xx as u32, yy as u32).0[0] as f32
                }
            };
            let v = sample(x0, y0) * (1.0 - fx) * (1.0 - fy)
                + sample(x0 + 1, y0) * fx * (1.0 - fy)
                + sample(x0, y0 + 1) * (1.0 - fx) * fy
                + sample(x0 + 1, y0 + 1) * fx * fy;
            out.put_pixel(x, y, image::Luma([v.round() as u8]));
        }
    }
    out
}

/// Otsu threshold of a grayscale image.
fn otsu_threshold(img: &image::GrayImage) -> u8 {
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
    let mut thresh = 128u32;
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
    thresh as u8
}

/// Estimate skew: the angle whose horizontal projection has the highest
/// variance (text lines become horizontal). Returns degrees in [-4, 4].
pub fn estimate_skew_deg(img: &image::GrayImage) -> f32 {
    let small = image::imageops::resize(img, 500, 300, image::imageops::FilterType::Triangle);
    let mut best_angle = 0.0f32;
    let mut best_var = -1.0f64;
    let mut angle = -4.0f32;
    while angle <= 4.001 {
        let rot = rotate_gray(&small, angle);
        let (w, h) = rot.dimensions();
        let mut row_sum = vec![0f64; h as usize];
        for y in 0..h {
            let mut s = 0f64;
            for x in 0..w {
                s += rot.get_pixel(x, y).0[0] as f64;
            }
            row_sum[y as usize] = s;
        }
        let mean = row_sum.iter().sum::<f64>() / row_sum.len() as f64;
        let var = row_sum.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>();
        if var > best_var {
            best_var = var;
            best_angle = angle;
        }
        angle += 0.5;
    }
    best_angle
}

/// Smart scanner: deskew (when detectable) + high-contrast black/white.
pub fn scan_image(input: &Path, out: &Path) -> Result<(f32, u8)> {
    let img = image::open(input)
        .with_context(|| format!("cannot open image {}", input.display()))?;
    let gray = img.to_luma8();
    let skew = estimate_skew_deg(&gray);
    let deskewed = if skew.abs() > 0.25 {
        rotate_gray(&gray, -skew)
    } else {
        gray
    };
    let thresh = otsu_threshold(&deskewed);
    let (w, h) = deskewed.dimensions();
    let mut binary = image::GrayImage::new(w, h);
    for (x, y, p) in deskewed.enumerate_pixels() {
        let v = if p.0[0] <= thresh { 0u8 } else { 255u8 };
        binary.put_pixel(x, y, image::Luma([v]));
    }
    binary
        .save(out)
        .with_context(|| format!("cannot save {}", out.display()))?;
    Ok((skew, thresh))
}

// ---------------------------------------------------------------------------
// OOXML helpers
// ---------------------------------------------------------------------------

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn write_zip(out: &Path, files: &[(&str, String)]) -> Result<()> {
    let f = std::fs::File::create(out)
        .with_context(|| format!("cannot create {}", out.display()))?;
    let mut zip = zip::ZipWriter::new(f);
    for (name, content) in files {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(*name, options)
            .with_context(|| format!("cannot add {} to zip", name))?;
        zip.write_all(content.as_bytes())?;
    }
    zip.finish().context("cannot finish zip archive")?;
    Ok(())
}

fn core_props(title: &str, author: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:creator>{}</dc:creator><cp:lastModifiedBy>{}</cp:lastModifiedBy><dcterms:created xsi:type=\"dcterms:W3CDTF\">2026-12-06T00:00:00Z</dcterms:created></cp:coreProperties>",
        xml_escape(title),
        xml_escape(author),
        xml_escape(author)
    )
}

// ---------------------------------------------------------------------------
// .docx builder (academic referat)
// ---------------------------------------------------------------------------

/// Build a real .docx: title page, table of contents field, headings,
/// justified body, page numbers in the footer.
pub fn build_docx(
    title: &str,
    author: &str,
    sections: &[(String, String)],
    out: &Path,
) -> Result<()> {
    let mut body = String::new();
    // Title page.
    body.push_str(&format!(
        "<w:p><w:pPr><w:pStyle w:val=\"Title\"/><w:jc w:val=\"center\"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>",
        xml_escape(title)
    ));
    body.push_str(&format!(
        "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"28\"/></w:rPr><w:t>Referat</w:t></w:r></w:p>"
    ));
    body.push_str(&format!(
        "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"24\"/></w:rPr><w:t>Muallif: {}</w:t></w:r></w:p>",
        xml_escape(author)
    ));
    body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
    // Table of contents (field; Word updates it on open).
    body.push_str("<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t>Mundarija</w:t></w:r></w:p>");
    body.push_str(
        "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> TOC \\o \"1-3\" \\h \\z \\u </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>Mundarija Word da yangilanadi (Update Field).</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>",
    );
    for (heading, text) in sections {
        body.push_str(&format!(
            "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>",
            xml_escape(heading)
        ));
        for para in text.split('\n') {
            if para.trim().is_empty() {
                continue;
            }
            body.push_str(&format!(
                "<w:p><w:pPr><w:jc w:val=\"both\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                xml_escape(para)
            ));
        }
    }
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{}\
        <w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/><w:footerReference w:type=\"default\" r:id=\"rId6\"/><w:pgNumType w:fmt=\"decimal\"/></w:sectPr></w:body></w:document>",
        body
    );
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/><w:sz w:val="28"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="360" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/><w:pPr><w:jc w:val="both"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:jc w:val="center"/><w:spacing w:before="480" w:after="240"/></w:pPr><w:rPr><w:b/><w:sz w:val="52"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360" w:after="120"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="120"/></w:pPr><w:rPr><w:b/><w:sz w:val="28"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Footer"><w:name w:val="footer"/><w:basedOn w:val="Normal"/><w:pPr><w:jc w:val="center"/></w:pPr><w:rPr><w:sz w:val="20"/></w:rPr></w:style></w:styles>"#;
    let footer = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:pPr><w:pStyle w:val="Footer"/></w:pPr><w:r><w:t>Sahifa </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#;
    let font_table = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:font w:name="Times New Roman"><w:family w:val="roman"/><w:pitch w:val="variable"/></w:font><w:font w:name="Calibri"><w:family w:val="swiss"/><w:pitch w:val="variable"/></w:font></w:fonts>"#;
    let settings = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:zoom w:percent="100"/><w:defaultTabStop w:val="720"/><w:updateFields w:val="true"/></w:settings>"#;
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/><Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/></Relationships>"#;
    let app_props = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>inkflow</Application><DocSecurity>0</DocSecurity></Properties>"
    );
    write_zip(
        out,
        &[
            ("[Content_Types].xml", content_types.to_string()),
            ("_rels/.rels", rels.to_string()),
            ("docProps/core.xml", core_props(title, author)),
            ("docProps/app.xml", app_props),
            ("word/document.xml", document),
            ("word/styles.xml", styles.to_string()),
            ("word/fontTable.xml", font_table.to_string()),
            ("word/footer1.xml", footer.to_string()),
            ("word/settings.xml", settings.to_string()),
            ("word/_rels/document.xml.rels", doc_rels.to_string()),
        ],
    )
}

// ---------------------------------------------------------------------------
// .pptx builder (strict light design: white bg, #1D4ED8 accent only)
// ---------------------------------------------------------------------------

const PPTX_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PPTX_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PPTX_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

fn pptx_textbox(
    id: u32,
    name: &str,
    x: i64,
    y: i64,
    cx: i64,
    cy: i64,
    paragraphs: &[(String, i32, bool, &str)],
) -> String {
    // paragraphs: (text, font size in 1/100 pt, bold, color hex)
    let mut body = String::new();
    for (text, size, bold, color) in paragraphs {
        let b = if *bold { "<a:b/>" } else { "" };
        body.push_str(&format!(
            "<a:p><a:pPr><a:buChar char=\"\\u2022\"/></a:pPr><a:r><a:rPr lang=\"en-US\" sz=\"{}\" dirty=\"0\">{}\
            <a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:latin typeface=\"Calibri\"/></a:rPr><a:t>{}</a:t></a:r></a:p>",
            size,
            b,
            color,
            xml_escape(text)
        ));
    }
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{}\" name=\"{}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
        <p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
        <p:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/>{}</p:txBody></p:sp>",
        id, name, x, y, cx, cy, body
    )
}

fn pptx_title_textbox(id: u32, name: &str, x: i64, y: i64, cx: i64, cy: i64, text: &str, size: i32, color: &str, align: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{}\" name=\"{}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
        <p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
        <p:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/>\
        <a:p><a:pPr algn=\"{}\"/><a:r><a:rPr lang=\"en-US\" sz=\"{}\" dirty=\"0\"><a:b/><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:latin typeface=\"Calibri\"/></a:rPr><a:t>{}</a:t></a:r></a:p>\
        </p:txBody></p:sp>",
        id, name, x, y, cx, cy, align, size, color, xml_escape(text)
    )
}

fn pptx_accent_bar(id: u32, x: i64, y: i64, cx: i64, cy: i64) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{}\" name=\"Accent\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
        <p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
        <a:solidFill><a:srgbClr val=\"1D4ED8\"/></a:solidFill></p:spPr>\
        <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>",
        id, x, y, cx, cy
    )
}

fn pptx_slide_xml(shapes: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <p:sld xmlns:a=\"{}\" xmlns:r=\"{}\" xmlns:p=\"{}\">\
        <p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>\
        <p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
        <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
        {}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>",
        PPTX_A, PPTX_R, PPTX_P, shapes
    )
}

/// Build a real .pptx: title slide + content slides, white background,
/// #1D4ED8 accent only.
pub fn build_pptx(title: &str, slides: &[(String, String)], out: &Path) -> Result<()> {
    let total_slides = slides.len() + 1; // + title slide
    let mut files: Vec<(String, String)> = Vec::new();

    // --- slides ---
    // Title slide.
    let title_shapes = format!(
        "{}{}",
        pptx_accent_bar(2, 457200, 2743200, 640080, 68580),
        pptx_title_textbox(
            3,
            "Title",
            457200,
            2286000,
            11277600,
            1371600,
            title,
            4400,
            "0F172A",
            "ctr"
        )
    ) + &pptx_title_textbox(
        4,
        "Subtitle",
        457200,
        3848100,
        11277600,
        457200,
        "inkflow — talabalar uchun AI Agent",
        2000,
        "64748B",
        "ctr",
    );
    files.push(("ppt/slides/slide1.xml".to_string(), pptx_slide_xml(&title_shapes)));
    // Content slides.
    for (i, (heading, body)) in slides.iter().enumerate() {
        let bullets: Vec<(String, i32, bool, &str)> = body
            .split('\n')
            .filter(|l| !l.trim().is_empty())
            .map(|l| (l.trim().to_string(), 1800, false, "0F172A"))
            .collect();
        let bullets = if bullets.is_empty() {
            vec![(body.clone(), 1800, false, "0F172A")]
        } else {
            bullets
        };
        let shapes = format!(
            "{}{}{}",
            pptx_accent_bar(2, 457200, 457200, 640080, 68580),
            pptx_title_textbox(3, "Title", 457200, 640080, 11277600, 914400, heading, 2800, "1D4ED8", "l"),
            pptx_textbox(4, "Body", 457200, 1828800, 11277600, 4114800, &bullets)
        );
        files.push((
            format!("ppt/slides/slide{}.xml", i + 2),
            pptx_slide_xml(&shapes),
        ));
    }
    // Slide rels (each slide -> blank layout).
    for i in 1..=total_slides {
        files.push((
            format!("ppt/slides/_rels/slide{}.xml.rels", i),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
                <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/></Relationships>"
            ),
        ));
    }
    // Presentation.
    let mut sld_id_lst = String::new();
    for i in 1..=total_slides {
        sld_id_lst.push_str(&format!(
            "<p:sldId id=\"{}\" r:id=\"rId{}\"/>",
            255 + i,
            i
        ));
    }
    let presentation = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <p:presentation xmlns:a=\"{}\" xmlns:r=\"{}\" xmlns:p=\"{}\">\
        <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId{}\"/></p:sldMasterIdLst>\
        <p:sldIdLst>{}</p:sldIdLst>\
        <p:sldSz cx=\"12192000\" cy=\"6858000\" type=\"screen16x9\"/>\
        <p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>",
        PPTX_A,
        PPTX_R,
        PPTX_P,
        total_slides + 1,
        sld_id_lst
    );
    files.push(("ppt/presentation.xml".to_string(), presentation));
    // Presentation rels.
    let mut pres_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for i in 1..=total_slides {
        pres_rels.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{}.xml\"/>",
            i, i
        ));
    }
    pres_rels.push_str(&format!(
        "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/></Relationships>",
        total_slides + 1
    ));
    files.push(("ppt/_rels/presentation.xml.rels".to_string(), pres_rels));
    // Blank layout.
    let layout = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <p:sldLayout xmlns:a=\"{}\" xmlns:r=\"{}\" xmlns:p=\"{}\" type=\"blank\">\
        <p:cSld name=\"Blank\"><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
        <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
        </p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
        PPTX_A, PPTX_R, PPTX_P
    );
    files.push(("ppt/slideLayouts/slideLayout1.xml".to_string(), layout));
    files.push((
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_string(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
            <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
            <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/></Relationships>"
        ),
    ));
    // Master.
    let master = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <p:sldMaster xmlns:a=\"{}\" xmlns:r=\"{}\" xmlns:p=\"{}\">\
        <p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>\
        <p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
        <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
        </p:spTree></p:cSld>\
        <p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>\
        <p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst>\
        <p:txStyles><p:titleStyle><a:lvl1pPr algn=\"l\"><a:defRPr sz=\"3200\"><a:solidFill><a:srgbClr val=\"0F172A\"/></a:solidFill><a:latin typeface=\"Calibri\"/></a:defRPr></a:lvl1pPr></p:titleStyle>\
        <p:bodyStyle><a:lvl1pPr algn=\"l\"><a:defRPr sz=\"1800\"><a:solidFill><a:srgbClr val=\"0F172A\"/></a:solidFill><a:latin typeface=\"Calibri\"/></a:defRPr></a:lvl1pPr></p:bodyStyle>\
        <p:otherStyle><a:defPPr><a:defRPr sz=\"1800\"><a:solidFill><a:srgbClr val=\"0F172A\"/></a:solidFill><a:latin typeface=\"Calibri\"/></a:defRPr></a:defPPr></p:otherStyle></p:txStyles></p:sldMaster>",
        PPTX_A, PPTX_R, PPTX_P
    );
    files.push(("ppt/slideMasters/slideMaster1.xml".to_string(), master));
    files.push((
        "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_string(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
            <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
            <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\
            <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"../theme/theme1.xml\"/></Relationships>"
        ),
    ));
    // Theme (accent1 = #1D4ED8).
    let theme = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <a:theme xmlns:a=\"{}\" name=\"inkflow\"><a:themeElements>\
        <a:clrScheme name=\"inkflow\"><a:dk1><a:sysClr val=\"windowText\" lastClr=\"000000\"/></a:dk1>\
        <a:lt1><a:sysClr val=\"window\" lastClr=\"FFFFFF\"/></a:lt1>\
        <a:dk2><a:srgbClr val=\"0F172A\"/></a:dk2><a:lt2><a:srgbClr val=\"F8FAFC\"/></a:lt2>\
        <a:accent1><a:srgbClr val=\"1D4ED8\"/></a:accent1><a:accent2><a:srgbClr val=\"1D4ED8\"/></a:accent2>\
        <a:accent3><a:srgbClr val=\"64748B\"/></a:accent3><a:accent4><a:srgbClr val=\"94A3B8\"/></a:accent4>\
        <a:accent5><a:srgbClr val=\"E2E8F0\"/></a:accent5><a:accent6><a:srgbClr val=\"0F172A\"/></a:accent6>\
        <a:hlink><a:srgbClr val=\"1D4ED8\"/></a:hlink><a:folHlink><a:srgbClr val=\"1D4ED8\"/></a:folHlink></a:clrScheme>\
        <a:fontScheme name=\"inkflow\"><a:majorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont>\
        <a:minorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme>\
        <a:fmtScheme name=\"inkflow\"><a:fillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"lt1\"/></a:solidFill><a:solidFill><a:schemeClr val=\"dk1\"/></a:solidFill></a:fillStyleLst>\
        <a:lnStyleLst><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln></a:lnStyleLst>\
        <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>\
        <a:bgFillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"lt1\"/></a:solidFill><a:solidFill><a:schemeClr val=\"dk1\"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>\
        </a:themeElements></a:theme>",
        PPTX_A
    );
    files.push(("ppt/theme/theme1.xml".to_string(), theme));
    // Content types.
    let mut overrides = String::new();
    overrides.push_str("<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>");
    for i in 1..=total_slides {
        overrides.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>",
            i
        ));
    }
    overrides.push_str("<Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>");
    overrides.push_str("<Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>");
    overrides.push_str("<Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>");
    overrides.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>");
    overrides.push_str("<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>");
    let content_types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"xml\" ContentType=\"application/xml\"/>{}</Types>",
        overrides
    );
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>"#;
    let app_props = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>inkflow</Application><Slides>{}</Slides></Properties>",
        total_slides
    );
    let mut all: Vec<(String, String)> = vec![
        ("[Content_Types].xml".to_string(), content_types),
        ("_rels/.rels".to_string(), rels.to_string()),
        ("docProps/core.xml".to_string(), core_props(title, "inkflow")),
        ("docProps/app.xml".to_string(), app_props),
    ];
    all.extend(files);
    let refs: Vec<(&str, String)> = all.iter().map(|(n, c)| (n.as_str(), c.clone())).collect();
    write_zip(out, &refs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn zip_names(path: &Path) -> Vec<String> {
        let f = std::fs::File::open(path).unwrap();
        let mut zip = zip::ZipArchive::new(f).unwrap();
        (0..zip.len())
            .map(|i| zip.by_index(i).unwrap().name().to_string())
            .collect()
    }

    #[test]
    fn docx_is_valid_zip_with_content_types() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("test.docx");
        build_docx(
            "Test Referat",
            "Test Author",
            &[("Kirish".to_string(), "Bu kirish matni.".to_string())],
            &out,
        )
        .unwrap();
        let names = zip_names(&out);
        assert!(names.contains(&"[Content_Types].xml".to_string()));
        assert!(names.contains(&"word/document.xml".to_string()));
        assert!(names.contains(&"word/footer1.xml".to_string()));
        // document.xml must contain the title, the TOC field and the PAGE field.
        let f = std::fs::File::open(&out).unwrap();
        let mut zip = zip::ZipArchive::new(f).unwrap();
        let mut s = String::new();
        zip.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
        assert!(s.contains("Test Referat"));
        assert!(s.contains("TOC"));
        let mut ftr = String::new();
        zip.by_name("word/footer1.xml").unwrap().read_to_string(&mut ftr).unwrap();
        assert!(ftr.contains("PAGE"));
    }

    #[test]
    fn pptx_is_valid_zip_with_slides() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("test.pptx");
        build_pptx(
            "Test Taqdimot",
            &[
                ("Slayd 1".to_string(), "Birinchi nuqta\nIkkinchi nuqta".to_string()),
                ("Slayd 2".to_string(), "Yana bir nuqta".to_string()),
            ],
            &out,
        )
        .unwrap();
        let names = zip_names(&out);
        assert!(names.contains(&"[Content_Types].xml".to_string()));
        assert!(names.contains(&"ppt/slides/slide1.xml".to_string()));
        assert!(names.contains(&"ppt/slides/slide2.xml".to_string()));
        assert!(names.contains(&"ppt/slides/slide3.xml".to_string())); // title + 2
        assert!(names.contains(&"ppt/theme/theme1.xml".to_string()));
        let f = std::fs::File::open(&out).unwrap();
        let mut zip = zip::ZipArchive::new(f).unwrap();
        let mut s = String::new();
        zip.by_name("ppt/slides/slide2.xml").unwrap().read_to_string(&mut s).unwrap();
        assert!(s.contains("Slayd 1"));
        assert!(s.contains("1D4ED8")); // accent only
        assert!(!s.contains("8B5CF6")); // no purple
    }

    #[test]
    fn pdf_from_images_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let img1 = dir.path().join("a.png");
        let img2 = dir.path().join("b.png");
        let im = image::RgbImage::new(200, 300);
        im.save(&img1).unwrap();
        im.save(&img2).unwrap();
        let out = dir.path().join("out.pdf");
        let n = pdf_from_images(&[img1.as_path(), img2.as_path()], &out).unwrap();
        assert_eq!(n, 2);
        assert_eq!(pdf_page_count(&out).unwrap(), 2);
    }

    #[test]
    fn pdf_split_merge_compress() {
        let dir = tempfile::tempdir().unwrap();
        let mut imgs = Vec::new();
        for i in 0..5 {
            let p = dir.path().join(format!("p{}.png", i));
            image::RgbImage::new(100, 100).save(&p).unwrap();
            imgs.push(p);
        }
        let refs: Vec<&Path> = imgs.iter().map(|p| p.as_path()).collect();
        let src = dir.path().join("src.pdf");
        pdf_from_images(&refs, &src).unwrap();
        assert_eq!(pdf_page_count(&src).unwrap(), 5);
        let split = dir.path().join("split.pdf");
        pdf_split(&src, &[2, 3, 4], &split).unwrap();
        assert_eq!(pdf_page_count(&split).unwrap(), 3);
        let merged = dir.path().join("merged.pdf");
        pdf_merge(&[src.as_path(), split.as_path()], &merged).unwrap();
        assert_eq!(pdf_page_count(&merged).unwrap(), 8);
        let comp = dir.path().join("comp.pdf");
        let (before, after) = pdf_compress(&src, &comp).unwrap();
        assert!(after <= before);
        assert_eq!(pdf_page_count(&comp).unwrap(), 5);
        // Real shrinkage: a PDF with a large UNCOMPRESSED stream must shrink.
        let mut raw_doc = Document::with_version("1.5");
        let pages_id = raw_doc.new_object_id();
        let big_text = "Lorem ipsum dolor sit amet. ".repeat(4000);
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tj", vec![Object::string_literal(big_text.as_str())]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id =
            raw_doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = raw_doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        raw_doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_id.into()],
                "Count" => 1,
            }),
        );
        let catalog_id = raw_doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        raw_doc.trailer.set("Root", catalog_id);
        let raw_pdf = dir.path().join("raw.pdf");
        raw_doc.save(&raw_pdf).unwrap();
        let comp2 = dir.path().join("comp2.pdf");
        let (b2, a2) = pdf_compress(&raw_pdf, &comp2).unwrap();
        assert!(a2 < b2, "compressed {} should be < uncompressed {}", a2, b2);
        assert_eq!(pdf_page_count(&comp2).unwrap(), 1);
    }

    #[test]
    fn scan_produces_binary_grayscale() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("in.png");
        // Dark text lines on white, slightly rotated content is hard to
        // synthesize; just verify the pipeline yields a binary gray PNG.
        let mut im = image::GrayImage::new(400, 200);
        for y in 0..200 {
            for x in 0..400 {
                let v = if (50..60).contains(&y) || (120..130).contains(&y) { 30u8 } else { 240u8 };
                im.put_pixel(x, y, image::Luma([v]));
            }
        }
        im.save(&src).unwrap();
        let out = dir.path().join("out.png");
        let (skew, thresh) = scan_image(&src, &out).unwrap();
        assert!(skew.abs() <= 4.0);
        assert!(thresh > 0);
        let back = image::open(&out).unwrap().to_luma8();
        assert!(back.pixels().all(|p| p.0[0] == 0 || p.0[0] == 255));
    }
}
