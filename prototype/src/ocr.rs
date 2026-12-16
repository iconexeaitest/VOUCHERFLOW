//! OCR for scanned bank statements: the open-source ocrs engine (MIT/Apache-2.0) with its text
//! detection and recognition models, built into the exe. Runs on the PC; no image leaves it.
use std::sync::OnceLock;

static DET: &[u8] = include_bytes!("../models/text-detection.onnx");
static REC: &[u8] = include_bytes!("../models/text-recognition.onnx");
static ENGINE: OnceLock<Result<ocrs::OcrEngine, String>> = OnceLock::new();

fn engine() -> Result<&'static ocrs::OcrEngine, String> {
    ENGINE
        .get_or_init(|| {
            let det = rten::Model::load_static_slice(DET).map_err(|e| format!("OCR detection model: {e}"))?;
            let rec = rten::Model::load_static_slice(REC).map_err(|e| format!("OCR recognition model: {e}"))?;
            ocrs::OcrEngine::new(ocrs::OcrEngineParams { detection_model: Some(det), recognition_model: Some(rec), ..Default::default() }).map_err(|e| format!("OCR engine: {e}"))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

/// Text lines of one page image, top to bottom. Words on one line are joined with two spaces so
/// that columns stay apart for the row reader.
pub fn image_text(img: &image::DynamicImage) -> Result<String, String> {
    let rgb = img.to_rgb8();
    let e = engine()?;
    let src = ocrs::ImageSource::from_bytes(rgb.as_raw(), rgb.dimensions()).map_err(|e| format!("OCR image: {e}"))?;
    let input = e.prepare_input(src).map_err(|e| format!("OCR input: {e}"))?;
    let words = e.detect_words(&input).map_err(|e| format!("OCR detection: {e}"))?;
    let lines = e.find_text_lines(&input, &words);
    let text = e.recognize_text(&input, &lines).map_err(|e| format!("OCR recognition: {e}"))?;
    Ok(text.iter().flatten().map(|l| l.words().map(|w| w.to_string()).collect::<Vec<_>>().join("  ")).collect::<Vec<_>>().join("\n"))
}

/// A scanned image file (PNG or JPEG) of a statement page.
pub fn file_text(bytes: &[u8]) -> Result<String, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("The image could not be read: {e}"))?;
    image_text(&img)
}

/// The page images of a scanned PDF (JPEG, or 8-bit grey or RGB with Flate or no filter).
pub fn pdf_images(doc: &lopdf::Document) -> Result<Vec<Vec<image::DynamicImage>>, String> {
    let mut pages = vec![];
    for (_, pid) in doc.get_pages() {
        let mut imgs = vec![];
        let (res, ids) = doc.get_page_resources(pid).map_err(|e| e.to_string())?;
        let mut dicts: Vec<&lopdf::Dictionary> = res.into_iter().collect();
        for id in ids {
            if let Ok(d) = doc.get_dictionary(id) {
                dicts.push(d);
            }
        }
        for d in dicts {
            let Ok(xo) = d.get(b"XObject").and_then(|o| doc.dereference(o).map(|(_, o)| o)).and_then(|o| o.as_dict()) else { continue };
            for (_, r) in xo.iter() {
                let Ok(stream) = r.as_reference().and_then(|id| doc.get_object(id)).and_then(|o| o.as_stream()) else { continue };
                if stream.dict.get(b"Subtype").and_then(|s| s.as_name()).map(|n| n != b"Image").unwrap_or(true) {
                    continue;
                }
                if let Some(img) = decode(doc, stream)? {
                    imgs.push(img);
                }
            }
        }
        pages.push(imgs);
    }
    Ok(pages)
}

fn decode(doc: &lopdf::Document, s: &lopdf::Stream) -> Result<Option<image::DynamicImage>, String> {
    let filters: Vec<Vec<u8>> = match s.dict.get(b"Filter") {
        Ok(lopdf::Object::Name(n)) => vec![n.clone()],
        Ok(lopdf::Object::Array(a)) => a.iter().filter_map(|o| o.as_name().ok().map(|n| n.to_vec())).collect(),
        _ => vec![],
    };
    if filters.iter().any(|f| f == b"DCTDecode") {
        return image::load_from_memory_with_format(&s.content, image::ImageFormat::Jpeg).map(Some).map_err(|e| format!("Scanned page (JPEG): {e}"));
    }
    if filters.iter().any(|f| f != b"FlateDecode") {
        let names: Vec<String> = filters.iter().map(|f| String::from_utf8_lossy(f).to_string()).collect();
        return Err(format!("This scanned PDF stores pages as {} images, which VoucherFlow cannot read. Scan again as JPEG or PNG, or ask the bank for a CSV.", names.join("+")));
    }
    let data = if filters.is_empty() { s.content.clone() } else { s.decompressed_content().map_err(|e| e.to_string())? };
    let num = |k: &[u8]| s.dict.get(k).ok().and_then(|o| o.as_i64().ok()).unwrap_or(0) as u32;
    let (w, h, bpc) = (num(b"Width"), num(b"Height"), num(b"BitsPerComponent"));
    let cs = s.dict.get(b"ColorSpace").ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_name().ok().map(|n| n.to_vec())).unwrap_or_default();
    if bpc != 8 {
        return Ok(None);
    }
    Ok(match cs.as_slice() {
        b"DeviceGray" => image::GrayImage::from_raw(w, h, data).map(image::DynamicImage::ImageLuma8),
        b"DeviceRGB" => image::RgbImage::from_raw(w, h, data).map(image::DynamicImage::ImageRgb8),
        _ => None,
    })
}
