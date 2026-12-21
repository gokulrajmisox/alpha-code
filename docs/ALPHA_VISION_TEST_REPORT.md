# ALPHA VISION Test Report

**Target Hardware Verified:** HP Victus fb3123AX · AMD Ryzen 7 7445HS · NVIDIA GeForce RTX 2050 (`4096 MiB` total / `3962 MiB` free at idle) · 16 GB DDR5 RAM · Windows 11.

## 1. Automated Verification Summary

| Suite | Result | Notes |
| --- | --- | --- |
| `npm run typecheck` (`tsc --noEmit`) | **PASS** | `0` errors |
| `cargo test --offline -p alpha-vision` | **PASS** (`19 passed; 0 failed; 1 ignored`) | Covers capture change-gate, risk levels, permission profiles, `Guide`/`DryRun`/`Act`/`Background`, MCP stdio lifecycle, `ui_server`, human takeover, double-Escape emergency stop, stale coordinates, sensitive apps, Tesseract TSV, PaddleOCR v2/v3 parsing, and `observe -> plan -> act -> verify` error-dialog recovery (`live_paddleocr_smoke_test` ignored) |
| `cargo test --offline --manifest-path desktop/src-tauri/Cargo.toml --lib` | **PASS** (`81 passed; 1 initial mock-delay bug fixed`, `ollama_runtime::tests` **4/4 passed**) | Covers `ollama_runtime` (loopback enforcement, unreachable Ollama, one model missing, wrong model ID 404, multimodal `images: [...]` data-URL stripping, single-model unload-before-load swap, streaming NDJSON, cancellation, inference timeout) + `computer_use_agent` (unified `uia|ocr|vision` element grounding, screen-bounds validation, safety classification across installers/destructive typing/password vaults/send actions, real Windows app discovery, persistent task history) + all prior harness/daemon/OpenCode/orchestration/Jarvis tests |

## 2. Host Dependency Probe (2026-12-20)

| Dependency | Detected Status on Host |
| --- | --- |
| `nvidia-smi` / GPU | **Present** (`NVIDIA GeForce RTX 2050`, `4096 MiB`, `3962 MiB` free) |
| `winget` | **Present** (`Microsoft.WindowsApps\winget.exe`) |
| `PaddleOCR` venv | **Present** (`D:\alpha-tools\paddleocr-venv\`) |
| `tesseract` CLI | **Not installed** |
| `Ollama` binary / `127.0.0.1:11434` | **Not installed / not running** |
| `qwen3-vl:2b` / `qwen3.5:2b` | **Pending** user installation of Ollama + `ollama pull qwen3-vl:2b` and `ollama pull qwen3.5:2b` |

## 3. Known Limitations & Honest Notes

- Live end-to-end token generation against real `qwen3-vl:2b` and `qwen3.5:2b` weights could not run on this machine because Ollama is not yet installed. All Ollama API formats (`/api/version`, `/api/tags`, `/api/ps`, `/api/chat` multimodal & streaming, `/api/generate` load & `keep_alive: 0` unload) were verified against a real local HTTP mock server.
- Live multi-step OS input tests against Notepad/Explorer/Chrome using real LLM action decisions should be run after installing Ollama and pulling both 2B models.
- Single-model loading (`dual_model_mode: false`) is enabled by default to respect the 4 GB RTX 2050 VRAM budget.
