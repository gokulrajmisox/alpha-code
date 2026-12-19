use crate::capture::now_ms;
use crate::platform::{MonitorInfo, Rect, WindowInfo};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::Instant;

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
                OcrResult {
                    engine: self.name().to_string(),
                    available: true,
                    status_message: format!("Extracted {} word block(s).", blocks.len()),
                    blocks,
                    full_text,
                    elapsed_ms: start.elapsed().as_millis() as u64,
                }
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
