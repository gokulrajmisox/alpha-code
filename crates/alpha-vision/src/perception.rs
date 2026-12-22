use crate::capture::now_ms;
use crate::platform::{MonitorInfo, Rect, WindowInfo};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const OCR_CACHE_CAPACITY: usize = 16;

fn ocr_cache_key(engine: &str, png_bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in engine.bytes() {
        hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    hash = (hash ^ (png_bytes.len() as u64)).wrapping_mul(0x100000001b3);
    if png_bytes.len() <= 8192 {
        for &b in png_bytes {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    } else {
        let step = (png_bytes.len() / 2048).max(1);
        let mut i = 0usize;
        while i < png_bytes.len() {
            hash = (hash ^ u64::from(png_bytes[i])).wrapping_mul(0x100000001b3);
            i += step;
        }
        hash = (hash ^ u64::from(png_bytes[png_bytes.len() - 1])).wrapping_mul(0x100000001b3);
    }
    hash
}

fn ocr_cache() -> &'static Mutex<VecDeque<(u64, OcrResult)>> {
    static CACHE: OnceLock<Mutex<VecDeque<(u64, OcrResult)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(OCR_CACHE_CAPACITY)))
}

fn lookup_ocr_cache(key: u64) -> Option<OcrResult> {
    let guard = ocr_cache().lock().ok()?;
    guard.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone())
}

fn store_ocr_cache(key: u64, res: &OcrResult) {
    if !res.available {
        return;
    }
    if let Ok(mut guard) = ocr_cache().lock() {
        if guard.iter().any(|(k, _)| *k == key) {
            return;
        }
        if guard.len() >= OCR_CACHE_CAPACITY {
            guard.pop_front();
        }
        guard.push_back((key, res.clone()));
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OcrTextBlock {
    pub text: String,
    pub bbox: Rect,
    pub confidence: f32,
    pub line_group: usize,
    pub language_hint: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OcrResult {
    pub engine: String,
    pub available: bool,
    pub status_message: String,
    pub blocks: Vec<OcrTextBlock>,
    pub full_text: String,
    pub elapsed_ms: u64,
}

impl OcrResult {
    pub fn unavailable(engine: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            engine: engine.into(),
            available: false,
            status_message: reason.into(),
            blocks: Vec::new(),
            full_text: String::new(),
            elapsed_ms: 0,
        }
    }
}

pub trait OcrEngine: Send + Sync {
    fn name(&self) -> &str;
    fn recognize_png(&self, png_bytes: &[u8]) -> OcrResult;
}

/// Real Tesseract CLI OCR adapter. Parses TSV word boxes, confidence scores, and line groups.
/// Honestly reports `available: false` when `tesseract` is not installed on PATH.
pub struct TesseractCliOcrEngine {
    binary: String,
}

impl Default for TesseractCliOcrEngine {
    fn default() -> Self {
        Self {
            binary: "tesseract".to_string(),
        }
    }
}

impl TesseractCliOcrEngine {
    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
        }
    }

    pub fn is_installed(&self) -> bool {
        std::process::Command::new(&self.binary)
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub fn parse_tesseract_tsv(tsv: &str) -> (Vec<OcrTextBlock>, String) {
        let mut blocks = Vec::new();
        let mut lines_text: Vec<String> = Vec::new();
        let mut cur_line_key: Option<(i32, i32, i32)> = None;
        let mut cur_line_idx = 0usize;
        let mut cur_words: Vec<String> = Vec::new();

        for (idx, line) in tsv.lines().enumerate() {
            if idx == 0 {
                continue; // header
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 12 {
                continue;
            }
            let level: i32 = cols[0].parse().unwrap_or(0);
            if level != 5 {
                continue; // word level
            }
            let text = cols[11].trim();
            if text.is_empty() {
                continue;
            }
            let block_num: i32 = cols[2].parse().unwrap_or(0);
            let par_num: i32 = cols[3].parse().unwrap_or(0);
            let line_num: i32 = cols[4].parse().unwrap_or(0);
            let key = (block_num, par_num, line_num);
            if cur_line_key != Some(key) {
                if !cur_words.is_empty() {
                    lines_text.push(cur_words.join(" "));
                    cur_words.clear();
                    cur_line_idx += 1;
                }
                cur_line_key = Some(key);
            }
            let x: i32 = cols[6].parse().unwrap_or(0);
            let y: i32 = cols[7].parse().unwrap_or(0);
            let w: i32 = cols[8].parse().unwrap_or(0);
            let h: i32 = cols[9].parse().unwrap_or(0);
            let conf: f32 = cols[10].parse::<f32>().unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
            cur_words.push(text.to_string());
            blocks.push(OcrTextBlock {
                text: text.to_string(),
                bbox: Rect {
                    x,
                    y,
                    width: w.max(0),
                    height: h.max(0),
                },
                confidence: conf,
                line_group: cur_line_idx,
                language_hint: None,
            });
        }
        if !cur_words.is_empty() {
            lines_text.push(cur_words.join(" "));
        }
        (blocks, lines_text.join("\n"))
    }
}

impl OcrEngine for TesseractCliOcrEngine {
    fn name(&self) -> &str {
        "tesseract-cli"
    }

    fn recognize_png(&self, png_bytes: &[u8]) -> OcrResult {
        if png_bytes.is_empty() {
            return OcrResult::unavailable(self.name(), "No frame bytes available for OCR.");
        }
        if !self.is_installed() {
            return OcrResult::unavailable(
                self.name(),
                "Tesseract OCR binary not found on PATH; install tesseract to enable local OCR.",
            );
        }
        let cache_key = ocr_cache_key(self.name(), png_bytes);
        if let Some(hit) = lookup_ocr_cache(cache_key) {
            return hit;
        }
        let start = Instant::now();
        let tmp_path = std::env::temp_dir().join(format!(
            "alpha-vision-ocr-{}-{}.png",
            std::process::id(),
            now_ms()
        ));
        if let Err(e) = std::fs::write(&tmp_path, png_bytes) {
            return OcrResult::unavailable(self.name(), format!("Failed staging OCR frame: {e}"));
        }
        let output = std::process::Command::new(&self.binary)
            .arg(&tmp_path)
            .arg("stdout")
            .arg("tsv")
            .output();
        let _ = std::fs::remove_file(&tmp_path);

        match output {
            Ok(out) if out.status.success() => {
                let tsv = String::from_utf8_lossy(&out.stdout);
                let (blocks, full_text) = Self::parse_tesseract_tsv(&tsv);
                let result = OcrResult {
                    engine: self.name().to_string(),
                    available: true,
                    status_message: format!("Extracted {} word block(s).", blocks.len()),
                    blocks,
                    full_text,
                    elapsed_ms: start.elapsed().as_millis() as u64,
                };
                store_ocr_cache(cache_key, &result);
                result
            }
            Ok(out) => OcrResult::unavailable(
                self.name(),
                format!(
                    "Tesseract exited with {}: {}",
                    out.status,
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            ),
            Err(e) => OcrResult::unavailable(self.name(), format!("Failed invoking Tesseract: {e}")),
        }
    }
}

fn find_executable_on_path(binary: &str) -> Option<std::path::PathBuf> {
    let trimmed = binary.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = std::path::PathBuf::from(trimmed);
    if direct.components().count() > 1 || direct.is_absolute() {
        return direct.is_file().then_some(direct);
    }
    let path_var = std::env::var_os("PATH")?;
    #[cfg(windows)]
    let exts: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string())
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(trimmed);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            if candidate.extension().is_none() {
                for ext in &exts {
                    let with_ext = dir.join(format!("{trimmed}{ext}"));
                    if with_ext.is_file() {
                        return Some(with_ext);
                    }
                }
            }
        }
    }
    None
}

fn rect_from_poly(poly: &serde_json::Value) -> Option<Rect> {
    let pts = poly.as_array()?;
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for pt in pts {
        let coords = pt.as_array()?;
        if coords.len() < 2 {
            continue;
        }
        let x = coords[0].as_f64()?;
        let y = coords[1].as_f64()?;
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        return None;
    }
    let rx = min_x.round() as i32;
    let ry = min_y.round() as i32;
    let rw = (max_x - min_x).round().max(0.0) as i32;
    let rh = (max_y - min_y).round().max(0.0) as i32;
    Some(Rect {
        x: rx,
        y: ry,
        width: rw,
        height: rh,
    })
}

fn rect_from_xyxy(box_val: &serde_json::Value) -> Option<Rect> {
    let coords = box_val.as_array()?;
    if coords.len() < 4 {
        return None;
    }
    let x1 = coords[0].as_f64()?;
    let y1 = coords[1].as_f64()?;
    let x2 = coords[2].as_f64()?;
    let y2 = coords[3].as_f64()?;
    if !(x1.is_finite() && y1.is_finite() && x2.is_finite() && y2.is_finite()) {
        return None;
    }
    Some(Rect {
        x: x1.round() as i32,
        y: y1.round() as i32,
        width: (x2 - x1).round().max(0.0) as i32,
        height: (y2 - y1).round().max(0.0) as i32,
    })
}

fn push_paddle_line(
    blocks: &mut Vec<OcrTextBlock>,
    lines: &mut Vec<String>,
    text: &str,
    score: f32,
    bbox: Rect,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let line_group = lines.len();
    lines.push(trimmed.to_string());
    blocks.push(OcrTextBlock {
        text: trimmed.to_string(),
        bbox,
        confidence: if score.is_finite() {
            score.clamp(0.0, 1.0)
        } else {
            0.0
        },
        line_group,
        language_hint: None,
    });
}

fn parse_paddle_v2_items(
    items: &[serde_json::Value],
    blocks: &mut Vec<OcrTextBlock>,
    lines: &mut Vec<String>,
) -> bool {
    let mut matched_any = false;
    for item in items {
        let Some(pair) = item.as_array() else {
            continue;
        };
        if pair.len() != 2 {
            continue;
        }
        let Some(bbox) = rect_from_poly(&pair[0]) else {
            continue;
        };
        let Some(text_pair) = pair[1].as_array() else {
            continue;
        };
        let Some(text) = text_pair.first().and_then(|v| v.as_str()) else {
            continue;
        };
        let score = text_pair
            .get(1)
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0) as f32;
        push_paddle_line(blocks, lines, text, score, bbox);
        matched_any = true;
    }
    matched_any
}

/// Real PaddleOCR (`https://github.com/PaddlePaddle/PaddleOCR`) CLI adapter.
///
/// Supports PaddleOCR 3.x CLI (`paddleocr ocr -i <png> --save_path <dir>`) and parses:
/// - 3.x wrapped JSON (`{ "res": { "rec_texts", "rec_scores", "rec_polys" | "rec_boxes" } }`)
/// - 3.x unwrapped JSON (`{ "rec_texts", "rec_scores", "rec_polys" | "rec_boxes" }`)
/// - 2.x legacy list JSON (`[[[[x,y],...], ["text", score]], ...]`)
///
/// Honestly reports `available: false` when `paddleocr` is not installed locally.
pub struct PaddleOcrCliEngine {
    binary: String,
    lang: Option<String>,
    device: Option<String>,
}

impl Default for PaddleOcrCliEngine {
    fn default() -> Self {
        let binary = std::env::var("ALPHA_VISION_PADDLEOCR_BIN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "paddleocr".to_string());
        let lang = std::env::var("ALPHA_VISION_PADDLEOCR_LANG")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let device = std::env::var("ALPHA_VISION_PADDLEOCR_DEVICE")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Self {
            binary,
            lang,
            device,
        }
    }
}

impl PaddleOcrCliEngine {
    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            lang: None,
            device: None,
        }
    }

    pub fn with_options(
        binary: impl Into<String>,
        lang: Option<String>,
        device: Option<String>,
    ) -> Self {
        Self {
            binary: binary.into(),
            lang: lang.filter(|s| !s.trim().is_empty()),
            device: device.filter(|s| !s.trim().is_empty()),
        }
    }

    pub fn resolved_binary(&self) -> Option<std::path::PathBuf> {
        find_executable_on_path(&self.binary)
    }

    pub fn is_installed(&self) -> bool {
        self.resolved_binary().is_some()
    }

    /// Parse PaddleOCR 3.x (wrapped or unwrapped) or 2.x JSON output into `OcrTextBlock`s.
    pub fn parse_paddleocr_json(raw: &str) -> Result<(Vec<OcrTextBlock>, String), String> {
        let trimmed = raw.trim().trim_start_matches('\u{feff}');
        let val: serde_json::Value = serde_json::from_str(trimmed)
            .map_err(|e| format!("Invalid PaddleOCR JSON: {e}"))?;

        let mut blocks = Vec::new();
        let mut lines = Vec::new();

        let obj = if let Some(inner) = val.get("res").and_then(|v| v.as_object()) {
            Some(inner)
        } else {
            val.as_object()
        };

        if let Some(map) = obj {
            let texts = map
                .get("rec_texts")
                .and_then(|v| v.as_array())
                .ok_or_else(|| "PaddleOCR JSON object missing 'rec_texts' array.".to_string())?;
            let scores = map.get("rec_scores").and_then(|v| v.as_array());
            let polys = map.get("rec_polys").and_then(|v| v.as_array());
            let boxes = map.get("rec_boxes").and_then(|v| v.as_array());

            for (idx, text_val) in texts.iter().enumerate() {
                let Some(text) = text_val.as_str() else {
                    continue;
                };
                let score = scores
                    .and_then(|arr| arr.get(idx))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32;
                let bbox = polys
                    .and_then(|arr| arr.get(idx))
                    .and_then(rect_from_poly)
                    .or_else(|| boxes.and_then(|arr| arr.get(idx)).and_then(rect_from_xyxy))
                    .unwrap_or(Rect {
                        x: 0,
                        y: 0,
                        width: 0,
                        height: 0,
                    });
                push_paddle_line(&mut blocks, &mut lines, text, score, bbox);
            }
            return Ok((blocks, lines.join("\n")));
        }

        if let Some(arr) = val.as_array() {
            if arr.is_empty() {
                return Ok((blocks, String::new()));
            }
            if parse_paddle_v2_items(arr, &mut blocks, &mut lines) {
                return Ok((blocks, lines.join("\n")));
            }
            // Handle 2.x multi-page outer array: [ [ [poly, [text, score]], ... ] ]
            let mut matched = false;
            for page in arr {
                if let Some(page_items) = page.as_array() {
                    if parse_paddle_v2_items(page_items, &mut blocks, &mut lines) {
                        matched = true;
                    }
                }
            }
            if matched {
                return Ok((blocks, lines.join("\n")));
            }
            return Err("PaddleOCR JSON array did not match 2.x OCR item schema.".to_string());
        }

        Err("Unsupported PaddleOCR JSON root value.".to_string())
    }
}

impl OcrEngine for PaddleOcrCliEngine {
    fn name(&self) -> &str {
        "paddleocr-cli"
    }

    fn recognize_png(&self, png_bytes: &[u8]) -> OcrResult {
        if png_bytes.is_empty() {
            return OcrResult::unavailable(self.name(), "No frame bytes available for OCR.");
        }
        let Some(bin_path) = self.resolved_binary() else {
            return OcrResult::unavailable(
                self.name(),
                "PaddleOCR binary (`paddleocr`) not found on PATH; install PaddlePaddle/PaddleOCR (`pip install paddlepaddle paddleocr`) or set ALPHA_VISION_PADDLEOCR_BIN.",
            );
        };
        let cache_key = ocr_cache_key(self.name(), png_bytes);
        if let Some(hit) = lookup_ocr_cache(cache_key) {
            return hit;
        }

        let start = Instant::now();
        let tmp_dir = std::env::temp_dir().join(format!(
            "alpha-vision-paddle-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let out_dir = tmp_dir.join("out");
        let img_path = tmp_dir.join("frame.png");
        if let Err(e) = std::fs::create_dir_all(&out_dir) {
            return OcrResult::unavailable(self.name(), format!("Failed creating OCR temp dir: {e}"));
        }
        if let Err(e) = std::fs::write(&img_path, png_bytes) {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return OcrResult::unavailable(self.name(), format!("Failed staging OCR frame: {e}"));
        }

        let mut cmd = std::process::Command::new(bin_path);
        cmd.arg("ocr")
            .arg("-i")
            .arg(&img_path)
            .arg("--save_path")
            .arg(&out_dir)
            .arg("--use_doc_orientation_classify")
            .arg("false")
            .arg("--use_doc_unwarping")
            .arg("false")
            .arg("--use_textline_orientation")
            .arg("false");
        if let Some(ref lang) = self.lang {
            cmd.arg("--lang").arg(lang);
        }
        let effective_device = self.device.as_deref().unwrap_or("cpu");
        cmd.arg("--device").arg(effective_device);
        // PaddlePaddle 3.3.x CPU oneDNN PIR executor throws NotImplementedError on Windows
        // (`ConvertPirAttribute2RuntimeAttribute`). Default `--enable_mkldnn false` on CPU
        // unless the caller opts back in via ALPHA_VISION_PADDLEOCR_ENABLE_MKLDNN=true.
        if effective_device.eq_ignore_ascii_case("cpu") {
            let enable_mkldnn = std::env::var("ALPHA_VISION_PADDLEOCR_ENABLE_MKLDNN")
                .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
                .unwrap_or(false);
            cmd.arg("--enable_mkldnn")
                .arg(if enable_mkldnn { "true" } else { "false" });
        }
        if std::env::var_os("PADDLE_PDX_DISABLE_MODEL_SOURCE_CHECK").is_none() {
            cmd.env("PADDLE_PDX_DISABLE_MODEL_SOURCE_CHECK", "True");
        }
        let output = cmd.output();

        let result = match output {
            Ok(out) if out.status.success() => {
                let json_file = std::fs::read_dir(&out_dir)
                    .ok()
                    .and_then(|rd| {
                        let mut candidates: Vec<std::path::PathBuf> = rd
                            .filter_map(Result::ok)
                            .map(|e| e.path())
                            .filter(|p| {
                                p.is_file()
                                    && p.extension()
                                        .and_then(|ext| ext.to_str())
                                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                            })
                            .collect();
                        candidates.sort_by_key(|p| {
                            let name = p
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            (!name.ends_with("_res.json"), name)
                        });
                        candidates.into_iter().next()
                    });

                let parsed = if let Some(path) = json_file {
                    std::fs::read_to_string(&path)
                        .map_err(|e| format!("Failed reading PaddleOCR JSON output: {e}"))
                        .and_then(|s| Self::parse_paddleocr_json(&s))
                } else {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    Self::parse_paddleocr_json(&stdout).map_err(|e| {
                        format!(
                            "PaddleOCR produced no JSON file in output dir and stdout was not parseable: {e}"
                        )
                    })
                };

                match parsed {
                    Ok((blocks, full_text)) => {
                        let out = OcrResult {
                            engine: self.name().to_string(),
                            available: true,
                            status_message: format!("Extracted {} line block(s).", blocks.len()),
                            blocks,
                            full_text,
                            elapsed_ms: start.elapsed().as_millis() as u64,
                        };
                        store_ocr_cache(cache_key, &out);
                        out
                    }
                    Err(e) => OcrResult::unavailable(self.name(), e),
                }
            }
            Ok(out) => OcrResult::unavailable(
                self.name(),
                format!(
                    "PaddleOCR exited with {}: {}",
                    out.status,
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            ),
            Err(e) => OcrResult::unavailable(self.name(), format!("Failed invoking PaddleOCR: {e}")),
        };

        let _ = std::fs::remove_dir_all(&tmp_dir);
        result
    }
}

/// Auto-selecting OCR engine that prefers PaddleOCR (`paddleocr`) when installed,
/// falls back to Tesseract (`tesseract`), and honors `ALPHA_VISION_OCR_ENGINE`.
pub struct AutoOcrEngine {
    paddle: Box<dyn OcrEngine>,
    tesseract: Box<dyn OcrEngine>,
    mode: String,
}

impl Default for AutoOcrEngine {
    fn default() -> Self {
        let mode = std::env::var("ALPHA_VISION_OCR_ENGINE")
            .ok()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "auto".to_string());
        Self {
            paddle: Box::new(PaddleOcrCliEngine::default()),
            tesseract: Box::new(TesseractCliOcrEngine::default()),
            mode,
        }
    }
}

impl AutoOcrEngine {
    pub fn with_engines(
        paddle: Box<dyn OcrEngine>,
        tesseract: Box<dyn OcrEngine>,
        mode: impl Into<String>,
    ) -> Self {
        Self {
            paddle,
            tesseract,
            mode: mode.into().trim().to_ascii_lowercase(),
        }
    }
}

impl OcrEngine for AutoOcrEngine {
    fn name(&self) -> &str {
        match self.mode.as_str() {
            "paddleocr" | "paddle" => "paddleocr-cli",
            "tesseract" => "tesseract-cli",
            _ => "auto-ocr",
        }
    }

    fn recognize_png(&self, png_bytes: &[u8]) -> OcrResult {
        match self.mode.as_str() {
            "paddleocr" | "paddle" => self.paddle.recognize_png(png_bytes),
            "tesseract" => self.tesseract.recognize_png(png_bytes),
            _ => {
                let p_res = self.paddle.recognize_png(png_bytes);
                if p_res.available {
                    return p_res;
                }
                let t_res = self.tesseract.recognize_png(png_bytes);
                if t_res.available {
                    return t_res;
                }
                OcrResult::unavailable(
                    self.name(),
                    format!(
                        "No local OCR engine available. PaddleOCR: {} | Tesseract: {}",
                        p_res.status_message, t_res.status_message
                    ),
                )
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessibilityNode {
    pub id: String,
    pub name: String,
    pub control_type: String,
    pub value: Option<String>,
    pub states: Vec<String>,
    pub bbox: Rect,
    pub is_enabled: bool,
    pub is_focused: bool,
    pub supports_click: bool,
    pub supports_text: bool,
    #[serde(default)]
    pub children: Vec<AccessibilityNode>,
}

impl AccessibilityNode {
    pub fn count_nodes(&self) -> usize {
        1 + self.children.iter().map(Self::count_nodes).sum::<usize>()
    }

    pub fn flatten(&self, out: &mut Vec<AccessibilityNode>) {
        let mut shallow = self.clone();
        shallow.children = Vec::new();
        out.push(shallow);
        for c in &self.children {
            c.flatten(out);
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccessibilitySnapshot {
    pub engine: String,
    pub available: bool,
    pub status_message: String,
    pub window_title: Option<String>,
    pub root: Option<AccessibilityNode>,
    pub flat_count: usize,
    pub elapsed_ms: u64,
}

impl AccessibilitySnapshot {
    pub fn unavailable(engine: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            engine: engine.into(),
            available: false,
            status_message: reason.into(),
            window_title: None,
            root: None,
            flat_count: 0,
            elapsed_ms: 0,
        }
    }
}

pub trait AccessibilityInspector: Send + Sync {
    fn name(&self) -> &str;
    fn inspect_window(&self, window: Option<&WindowInfo>) -> AccessibilitySnapshot;
}

/// Safe (`#![forbid(unsafe_code)]`) platform accessibility inspector.
/// - On Windows: executes a bounded read-only UI Automation (`System.Windows.Automation`) probe
///   via PowerShell without raw unsafe COM calls.
/// - On Linux/macOS: honestly reports adapter unavailability until AT-SPI / AX is wired.
pub struct PlatformAccessibilityInspector;

impl AccessibilityInspector for PlatformAccessibilityInspector {
    fn name(&self) -> &str {
        #[cfg(target_os = "windows")]
        {
            "windows-uia-powershell"
        }
        #[cfg(target_os = "macos")]
        {
            "macos-ax-unimplemented"
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            "linux-atspi-unimplemented"
        }
    }

    fn inspect_window(&self, window: Option<&WindowInfo>) -> AccessibilitySnapshot {
        #[cfg(target_os = "windows")]
        {
            let start = Instant::now();
            let target_pid = window.map(|w| w.pid).unwrap_or(0);
            let script = format!(
                r#"Add-Type -AssemblyName UIAutomationClient;
$root = if ({target_pid} -gt 0) {{
  $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty, {target_pid});
  [System.Windows.Automation.AutomationElement]::RootElement.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
}} else {{
  [System.Windows.Automation.AutomationElement]::FocusedElement
}};
if ($null -eq $root) {{ '{{}}' ; exit 0 }}
function Safe-Int([double]$v, [bool]$nonNeg) {{
  if ([double]::IsNaN($v) -or [double]::IsInfinity($v)) {{ return 0 }}
  if ($nonNeg -and $v -lt 0) {{ return 0 }}
  return [int][Math]::Round($v)
}}
function Dump-Node($el, $depth, [ref]$budget) {{
  if ($null -eq $el -or $depth -gt 3 -or $budget.Value -le 0) {{ return $null }}
  $budget.Value--
  $r = $el.Current.BoundingRectangle
  $children = @()
  if ($depth -lt 3 -and $budget.Value -gt 0) {{
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $c = $walker.GetFirstChild($el)
    while ($null -ne $c -and $budget.Value -gt 0) {{
      $cn = Dump-Node $c ($depth + 1) $budget
      if ($null -ne $cn) {{ $children += $cn }}
      $c = $walker.GetNextSibling($c)
    }}
  }}
  [PSCustomObject]@{{
    id = [string]$el.Current.AutomationId
    name = [string]$el.Current.Name
    control_type = [string]$el.Current.ControlType.ProgrammaticName
    value = $null
    states = @()
    bbox = [PSCustomObject]@{{ x = Safe-Int $r.X $false; y = Safe-Int $r.Y $false; width = Safe-Int $r.Width $true; height = Safe-Int $r.Height $true }}
    is_enabled = [bool]$el.Current.IsEnabled
    is_focused = [bool]$el.Current.HasKeyboardFocus
    supports_click = [bool]($el.Current.ControlType.ProgrammaticName -match 'Button|MenuItem|TabItem|Hyperlink')
    supports_text = [bool]($el.Current.ControlType.ProgrammaticName -match 'Edit|Document')
    children = $children
  }}
}}
$b = [ref]60
$tree = Dump-Node $root 0 $b
$tree | ConvertTo-Json -Depth 6 -Compress"#
            );
            let out = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .output();
            match out {
                Ok(res) if res.status.success() => {
                    let stdout = String::from_utf8_lossy(&res.stdout).trim().to_string();
                    if stdout.is_empty() || stdout == "{}" {
                        return AccessibilitySnapshot::unavailable(
                            self.name(),
                            "Target window exposed no UI Automation root element.",
                        );
                    }
                    match serde_json::from_str::<AccessibilityNode>(&stdout) {
                        Ok(root) => {
                            let flat_count = root.count_nodes();
                            AccessibilitySnapshot {
                                engine: self.name().to_string(),
                                available: true,
                                status_message: format!("Inspected {flat_count} UI Automation node(s)."),
                                window_title: window.map(|w| w.title.clone()),
                                root: Some(root),
                                flat_count,
                                elapsed_ms: start.elapsed().as_millis() as u64,
                            }
                        }
                        Err(e) => AccessibilitySnapshot::unavailable(
                            self.name(),
                            format!("Failed parsing UI Automation JSON: {e}"),
                        ),
                    }
                }
                Ok(res) => AccessibilitySnapshot::unavailable(
                    self.name(),
                    format!(
                        "PowerShell UIA probe failed: {}",
                        String::from_utf8_lossy(&res.stderr).trim()
                    ),
                ),
                Err(e) => AccessibilitySnapshot::unavailable(
                    self.name(),
                    format!("Could not invoke PowerShell UIA probe: {e}"),
                ),
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = window;
            AccessibilitySnapshot::unavailable(
                self.name(),
                "OS accessibility tree inspection is implemented for Windows UI Automation; Linux AT-SPI / macOS AX adapters are not active in this build.",
            )
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiElementKind {
    Button,
    TextInput,
    Menu,
    Dialog,
    ErrorDialog,
    Tab,
    List,
    Table,
    Toolbar,
    Browser,
    Terminal,
    IdePanel,
    Text,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetectedUiElement {
    pub id: String,
    pub kind: UiElementKind,
    pub label: String,
    pub source: String,
    pub bbox: Rect,
    pub confidence: f32,
    pub interactable: bool,
    pub value: Option<String>,
}

pub struct UiUnderstandingEngine;

impl UiUnderstandingEngine {
    /// Derive grounded UI elements from real accessibility nodes (preferred) and OCR blocks (fallback).
    pub fn analyze(
        window: Option<&WindowInfo>,
        a11y: &AccessibilitySnapshot,
        ocr: &OcrResult,
    ) -> Vec<DetectedUiElement> {
        let mut elements = Vec::new();
        let mut seen_labels = std::collections::HashSet::new();

        if let Some(w) = window {
            let lower = w.title.to_ascii_lowercase();
            let win_kind = if lower.contains("error") || lower.contains("exception") || lower.contains("crash") {
                UiElementKind::ErrorDialog
            } else if lower.contains("visual studio code") || lower.contains("vscode") {
                UiElementKind::IdePanel
            } else if lower.contains("powershell") || lower.contains("terminal") || lower.contains("bash") || lower.contains("cmd.exe") {
                UiElementKind::Terminal
            } else if lower.contains("chrome") || lower.contains("chromium") || lower.contains("edge") || lower.contains("firefox") {
                UiElementKind::Browser
            } else if lower.contains("dialog") || lower.contains("confirm") {
                UiElementKind::Dialog
            } else {
                UiElementKind::Unknown
            };
            if win_kind != UiElementKind::Unknown {
                elements.push(DetectedUiElement {
                    id: format!("win-{}", w.id),
                    kind: win_kind,
                    label: w.title.clone(),
                    source: "window_meta".to_string(),
                    bbox: w.rect,
                    confidence: 0.9,
                    interactable: true,
                    value: None,
                });
            }
        }

        if let Some(root) = &a11y.root {
            let mut flat = Vec::new();
            root.flatten(&mut flat);
            for (i, node) in flat.into_iter().enumerate() {
                if node.name.trim().is_empty() && node.value.is_none() {
                    continue;
                }
                let kind = classify_control_type(&node.control_type, &node.name);
                let label = if node.name.trim().is_empty() {
                    node.value.clone().unwrap_or_default()
                } else {
                    node.name.clone()
                };
                seen_labels.insert(label.to_ascii_lowercase());
                elements.push(DetectedUiElement {
                    id: if node.id.is_empty() {
                        format!("a11y-{i}")
                    } else {
                        node.id
                    },
                    kind,
                    label,
                    source: "accessibility".to_string(),
                    bbox: node.bbox,
                    confidence: 0.98,
                    interactable: node.is_enabled && (node.supports_click || node.supports_text),
                    value: node.value,
                });
            }
        }

        // Supplement with OCR text blocks grouped by line when accessibility is sparse or unavailable.
        let mut by_line: std::collections::BTreeMap<usize, Vec<&OcrTextBlock>> =
            std::collections::BTreeMap::new();
        for b in &ocr.blocks {
            by_line.entry(b.line_group).or_default().push(b);
        }
        for (line_idx, group) in by_line {
            let text = group
                .iter()
                .map(|b| b.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            if text.trim().is_empty() || seen_labels.contains(&text.to_ascii_lowercase()) {
                continue;
            }
            let min_x = group.iter().map(|b| b.bbox.x).min().unwrap_or(0);
            let min_y = group.iter().map(|b| b.bbox.y).min().unwrap_or(0);
            let max_x = group
                .iter()
                .map(|b| b.bbox.x.saturating_add(b.bbox.width))
                .max()
                .unwrap_or(min_x);
            let max_y = group
                .iter()
                .map(|b| b.bbox.y.saturating_add(b.bbox.height))
                .max()
                .unwrap_or(min_y);
            let avg_conf =
                group.iter().map(|b| b.confidence).sum::<f32>() / (group.len().max(1) as f32);
            let lower = text.to_ascii_lowercase();
            let kind = if lower.contains("error") || lower.contains("failed") || lower.contains("exception") {
                UiElementKind::ErrorDialog
            } else if matches!(lower.as_str(), "ok" | "cancel" | "save" | "apply" | "submit" | "close" | "allow" | "deny") {
                UiElementKind::Button
            } else {
                UiElementKind::Text
            };
            elements.push(DetectedUiElement {
                id: format!("ocr-line-{line_idx}"),
                kind,
                label: text,
                source: "ocr".to_string(),
                bbox: Rect {
                    x: min_x,
                    y: min_y,
                    width: (max_x - min_x).max(1),
                    height: (max_y - min_y).max(1),
                },
                confidence: avg_conf,
                interactable: kind == UiElementKind::Button,
                value: None,
            });
        }

        elements
    }
}

fn classify_control_type(ct: &str, name: &str) -> UiElementKind {
    let l = ct.to_ascii_lowercase();
    let nl = name.to_ascii_lowercase();
    if l.contains("button") {
        UiElementKind::Button
    } else if l.contains("edit") || l.contains("document") || l.contains("textbox") {
        UiElementKind::TextInput
    } else if l.contains("menu") {
        UiElementKind::Menu
    } else if l.contains("tab") {
        UiElementKind::Tab
    } else if l.contains("list") {
        UiElementKind::List
    } else if l.contains("table") || l.contains("datagrid") {
        UiElementKind::Table
    } else if l.contains("toolbar") {
        UiElementKind::Toolbar
    } else if l.contains("window") || l.contains("dialog") {
        if nl.contains("error") || nl.contains("warning") || nl.contains("exception") {
            UiElementKind::ErrorDialog
        } else {
            UiElementKind::Dialog
        }
    } else {
        UiElementKind::Text
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FrameHistoryEntry {
    pub frame_id: u64,
    pub timestamp_ms: u64,
    pub width: u32,
    pub height: u32,
    pub mime_type: String,
    pub byte_len: usize,
    pub active_window_title: Option<String>,
    pub scale_factor: f64,
}

#[derive(Default)]
pub struct FrameHistoryRing {
    entries: VecDeque<FrameHistoryEntry>,
    cap: usize,
}

impl FrameHistoryRing {
    pub fn new(cap: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            cap: cap.max(4),
        }
    }

    pub fn push(&mut self, entry: FrameHistoryEntry) {
        if self.entries.len() >= self.cap {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn list(&self) -> Vec<FrameHistoryEntry> {
        self.entries.iter().rev().cloned().collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesktopObservation {
    pub frame_id: Option<u64>,
    pub timestamp_ms: u64,
    pub window: Option<WindowInfo>,
    pub monitors: Vec<MonitorInfo>,
    pub scale_factor: f64,
    pub ocr: OcrResult,
    pub accessibility: AccessibilitySnapshot,
    pub ui_elements: Vec<DetectedUiElement>,
    pub summary: String,
}
