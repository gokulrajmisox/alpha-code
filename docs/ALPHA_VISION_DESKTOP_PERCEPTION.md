# ALPHA VISION Desktop Perception

Perception fuses four real Windows sources into one unified grounding schema (`UnifiedObservation` / `UnifiedElement`):

1. **Multi-monitor & active-window capture** (`TempMainCaptureGuard` + `capture_gated_impl` in `vision_bridge.rs` backed by Win32 GDI/DWM).
2. **Windows UI Automation** (`PlatformAccessibilityInspector` via bounded read-only `System.Windows.Automation` PowerShell probe — zero raw unsafe COM in the desktop crate).
3. **Local OCR** (`AutoOcrEngine` supporting local PaddleOCR venv at `D:\alpha-tools\paddleocr-venv\` and Tesseract CLI fallback; honestly reports `available: false` if neither is runnable).
4. **Window Awareness** (`list_windows_impl` — foreground flag, HWND, PID, title, bounds).

## Unified Element Schema

```json
{
  "element_id": "el-...",
  "type": "button",
  "name": "Save",
  "text": "Save",
  "bounds": { "x": 100, "y": 200, "width": 80, "height": 32 },
  "confidence": 0.95,
  "source": "uia",
  "enabled": true,
  "visible": true
}
```

- Prefers `uia` over `ocr` over `vision`.
- Duplicate unchanged frames are skipped before calling `qwen3-vl:2b`.
- Zero fabricated coordinates or synthetic elements.
