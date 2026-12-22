//! Unified local-first voice engine for ALPHA CODE & ALPHA VISION.
//!
//! - Native `cpal` microphone capture (explicit user action only, bounded 60 s
//!   PCM16 buffer ~1.92 MB, zero retention by default).
//! - Voice Activity Detection (RMS energy + speech-frame debounce to ignore
//!   brief keyboard clicks + configurable silence hang time).
//! - STT adapters: local `whisper-cli` / `whisper` binary (temp WAV deleted
//!   immediately), local/configured OpenAI-compatible HTTP endpoint (strictly
//!   refused for non-loopback hosts in `local_only` mode or wake-word mode),
//!   and honest unavailability errors when binaries/models are not installed.
//! - Interruptible TTS: local `piper` binary when installed, or native Windows
//!   SAPI (`System.Speech.Synthesis.SpeechSynthesizer`, zero VRAM, zero setup)
//!   with immediate `Child::kill()` interruption and bounded queue (`MAX=8`).
//!
//! `#![forbid(unsafe_code)]` preserved throughout.

use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use crate::logger::{log_event, redact_secrets};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
pub const MAX_RECORDING_SECS: usize = 60;
pub const MAX_PCM_SAMPLES: usize = TARGET_SAMPLE_RATE as usize * MAX_RECORDING_SECS;
pub const MAX_TTS_QUEUE: usize = 8;
pub const PRE_ROLL_SAMPLES: usize = (TARGET_SAMPLE_RATE as usize * 250) / 1000;
pub const SILENCE_TAIL_SAMPLES: usize = (TARGET_SAMPLE_RATE as usize * 350) / 1000;
pub const MIN_PARTIAL_SAMPLES: usize = (TARGET_SAMPLE_RATE as usize * 400) / 1000;
pub const MIN_FINAL_SAMPLES: usize = TARGET_SAMPLE_RATE as usize;
pub const MIN_SPEECH_RMS: f32 = 0.012;
pub const PARTIAL_INTERVAL_MS: u64 = 400;
pub const SILENCE_HANG_MS: u32 = 500;
pub const MAX_UTTERANCE_SAMPLES: usize = TARGET_SAMPLE_RATE as usize * 15;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct VoiceSettings {
    pub enabled: bool,
    pub microphone_name: Option<String>,
    pub input_language: String, // "auto" | "en" | "en-IN" | "ta" | "hi"
    pub output_language: String,
    pub stt_engine: String, // "local_whisper" | "local_http" | "web_speech"
    pub whisper_model: String, // "tiny" | "base" | "small" | "medium"
    pub stt_endpoint: String,
    pub tts_engine: String, // "windows_sapi" | "local_piper" | "web_speech"
    pub tts_voice: Option<String>,
    pub speech_rate: f32, // 0.5..2.0
    pub volume: f32,      // 0.0..1.0
    pub ptt_shortcut: String,
    pub hands_free_enabled: bool,
    pub wake_word_enabled: bool,
    pub wake_phrase: String,
    pub vad_sensitivity: f32, // 0.05..0.95 (higher = more sensitive)
    pub auto_submit: bool,
    pub privacy_mode: String, // "local_only" | "allow_cloud"
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            microphone_name: None,
            input_language: "auto".to_string(),
            output_language: "en-US".to_string(),
            stt_engine: "local_whisper".to_string(),
            whisper_model: "base".to_string(),
            stt_endpoint: "http://127.0.0.1:8080/v1/audio/transcriptions".to_string(),
            tts_engine: if cfg!(target_os = "windows") {
                "windows_sapi".to_string()
            } else {
                "local_piper".to_string()
            },
            tts_voice: None,
            speech_rate: 1.0,
            volume: 0.9,
            ptt_shortcut: "Ctrl+Alt+Space".to_string(),
            hands_free_enabled: false,
            wake_word_enabled: false,
            wake_phrase: "Hey Alpha".to_string(),
            vad_sensitivity: 0.5,
            auto_submit: false,
            privacy_mode: "local_only".to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceDeviceInfo {
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceTtsVoice {
    pub name: String,
    pub language: String,
    pub engine: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceStatus {
    pub enabled: bool,
    pub state: String, // "idle" | "recording" | "processing" | "speaking" | "error"
    pub recording: bool,
    pub speaking: bool,
    pub hands_free_active: bool,
    pub wake_word_active: bool,
    pub cloud_stt_active: bool,
    pub local_whisper_available: bool,
    pub local_piper_available: bool,
    pub windows_sapi_available: bool,
    pub native_mic_available: bool,
    pub last_transcript: Option<String>,
    pub last_spoken: Option<String>,
    pub last_error: Option<String>,
    pub settings: VoiceSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceStopResult {
    pub duration_ms: u64,
    pub sample_count: usize,
    pub transcript: Option<String>,
    pub engine_used: String,
    pub used_cloud: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceCaptionEvent {
    pub speaker: String,
    pub text: String,
    pub is_final: bool,
    pub timestamp_ms: u64,
}

pub fn emit_caption(app: &AppHandle, speaker: &str, text: &str, is_final: bool) {
    let clean = redact_secrets(text).trim().to_string();
    if clean.is_empty() {
        return;
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let _ = app.emit(
        "voice://caption",
        VoiceCaptionEvent {
            speaker: speaker.to_string(),
            text: clean.chars().take(280).collect(),
            is_final,
            timestamp_ms: ts,
        },
    );
}

/// Simple RMS Voice Activity Detector with click-rejection debounce and silence hang.
#[derive(Clone, Debug)]
pub struct VadDetector {
    threshold: f32,
    min_speech_frames: usize,
    silence_frames_needed: usize,
    consecutive_speech: usize,
    consecutive_silence: usize,
    pub speech_started: bool,
}

impl VadDetector {
    pub fn new(sensitivity: f32, frame_ms: u32, silence_hang_ms: u32) -> Self {
        let clamped = sensitivity.clamp(0.05, 0.95);
        // Higher sensitivity => lower RMS threshold (0.008 at 0.95, ~0.075 at 0.05).
        let threshold = 0.08 - (clamped * 0.072);
        let silence_frames_needed = (silence_hang_ms / frame_ms.max(10)).max(2) as usize;
        Self {
            threshold,
            min_speech_frames: 3, // reject single brief keyboard click spikes
            silence_frames_needed,
            consecutive_speech: 0,
            consecutive_silence: 0,
            speech_started: false,
        }
    }

    pub fn rms_pcm16(samples: &[i16]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f64 = samples
            .iter()
            .map(|&s| {
                let n = (s as f64) / (i16::MAX as f64);
                n * n
            })
            .sum();
        (sum_sq / (samples.len() as f64)).sqrt() as f32
    }

    /// Feed a frame of PCM16 samples; returns `(level_0_to_1, utterance_ended)`.
    pub fn push_frame(&mut self, samples: &[i16]) -> (f32, bool) {
        let rms = Self::rms_pcm16(samples);
        let level = (rms * 6.0).clamp(0.0, 1.0);
        if rms >= self.threshold {
            self.consecutive_speech += 1;
            self.consecutive_silence = 0;
            if self.consecutive_speech >= self.min_speech_frames {
                self.speech_started = true;
            }
            (level, false)
        } else {
            self.consecutive_speech = 0;
            if self.speech_started {
                self.consecutive_silence += 1;
                if self.consecutive_silence >= self.silence_frames_needed {
                    self.speech_started = false;
                    self.consecutive_silence = 0;
                    return (level, true);
                }
            }
            (level, false)
        }
    }
}

pub fn resample_to_mono_16k(
    interleaved_f32: &[f32],
    channels: usize,
    source_rate: u32,
) -> Vec<i16> {
    let ch = channels.max(1);
    let frames = interleaved_f32.len() / ch;
    if frames == 0 || source_rate == 0 {
        return Vec::new();
    }
    let mut mono_src = Vec::with_capacity(frames);
    let inv_ch = 1.0f32 / (ch as f32);
    for f in 0..frames {
        let base = f * ch;
        let mut sum = 0.0f32;
        for c in 0..ch {
            let s = interleaved_f32[base + c];
            if s.is_finite() {
                sum += s;
            }
        }
        mono_src.push((sum * inv_ch).clamp(-1.0, 1.0));
    }

    if source_rate == TARGET_SAMPLE_RATE {
        return mono_src
            .into_iter()
            .map(|s| (s.clamp(-1.0, 1.0) * 32767.0).round() as i16)
            .collect();
    }

    let ratio = (source_rate as f64) / (TARGET_SAMPLE_RATE as f64);
    let out_len = ((frames as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);

    if ratio > 1.0 {
        for i in 0..out_len {
            let start_f = (i as f64) * ratio;
            let end_f = ((i + 1) as f64) * ratio;
            let start_idx = (start_f.floor() as usize).min(frames - 1);
            let end_idx = (end_f.ceil() as usize).min(frames).max(start_idx + 1);
            let mut acc = 0.0f64;
            let mut weight_sum = 0.0f64;
            for idx in start_idx..end_idx {
                let left = (idx as f64).max(start_f);
                let right = ((idx + 1) as f64).min(end_f);
                let w = (right - left).max(0.0);
                if w > 0.0 {
                    acc += (mono_src[idx] as f64) * w;
                    weight_sum += w;
                }
            }
            let sample = if weight_sum > 0.0 {
                (acc / weight_sum) as f32
            } else {
                mono_src[start_idx]
            };
            out.push((sample.clamp(-1.0, 1.0) * 32767.0).round() as i16);
        }
    } else {
        for i in 0..out_len {
            let src_pos = (i as f64) * ratio;
            let idx0 = (src_pos.floor() as usize).min(frames - 1);
            let idx1 = (idx0 + 1).min(frames - 1);
            let frac = (src_pos - (idx0 as f64)) as f32;
            let sample = mono_src[idx0] * (1.0 - frac) + mono_src[idx1] * frac;
            out.push((sample.clamp(-1.0, 1.0) * 32767.0).round() as i16);
        }
    }
    out
}

/// Encode mono PCM16 samples as a standard RIFF WAVE byte vector.
pub fn encode_pcm16_wav(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_len).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    buf.extend_from_slice(&1u16.to_le_bytes()); // Mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // Byte rate
    buf.extend_from_slice(&2u16.to_le_bytes()); // Block align
    buf.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    buf
}

pub fn is_loopback_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
        || lower.starts_with("https://127.0.0.1")
        || lower.starts_with("https://localhost")
}

pub fn voice_settings_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("desktop-voice.json")
}

pub fn load_voice_settings(alpha_home: &Path) -> VoiceSettings {
    let Ok(raw) = fs::read_to_string(voice_settings_path(alpha_home)) else {
        return VoiceSettings::default();
    };
    serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_default()
}

pub fn save_voice_settings(alpha_home: &Path, settings: &VoiceSettings) -> Result<VoiceSettings, String> {
    let mut clean = settings.clone();
    clean.speech_rate = clean.speech_rate.clamp(0.5, 2.0);
    clean.volume = clean.volume.clamp(0.0, 1.0);
    clean.vad_sensitivity = clean.vad_sensitivity.clamp(0.05, 0.95);
    if clean.wake_phrase.trim().is_empty() {
        clean.wake_phrase = "Hey Alpha".to_string();
    }
    write_json_atomic(&voice_settings_path(alpha_home), &clean)?;
    Ok(clean)
}

fn find_binary_on_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn find_whisper_binary() -> Option<PathBuf> {
    find_binary_on_path(&["whisper-cli.exe", "whisper-cli", "whisper.exe", "whisper"])
}

pub fn find_whisper_server_binary() -> Option<PathBuf> {
    find_binary_on_path(&["whisper-server.exe", "whisper-server"])
}

pub fn find_piper_binary() -> Option<PathBuf> {
    find_binary_on_path(&["piper.exe", "piper"])
}

pub fn find_whisper_model(alpha_home: &Path, model_size: &str) -> Option<PathBuf> {
    let name = format!("ggml-{}.bin", model_size.trim().to_ascii_lowercase());
    let candidate = alpha_home.join("models").join("whisper").join(name);
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

pub fn resolve_best_whisper_model(alpha_home: &Path, configured: &str) -> Option<PathBuf> {
    let pref = configured.trim().to_ascii_lowercase();
    let order: Vec<&str> = match pref.as_str() {
        "medium" => vec!["medium", "small", "base", "tiny"],
        "small" => vec!["small", "base", "tiny"],
        "base" => vec!["small", "base", "tiny"],
        "tiny" => vec!["small", "base", "tiny"],
        "" => vec!["small", "base", "tiny"],
        _ => vec![pref.as_str(), "small", "base", "tiny"],
    };
    for size in order {
        if let Some(p) = find_whisper_model(alpha_home, size) {
            return Some(p);
        }
    }
    None
}

pub fn sanitize_whisper_transcript(raw: &str) -> Option<String> {
    let cleaned = raw
        .replace("[BLANK_AUDIO]", "")
        .replace("(BLANK_AUDIO)", "")
        .replace("[Silence]", "")
        .replace("(silence)", "")
        .replace("[Music]", "")
        .replace("(music)", "")
        .replace("[Applause]", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = cleaned.trim();
    if trimmed.is_empty()
        || trimmed.chars().all(|c| c.is_ascii_punctuation() || c.is_whitespace())
    {
        None
    } else {
        Some(trimmed.to_string())
    }
}

struct SttJob {
    samples: Vec<i16>,
    is_final: bool,
    enqueued_at: Instant,
}

struct LatestSttSlot {
    state: Mutex<(Option<SttJob>, bool)>,
    cv: Condvar,
}

impl LatestSttSlot {
    fn new() -> Self {
        Self {
            state: Mutex::new((None, false)),
            cv: Condvar::new(),
        }
    }

    fn push(&self, job: SttJob) {
        if let Ok(mut g) = self.state.lock() {
            if let Some(ref existing) = g.0 {
                if existing.is_final && !job.is_final {
                    return;
                }
            }
            g.0 = Some(job);
            self.cv.notify_one();
        }
    }

    fn take_blocking(&self, timeout: Duration) -> Option<SttJob> {
        let Ok(mut g) = self.state.lock() else {
            return None;
        };
        if g.0.is_none() && !g.1 {
            let Ok((guard, _)) = self.cv.wait_timeout(g, timeout) else {
                return None;
            };
            g = guard;
        }
        g.0.take()
    }

    fn close(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.1 = true;
            g.0 = None;
            self.cv.notify_all();
        }
    }
}

struct WarmWhisperServer {
    child: Child,
    endpoint: String,
    model_name: String,
}

impl WarmWhisperServer {
    fn start(model: &Path, settings: &VoiceSettings) -> Result<Self, String> {
        let Some(bin) = find_whisper_server_binary() else {
            return Err("whisper-server binary not found on PATH".to_string());
        };
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Failed to bind local whisper-server port: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("Failed to read local whisper-server port: {e}"))?
            .port();
        drop(listener);

        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(4)
            .to_string();
        let mut cmd = Command::new(bin);
        cmd.args([
            "-m",
            &model.display().to_string(),
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "-t",
            &threads,
            "--no-timestamps",
        ]);
        if settings.input_language != "auto" {
            let lang = settings.input_language.split('-').next().unwrap_or("en");
            cmd.args(["-l", lang]);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to start whisper-server: {e}"))?;
        let endpoint = format!("http://127.0.0.1:{port}/inference");
        let model_name = model
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("ggml-model.bin")
            .to_string();
        log_event(
            "INFO",
            &format!("Warm whisper-server started on 127.0.0.1:{port} with model={model_name}"),
        );
        Ok(Self {
            child,
            endpoint,
            model_name,
        })
    }
}

impl Drop for WarmWhisperServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn list_input_devices() -> Vec<VoiceDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host.default_input_device().and_then(|d| d.name().ok());
    let mut devices = Vec::new();
    if let Ok(iter) = host.input_devices() {
        for dev in iter {
            if let Ok(name) = dev.name() {
                let is_default = default_name.as_deref() == Some(name.as_str());
                devices.push(VoiceDeviceInfo { name, is_default });
            }
        }
    }
    devices
}

pub fn list_installed_tts_voices() -> Vec<VoiceTtsVoice> {
    let mut voices = Vec::new();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let out = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-Type -AssemblyName System.Speech; (New-Object System.Speech.Synthesis.SpeechSynthesizer).GetInstalledVoices() | ForEach-Object { $_.VoiceInfo.Name + '|' + $_.VoiceInfo.Culture.Name }",
            ])
            .creation_flags(0x0800_0000)
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                let text = String::from_utf8_lossy(&o.stdout);
                for line in text.lines() {
                    let parts: Vec<&str> = line.trim().split('|').collect();
                    if parts.len() == 2 && !parts[0].is_empty() {
                        voices.push(VoiceTtsVoice {
                            name: parts[0].to_string(),
                            language: parts[1].to_string(),
                            engine: "windows_sapi".to_string(),
                        });
                    }
                }
            }
        }
    }
    if find_piper_binary().is_some() {
        voices.push(VoiceTtsVoice {
            name: "Piper CLI (configured model)".to_string(),
            language: "auto".to_string(),
            engine: "local_piper".to_string(),
        });
    }
    voices
}

fn escape_ps_single(s: &str) -> String {
    s.replace('\'', "''")
}

/// Active `cpal` recording session; dropping automatically stops & releases the mic stream.
struct ActiveRecording {
    _stream: cpal::Stream,
    buffer: Arc<Mutex<Vec<i16>>>,
    started_at: Instant,
    stop_flag: Arc<AtomicBool>,
}

// SAFETY-NOTE: `cpal::Stream` is !Send on some backends, so we keep it on a dedicated
// capture thread and signal shutdown via an `AtomicBool`.
struct CaptureHandle {
    stop: Arc<AtomicBool>,
    buffer: Arc<Mutex<Vec<i16>>>,
    started_at: Instant,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn build_multipart_wav_body(
    wav: &[u8],
    boundary: &str,
    settings: &VoiceSettings,
    include_model: bool,
) -> Vec<u8> {
    let mut body = Vec::with_capacity(wav.len() + 512);
    if include_model {
        let model_name = if settings.whisper_model.trim().is_empty() {
            "whisper-1"
        } else {
            settings.whisper_model.trim()
        };
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n{model_name}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"temperature\"\r\n\r\n0.0\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\njson\r\n"
        )
        .as_bytes(),
    );
    if settings.input_language != "auto" {
        let lang = settings.input_language.split('-').next().unwrap_or("en");
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\n{lang}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

async fn transcribe_pcm16_http_warm(
    client: &reqwest::Client,
    endpoint: &str,
    samples: &[i16],
    settings: &VoiceSettings,
    include_model: bool,
) -> Result<Option<String>, String> {
    let wav = encode_pcm16_wav(samples, TARGET_SAMPLE_RATE);
    let boundary = format!("----AlphaVoice{}", Uuid::new_v4().simple());
    let body = build_multipart_wav_body(&wav, &boundary, settings, include_model);
    let resp = client
        .post(endpoint)
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Warm STT HTTP error: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!(
            "Warm STT returned HTTP {}: {}",
            status.as_u16(),
            redact_secrets(&text.chars().take(160).collect::<String>())
        ));
    }
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| "Warm STT returned invalid JSON".to_string())?;
    let raw = parsed.get("text").and_then(|v| v.as_str()).unwrap_or("");
    Ok(sanitize_whisper_transcript(raw))
}

fn transcribe_pcm16_whisper_sync(
    alpha_home: &Path,
    samples: &[i16],
    settings: &VoiceSettings,
    pad_silence_tail: bool,
) -> Result<Option<String>, String> {
    let rms = VadDetector::rms_pcm16(samples);
    let dur_ms = (samples.len() as u64 * 1000) / (TARGET_SAMPLE_RATE as u64);
    if rms < MIN_SPEECH_RMS {
        return Ok(None);
    }
    let Some(bin) = find_whisper_binary() else {
        return Err(
            "Local whisper-cli binary not found on PATH. Install whisper.cpp or configure local STT."
                .to_string(),
        );
    };
    let Some(model) = resolve_best_whisper_model(alpha_home, &settings.whisper_model) else {
        return Err(format!(
            "Whisper model 'ggml-{}.bin' not found in {}\\models\\whisper\\.",
            settings.whisper_model,
            alpha_home.display()
        ));
    };

    let model_name = model
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown");

    let mut padded = Vec::with_capacity(
        samples.len() + if pad_silence_tail { SILENCE_TAIL_SAMPLES } else { 0 },
    );
    padded.extend_from_slice(samples);
    if pad_silence_tail {
        padded.resize(samples.len() + SILENCE_TAIL_SAMPLES, 0i16);
    }

    struct TempFileGuard(PathBuf);
    impl Drop for TempFileGuard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    let started = Instant::now();
    let tmp_wav = std::env::temp_dir().join(format!("alpha-voice-{}.wav", Uuid::new_v4().simple()));
    let _cleanup = TempFileGuard(tmp_wav.clone());
    let wav_bytes = encode_pcm16_wav(&padded, TARGET_SAMPLE_RATE);
    {
        let mut f = fs::File::create(&tmp_wav)
            .map_err(|e| format!("Failed to create temporary WAV: {e}"))?;
        f.write_all(&wav_bytes)
            .map_err(|e| format!("Failed to write temporary WAV: {e}"))?;
    }

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 4))
        .unwrap_or(4)
        .to_string();
    let lang = if settings.input_language == "auto" {
        "auto"
    } else {
        settings.input_language.split('-').next().unwrap_or("en")
    };

    let mut cmd = Command::new(bin);
    cmd.args([
        "-m",
        &model.display().to_string(),
        "-f",
        &tmp_wav.display().to_string(),
        "-nt",
        "-t",
        &threads,
        "-l",
        lang,
        "--beam-size",
        "3",
        "--temperature",
        "0.0",
        "--no-fallback",
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("whisper-cli failed to start: {e}"))?;
    let elapsed_ms = started.elapsed().as_millis();
    let stdout_raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr_raw = String::from_utf8_lossy(&out.stderr).trim().to_string();
    log_event(
        "INFO",
        &format!(
            "STT whisper-cli model={model_name} dur_ms={dur_ms} rms={rms:.4} latency_ms={elapsed_ms} stdout='{}' stderr='{}'",
            redact_secrets(&stdout_raw.chars().take(120).collect::<String>()),
            redact_secrets(&stderr_raw.chars().take(120).collect::<String>())
        ),
    );
    if !out.status.success() {
        return Err(format!(
            "whisper-cli exited with {}: {}",
            out.status, stderr_raw
        ));
    }
    Ok(sanitize_whisper_transcript(&stdout_raw))
}

#[cfg(target_os = "windows")]
fn spawn_windows_sapi_live_stt(
    app: AppHandle,
    gen_ref: Arc<AtomicU64>,
    my_gen: u64,
    last_transcript: Arc<Mutex<Option<String>>>,
    tts_speaking: Arc<AtomicBool>,
) -> Result<Child, String> {
    use std::os::windows::process::CommandExt;
    let script = r#"
$ErrorActionPreference = 'Stop'
$cs = @'
using System;
using System.Speech.Recognition;
using System.Threading;
public static class AlphaSapiLive {
    public static void Run() {
        using (var rec = new SpeechRecognitionEngine()) {
            rec.LoadGrammar(new DictationGrammar());
            rec.SetInputToDefaultAudioDevice();
            rec.BabbleTimeout = TimeSpan.Zero;
            rec.InitialSilenceTimeout = TimeSpan.Zero;
            rec.EndSilenceTimeout = TimeSpan.FromMilliseconds(450);
            rec.EndSilenceTimeoutAmbiguous = TimeSpan.FromMilliseconds(600);
            long lastLevelMs = 0;
            rec.AudioLevelUpdated += (s, e) => {
                long now = Environment.TickCount;
                if (now - lastLevelMs >= 70) {
                    lastLevelMs = now;
                    Console.WriteLine("LEVEL:" + e.AudioLevel);
                    Console.Out.Flush();
                }
            };
            rec.SpeechHypothesized += (s, e) => {
                if (e.Result != null && !string.IsNullOrWhiteSpace(e.Result.Text)) {
                    var t = e.Result.Text.Replace("\r", " ").Replace("\n", " ").Trim();
                    Console.WriteLine("PARTIAL:" + t);
                    Console.Out.Flush();
                }
            };
            rec.SpeechRecognized += (s, e) => {
                if (e.Result != null && !string.IsNullOrWhiteSpace(e.Result.Text) && e.Result.Confidence >= 0.22f) {
                    var t = e.Result.Text.Replace("\r", " ").Replace("\n", " ").Trim();
                    Console.WriteLine("FINAL:" + t);
                    Console.Out.Flush();
                }
            };
            rec.RecognizeCompleted += (s, e) => {
                if (e.Error != null) {
                    Console.WriteLine("ERR:" + e.Error.Message.Replace("\r", " ").Replace("\n", " "));
                    Console.Out.Flush();
                }
            };
            rec.RecognizeAsync(RecognizeMode.Multiple);
            Console.WriteLine("READY");
            Console.Out.Flush();
            Thread.Sleep(Timeout.Infinite);
        }
    }
}
'@
Add-Type -TypeDefinition $cs -ReferencedAssemblies 'System.Speech'
[AlphaSapiLive]::Run()
"#;
    let mut child = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| format!("Windows SAPI live speech failed to start: {e}"))?;

    if let Some(stdout) = child.stdout.take() {
        let _ = std::thread::Builder::new()
            .name("alpha-voice-sapi-live-stt".to_string())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if gen_ref.load(Ordering::SeqCst) != my_gen {
                        return;
                    }
                    let trimmed = line.trim();
                    if let Some(lvl_str) = trimmed.strip_prefix("LEVEL:") {
                        if let Ok(raw_lvl) = lvl_str.trim().parse::<f32>() {
                            let norm = ((raw_lvl / 35.0).clamp(0.0, 1.0)).max(if raw_lvl > 0.0 { 0.08 } else { 0.0 });
                            let _ = app.emit(
                                "alpha://voice-event",
                                serde_json::json!({
                                    "state": "recording",
                                    "level": norm,
                                    "live_mic": true,
                                }),
                            );
                        }
                    } else if let Some(partial) = trimmed.strip_prefix("PARTIAL:") {
                        if tts_speaking.load(Ordering::Acquire) {
                            continue;
                        }
                        let clean = partial.trim();
                        if !clean.is_empty() {
                            emit_caption(&app, "user", clean, false);
                        }
                    } else if let Some(final_txt) = trimmed.strip_prefix("FINAL:") {
                        if tts_speaking.load(Ordering::Acquire) {
                            continue;
                        }
                        let clean = final_txt.trim();
                        if !clean.is_empty() {
                            if let Ok(mut lt) = last_transcript.lock() {
                                *lt = Some(clean.to_string());
                            }
                            emit_caption(&app, "user", clean, true);
                        }
                    } else if let Some(err_msg) = trimmed.strip_prefix("ERR:") {
                        let _ = app.emit(
                            "alpha://voice-event",
                            serde_json::json!({
                                "state": "error",
                                "live_mic": false,
                                "error": err_msg.trim(),
                            }),
                        );
                    }
                }
            });
    }
    Ok(child)
}

fn clean_text_for_speech(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            continue;
        }
        let cleaned = trimmed
            .trim_start_matches('#')
            .trim_start_matches('>')
            .trim_start_matches("- ")
            .trim_start_matches("* ")
            .replace("**", "")
            .replace("__", "")
            .replace('`', "");
        if !cleaned.trim().is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(cleaned.trim());
        }
    }
    out
}

pub fn split_sentences(text: &str) -> Vec<String> {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return Vec::new();
    }
    let mut sentences = Vec::new();
    let mut buf = String::new();
    let chars: Vec<char> = clean.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        buf.push(ch);
        let is_break = matches!(ch, '.' | '!' | '?' | '\n')
            && (i + 1 == chars.len() || chars[i + 1].is_whitespace());
        if is_break || buf.len() >= 220 {
            let trimmed = buf.trim().to_string();
            if !trimmed.is_empty() {
                sentences.push(trimmed);
            }
            buf.clear();
        }
    }
    let tail = buf.trim().to_string();
    if !tail.is_empty() {
        sentences.push(tail);
    }
    sentences.truncate(16);
    sentences
}

pub struct VoiceManager {
    alpha_home: PathBuf,
    settings: Mutex<VoiceSettings>,
    capture: Mutex<Option<CaptureHandle>>,
    live_mic_active: AtomicBool,
    sapi_live_child: Mutex<Option<Child>>,
    sapi_live_gen: Arc<AtomicU64>,
    tts_child: Mutex<Option<Child>>,
    tts_gen: Arc<AtomicU64>,
    tts_speaking: Arc<AtomicBool>,
    tts_queue: Mutex<VecDeque<String>>,
    last_transcript: Arc<Mutex<Option<String>>>,
    last_spoken: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
    state: Mutex<String>,
}

impl VoiceManager {
    pub fn new(alpha_home: PathBuf) -> Self {
        let loaded = load_voice_settings(&alpha_home);
        Self {
            alpha_home,
            settings: Mutex::new(loaded),
            capture: Mutex::new(None),
            live_mic_active: AtomicBool::new(false),
            sapi_live_child: Mutex::new(None),
            sapi_live_gen: Arc::new(AtomicU64::new(0)),
            tts_child: Mutex::new(None),
            tts_gen: Arc::new(AtomicU64::new(0)),
            tts_speaking: Arc::new(AtomicBool::new(false)),
            tts_queue: Mutex::new(VecDeque::new()),
            last_transcript: Arc::new(Mutex::new(None)),
            last_spoken: Mutex::new(None),
            last_error: Mutex::new(None),
            state: Mutex::new("idle".to_string()),
        }
    }

    pub fn settings(&self) -> VoiceSettings {
        self.settings.lock().unwrap().clone()
    }

    pub fn update_settings(&self, next: VoiceSettings) -> Result<VoiceSettings, String> {
        let saved = save_voice_settings(&self.alpha_home, &next)?;
        *self.settings.lock().unwrap() = saved.clone();
        Ok(saved)
    }

    pub fn set_hands_free(&self, enabled: bool) -> Result<VoiceSettings, String> {
        let mut s = self.settings();
        s.hands_free_enabled = enabled;
        self.update_settings(s)
    }

    pub fn set_wake_word(&self, enabled: bool, phrase: Option<String>) -> Result<VoiceSettings, String> {
        let mut s = self.settings();
        s.wake_word_enabled = enabled;
        if let Some(p) = phrase {
            if !p.trim().is_empty() {
                s.wake_phrase = p.trim().to_string();
            }
        }
        self.update_settings(s)
    }

    pub fn adjust_speech_rate(&self, delta: f32) -> Result<VoiceSettings, String> {
        let mut s = self.settings();
        s.speech_rate = (s.speech_rate + delta).clamp(0.5, 2.0);
        self.update_settings(s)
    }

    pub fn status(&self) -> VoiceStatus {
        let s = self.settings();
        let recording =
            self.capture.lock().unwrap().is_some() || self.live_mic_active.load(Ordering::Acquire);
        let speaking = self.tts_speaking.load(Ordering::Acquire)
            || self
                .tts_child
                .lock()
                .unwrap()
                .as_mut()
                .map(|c| matches!(c.try_wait(), Ok(None)))
                .unwrap_or(false);
        let cloud_stt_active = s.stt_engine == "local_http" && !is_loopback_url(&s.stt_endpoint);
        let native_mic_available = cpal::default_host().default_input_device().is_some();
        VoiceStatus {
            enabled: s.enabled,
            state: if recording {
                "recording".to_string()
            } else if speaking {
                "speaking".to_string()
            } else {
                self.state.lock().unwrap().clone()
            },
            recording,
            speaking,
            hands_free_active: s.enabled && s.hands_free_enabled,
            wake_word_active: s.enabled && s.wake_word_enabled,
            cloud_stt_active,
            local_whisper_available: find_whisper_binary().is_some(),
            local_piper_available: find_piper_binary().is_some(),
            windows_sapi_available: cfg!(target_os = "windows"),
            native_mic_available,
            last_transcript: self.last_transcript.lock().unwrap().clone(),
            last_spoken: self.last_spoken.lock().unwrap().clone(),
            last_error: self.last_error.lock().unwrap().clone(),
            settings: s,
        }
    }

    pub fn last_spoken(&self) -> Option<String> {
        self.last_spoken.lock().unwrap().clone()
    }

    pub fn start_recording(&self, app: Option<AppHandle>) -> Result<(), String> {
        let settings = self.settings();
        if !settings.enabled {
            return Err("Voice features are disabled in Settings.".to_string());
        }
        let cap_guard = self.capture.lock().unwrap();
        if cap_guard.is_some() {
            return Ok(()); // Prevent duplicate recording sessions.
        }
        drop(cap_guard);

        // Immediately interrupt any active TTS before recording.
        self.stop_speaking();

        let host = cpal::default_host();
        let device = if let Some(ref wanted) = settings.microphone_name {
            host.input_devices()
                .ok()
                .and_then(|mut it| it.find(|d| d.name().ok().as_deref() == Some(wanted.as_str())))
                .or_else(|| host.default_input_device())
        } else {
            host.default_input_device()
        }
        .ok_or_else(|| {
            let msg = "No microphone detected or microphone permission denied.".to_string();
            *self.last_error.lock().unwrap() = Some(msg.clone());
            msg
        })?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let buffer = Arc::new(Mutex::new(Vec::<i16>::with_capacity(TARGET_SAMPLE_RATE as usize * 5)));
        let buf_thread = Arc::clone(&buffer);
        let vad_sens = settings.vad_sensitivity;
        let ready_tx = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
        let tx = ready_tx.0;

        let join = std::thread::Builder::new()
            .name("alpha-voice-capture".to_string())
            .spawn(move || {
                let cfg = match device.default_input_config() {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = tx.send(Err(format!("Microphone config error: {e}")));
                        return;
                    }
                };
                let channels = cfg.channels() as usize;
                let rate = cfg.sample_rate().0;
                let vad = Arc::new(Mutex::new(VadDetector::new(vad_sens, 40, 1100)));
                let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
                let buf_cb = Arc::clone(&buf_thread);
                let vad_cb = Arc::clone(&vad);
                let app_cb = app.clone();
                let emit_ts = Arc::clone(&last_emit);
                let stop_cb = Arc::clone(&stop_thread);

                let stream_res = match cfg.sample_format() {
                    cpal::SampleFormat::F32 => device.build_input_stream(
                        &cfg.into(),
                        move |data: &[f32], _| {
                            if stop_cb.load(Ordering::Relaxed) {
                                return;
                            }
                            let pcm = resample_to_mono_16k(data, channels, rate);
                            if pcm.is_empty() {
                                return;
                            }
                            let (level, ended) = vad_cb.lock().unwrap().push_frame(&pcm);
                            {
                                let mut b = buf_cb.lock().unwrap();
                                let room = MAX_PCM_SAMPLES.saturating_sub(b.len());
                                if room > 0 {
                                    b.extend_from_slice(&pcm[..pcm.len().min(room)]);
                                } else {
                                    stop_cb.store(true, Ordering::Relaxed);
                                }
                            }
                            if let Some(ref handle) = app_cb {
                                let mut ts = emit_ts.lock().unwrap();
                                if ts.elapsed() >= Duration::from_millis(80) || ended {
                                    *ts = Instant::now();
                                    let _ = handle.emit(
                                        "alpha://voice-event",
                                        serde_json::json!({
                                            "state": "recording",
                                            "level": level,
                                            "speech_ended": ended,
                                        }),
                                    );
                                }
                            }
                        },
                        move |err| {
                            if let Some(ref handle) = app {
                                let _ = handle.emit(
                                    "alpha://voice-event",
                                    serde_json::json!({
                                        "state": "error",
                                        "error": format!("Audio device disconnected: {err}"),
                                    }),
                                );
                            }
                        },
                        None,
                    ),
                    _ => Err(cpal::BuildStreamError::StreamConfigNotSupported),
                };

                let stream = match stream_res {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = tx.send(Err(format!("Could not open microphone stream: {e}")));
                        return;
                    }
                };
                if let Err(e) = stream.play() {
                    let _ = tx.send(Err(format!("Could not start microphone capture: {e}")));
                    return;
                }
                let _ = tx.send(Ok(()));

                let active = ActiveRecording {
                    _stream: stream,
                    buffer: buf_thread,
                    started_at: Instant::now(),
                    stop_flag: stop_thread,
                };
                while !active.stop_flag.load(Ordering::Relaxed)
                    && active.started_at.elapsed() < Duration::from_secs(MAX_RECORDING_SECS as u64)
                {
                    let _ = active.buffer.lock().map(|b| b.len());
                    std::thread::sleep(Duration::from_millis(40));
                }
            })
            .map_err(|e| format!("Could not spawn capture thread: {e}"))?;

        match ready_tx.1.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => {
                *self.capture.lock().unwrap() = Some(CaptureHandle {
                    stop,
                    buffer,
                    started_at: Instant::now(),
                    join: Some(join),
                });
                *self.state.lock().unwrap() = "recording".to_string();
                *self.last_error.lock().unwrap() = None;
                Ok(())
            }
            Ok(Err(e)) => {
                *self.last_error.lock().unwrap() = Some(e.clone());
                *self.state.lock().unwrap() = "error".to_string();
                Err(e)
            }
            Err(_) => {
                stop.store(true, Ordering::Relaxed);
                let msg = "Timed out initializing microphone.".to_string();
                *self.last_error.lock().unwrap() = Some(msg.clone());
                Err(msg)
            }
        }
    }

    fn stop_sapi_live_stt(&self) {
        self.sapi_live_gen.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.sapi_live_child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    pub fn cancel_recording(&self) {
        self.live_mic_active.store(false, Ordering::Release);
        self.stop_sapi_live_stt();
        let handle = self.capture.lock().unwrap().take();
        drop(handle);
        *self.state.lock().unwrap() = "idle".to_string();
    }

    pub fn start_mic(&self, app: AppHandle) -> Result<VoiceStatus, String> {
        let settings = self.settings();
        if !settings.enabled {
            return Err("Voice features are disabled in Settings.".to_string());
        }
        {
            let guard = self.capture.lock().map_err(|_| "Voice lock poisoned".to_string())?;
            if guard.is_some() {
                self.live_mic_active.store(true, Ordering::Release);
                return Ok(self.status());
            }
        }

        self.stop_speaking();

        let host = cpal::default_host();
        let device = if let Some(ref wanted) = settings.microphone_name {
            host.input_devices()
                .ok()
                .and_then(|mut it| it.find(|d| d.name().ok().as_deref() == Some(wanted.as_str())))
                .or_else(|| host.default_input_device())
        } else {
            host.default_input_device()
        }
        .ok_or_else(|| {
            let msg = "No microphone detected or microphone permission denied.".to_string();
            if let Ok(mut e) = self.last_error.lock() {
                *e = Some(msg.clone());
            }
            let _ = app.emit(
                "alpha://voice-event",
                serde_json::json!({ "state": "error", "error": msg, "live_mic": false }),
            );
            msg
        })?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let buffer = Arc::new(Mutex::new(Vec::<i16>::with_capacity(TARGET_SAMPLE_RATE as usize * 8)));
        let vad_sens = settings.vad_sensitivity;
        let alpha_home = self.alpha_home.clone();
        let stt_settings = settings.clone();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

        let resolved_model = resolve_best_whisper_model(&alpha_home, &stt_settings.whisper_model);
        let use_local_http =
            stt_settings.stt_engine == "local_http" && is_loopback_url(&stt_settings.stt_endpoint);
        let use_whisper = resolved_model.is_some()
            && (find_whisper_server_binary().is_some() || find_whisper_binary().is_some());

        #[cfg(target_os = "windows")]
        if !use_whisper && !use_local_http {
            self.stop_sapi_live_stt();
            let my_gen = self.sapi_live_gen.fetch_add(1, Ordering::SeqCst) + 1;
            match spawn_windows_sapi_live_stt(
                app.clone(),
                Arc::clone(&self.sapi_live_gen),
                my_gen,
                Arc::clone(&self.last_transcript),
                Arc::clone(&self.tts_speaking),
            ) {
                Ok(child) => {
                    if let Ok(mut guard) = self.sapi_live_child.lock() {
                        *guard = Some(child);
                    }
                    self.live_mic_active.store(true, Ordering::Release);
                    if let Ok(mut st) = self.state.lock() {
                        *st = "recording".to_string();
                    }
                    if let Ok(mut e) = self.last_error.lock() {
                        *e = None;
                    }
                    let _ = app.emit(
                        "alpha://voice-event",
                        serde_json::json!({ "state": "recording", "level": 0.0, "live_mic": true }),
                    );
                    return Ok(self.status());
                }
                Err(err) => {
                    let _ = app.emit(
                        "alpha://voice-event",
                        serde_json::json!({
                            "state": "recording",
                            "live_mic": true,
                            "stt_notice": err,
                        }),
                    );
                }
            }
        }

        let job_slot = Arc::new(LatestSttSlot::new());
        let job_slot_worker = Arc::clone(&job_slot);
        let stop_stt = Arc::clone(&stop);
        let app_stt = app.clone();
        let last_tr_stt = Arc::clone(&self.last_transcript);
        let tts_flag_stt = Arc::clone(&self.tts_speaking);
        let _ = std::thread::Builder::new()
            .name("alpha-voice-stt-worker".to_string())
            .spawn(move || {
                let mut warned_missing = false;
                let warm_server = resolved_model
                    .as_ref()
                    .and_then(|m| WarmWhisperServer::start(m, &stt_settings).ok());
                let http_client = reqwest::Client::builder()
                    .pool_max_idle_per_host(2)
                    .timeout(Duration::from_secs(12))
                    .build()
                    .ok();
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .ok();
                if warm_server.is_some() {
                    std::thread::sleep(Duration::from_millis(350));
                }

                while !stop_stt.load(Ordering::Acquire) {
                    let Some(job) = job_slot_worker.take_blocking(Duration::from_millis(120)) else {
                        continue;
                    };
                    if tts_flag_stt.load(Ordering::Acquire) {
                        continue;
                    }
                    let min_len = if job.is_final {
                        MIN_FINAL_SAMPLES
                    } else {
                        MIN_PARTIAL_SAMPLES
                    };
                    if job.samples.len() < min_len {
                        continue;
                    }
                    let rms = VadDetector::rms_pcm16(&job.samples);
                    if rms < MIN_SPEECH_RMS {
                        continue;
                    }

                    let mut payload = job.samples;
                    if job.is_final {
                        payload.resize(payload.len() + SILENCE_TAIL_SAMPLES, 0i16);
                    }
                    let dur_ms = (payload.len() as u64 * 1000) / (TARGET_SAMPLE_RATE as u64);

                    let result = if let (Some(srv), Some(client), Some(runtime)) =
                        (warm_server.as_ref(), http_client.as_ref(), rt.as_ref())
                    {
                        let r = runtime.block_on(transcribe_pcm16_http_warm(
                            client,
                            &srv.endpoint,
                            &payload,
                            &stt_settings,
                            false,
                        ));
                        log_event(
                            "INFO",
                            &format!(
                                "STT warm-server model={} dur_ms={} rms={:.4} is_final={} e2e_ms={}",
                                srv.model_name,
                                dur_ms,
                                rms,
                                job.is_final,
                                job.enqueued_at.elapsed().as_millis()
                            ),
                        );
                        r
                    } else if let (true, Some(client), Some(runtime)) =
                        (use_local_http, http_client.as_ref(), rt.as_ref())
                    {
                        let r = runtime.block_on(transcribe_pcm16_http_warm(
                            client,
                            stt_settings.stt_endpoint.trim(),
                            &payload,
                            &stt_settings,
                            true,
                        ));
                        log_event(
                            "INFO",
                            &format!(
                                "STT local-http dur_ms={} rms={:.4} is_final={} e2e_ms={}",
                                dur_ms,
                                rms,
                                job.is_final,
                                job.enqueued_at.elapsed().as_millis()
                            ),
                        );
                        r
                    } else {
                        transcribe_pcm16_whisper_sync(&alpha_home, &payload, &stt_settings, false)
                    };

                    match result {
                        Ok(Some(text)) => {
                            if job.is_final {
                                if let Ok(mut lt) = last_tr_stt.lock() {
                                    *lt = Some(text.clone());
                                }
                            }
                            emit_caption(&app_stt, "user", &text, job.is_final);
                        }
                        Ok(None) => {}
                        Err(err) => {
                            if !warned_missing {
                                warned_missing = true;
                                let _ = app_stt.emit(
                                    "alpha://voice-event",
                                    serde_json::json!({
                                        "state": "recording",
                                        "live_mic": true,
                                        "stt_notice": err,
                                    }),
                                );
                            }
                        }
                    }
                }
                job_slot_worker.close();
                drop(warm_server);
            });

        let app_cap = app.clone();
        let buf_thread = Arc::clone(&buffer);
        let job_slot_cap = Arc::clone(&job_slot);
        let join = std::thread::Builder::new()
            .name("alpha-voice-live-mic".to_string())
            .spawn(move || {
                let cfg = match device.default_input_config() {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Microphone config error: {e}")));
                        return;
                    }
                };
                let channels = cfg.channels() as usize;
                let rate = cfg.sample_rate().0;
                let sample_fmt = format!("{:?}", cfg.sample_format());
                log_event(
                    "INFO",
                    &format!(
                        "Live mic opened: sample_rate={} channels={} format={}",
                        rate, channels, sample_fmt
                    ),
                );
                let vad = Arc::new(Mutex::new(VadDetector::new(vad_sens, 40, SILENCE_HANG_MS)));
                let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
                let last_partial = Arc::new(Mutex::new(Instant::now()));
                let pre_roll = Arc::new(Mutex::new(VecDeque::<i16>::with_capacity(PRE_ROLL_SAMPLES + 1024)));
                let utt_buf = Arc::new(Mutex::new(Vec::<i16>::with_capacity(TARGET_SAMPLE_RATE as usize * 8)));
                let in_speech = Arc::new(AtomicBool::new(false));

                let process_f32 = {
                    let stop_cb = Arc::clone(&stop_thread);
                    let vad_cb = Arc::clone(&vad);
                    let emit_ts = Arc::clone(&last_emit);
                    let partial_ts = Arc::clone(&last_partial);
                    let pre_cb = Arc::clone(&pre_roll);
                    let utt_cb = Arc::clone(&utt_buf);
                    let in_speech_cb = Arc::clone(&in_speech);
                    let app_cb = app_cap.clone();
                    let slot_cb = Arc::clone(&job_slot_cap);
                    move |samples_f32: &[f32]| {
                        if stop_cb.load(Ordering::Acquire) {
                            return;
                        }
                        let pcm = resample_to_mono_16k(samples_f32, channels, rate);
                        if pcm.is_empty() {
                            return;
                        }
                        let (level, ended, speaking_now) = match vad_cb.lock() {
                            Ok(mut v) => {
                                let (lvl, end) = v.push_frame(&pcm);
                                (lvl, end, v.speech_started)
                            }
                            Err(_) => return,
                        };

                        if speaking_now {
                            let just_started = !in_speech_cb.swap(true, Ordering::AcqRel);
                            if let Ok(mut b) = utt_cb.lock() {
                                if just_started {
                                    b.clear();
                                    if let Ok(pr) = pre_cb.lock() {
                                        b.extend(pr.iter().copied());
                                    }
                                    if let Ok(mut pt) = partial_ts.lock() {
                                        *pt = Instant::now();
                                    }
                                }
                                let room = MAX_UTTERANCE_SAMPLES.saturating_sub(b.len());
                                if room > 0 {
                                    b.extend_from_slice(&pcm[..pcm.len().min(room)]);
                                }
                                if b.len() >= MAX_UTTERANCE_SAMPLES {
                                    let chunk = std::mem::take(&mut *b);
                                    in_speech_cb.store(false, Ordering::Release);
                                    slot_cb.push(SttJob {
                                        samples: chunk,
                                        is_final: true,
                                        enqueued_at: Instant::now(),
                                    });
                                } else if let Ok(mut pt) = partial_ts.lock() {
                                    if pt.elapsed() >= Duration::from_millis(PARTIAL_INTERVAL_MS)
                                        && b.len() >= MIN_PARTIAL_SAMPLES
                                    {
                                        *pt = Instant::now();
                                        slot_cb.push(SttJob {
                                            samples: b.clone(),
                                            is_final: false,
                                            enqueued_at: Instant::now(),
                                        });
                                    }
                                }
                            }
                        } else if ended {
                            in_speech_cb.store(false, Ordering::Release);
                            if let Ok(mut b) = utt_cb.lock() {
                                b.extend_from_slice(&pcm);
                                if !b.is_empty() {
                                    let chunk = std::mem::take(&mut *b);
                                    slot_cb.push(SttJob {
                                        samples: chunk,
                                        is_final: true,
                                        enqueued_at: Instant::now(),
                                    });
                                }
                            }
                        } else if let Ok(mut pr) = pre_cb.lock() {
                            for &s in &pcm {
                                if pr.len() >= PRE_ROLL_SAMPLES {
                                    pr.pop_front();
                                }
                                pr.push_back(s);
                            }
                        }

                        if let Ok(mut ts) = emit_ts.lock() {
                            if ts.elapsed() >= Duration::from_millis(70) || ended {
                                *ts = Instant::now();
                                let _ = app_cb.emit(
                                    "alpha://voice-event",
                                    serde_json::json!({
                                        "state": "recording",
                                        "level": level,
                                        "speech_ended": ended,
                                        "live_mic": true,
                                    }),
                                );
                            }
                        }
                    }
                };

                let err_app = app_cap.clone();
                let on_err = move |err: cpal::StreamError| {
                    let _ = err_app.emit(
                        "alpha://voice-event",
                        serde_json::json!({
                            "state": "error",
                            "live_mic": false,
                            "error": format!("Audio device disconnected: {err}"),
                        }),
                    );
                };

                let stream_res = match cfg.sample_format() {
                    cpal::SampleFormat::F32 => {
                        let proc = process_f32;
                        device.build_input_stream(&cfg.into(), move |data: &[f32], _| proc(data), on_err, None)
                    }
                    cpal::SampleFormat::I16 => {
                        let proc = process_f32;
                        device.build_input_stream(
                            &cfg.into(),
                            move |data: &[i16], _| {
                                let conv: Vec<f32> = data.iter().map(|&s| (s as f32) / (i16::MAX as f32)).collect();
                                proc(&conv);
                            },
                            on_err,
                            None,
                        )
                    }
                    cpal::SampleFormat::U16 => {
                        let proc = process_f32;
                        device.build_input_stream(
                            &cfg.into(),
                            move |data: &[u16], _| {
                                let conv: Vec<f32> = data
                                    .iter()
                                    .map(|&s| ((s as f32) / (u16::MAX as f32)) * 2.0 - 1.0)
                                    .collect();
                                proc(&conv);
                            },
                            on_err,
                            None,
                        )
                    }
                    _ => Err(cpal::BuildStreamError::StreamConfigNotSupported),
                };

                let stream = match stream_res {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Could not open microphone stream: {e}")));
                        return;
                    }
                };
                if let Err(e) = stream.play() {
                    let _ = ready_tx.send(Err(format!("Could not start microphone capture: {e}")));
                    return;
                }
                let _ = ready_tx.send(Ok(()));

                let active = ActiveRecording {
                    _stream: stream,
                    buffer: buf_thread,
                    started_at: Instant::now(),
                    stop_flag: stop_thread,
                };
                while !active.stop_flag.load(Ordering::Acquire) {
                    let _ = active.buffer.lock().map(|b| b.len());
                    std::thread::sleep(Duration::from_millis(40));
                }
            })
            .map_err(|e| format!("Could not spawn live mic thread: {e}"))?;

        match ready_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => {
                if let Ok(mut guard) = self.capture.lock() {
                    *guard = Some(CaptureHandle {
                        stop,
                        buffer,
                        started_at: Instant::now(),
                        join: Some(join),
                    });
                }
                self.live_mic_active.store(true, Ordering::Release);
                if let Ok(mut st) = self.state.lock() {
                    *st = "recording".to_string();
                }
                if let Ok(mut e) = self.last_error.lock() {
                    *e = None;
                }
                let _ = app.emit(
                    "alpha://voice-event",
                    serde_json::json!({ "state": "recording", "level": 0.0, "live_mic": true }),
                );
                Ok(self.status())
            }
            Ok(Err(e)) => {
                if let Ok(mut err) = self.last_error.lock() {
                    *err = Some(e.clone());
                }
                if let Ok(mut st) = self.state.lock() {
                    *st = "error".to_string();
                }
                let _ = app.emit(
                    "alpha://voice-event",
                    serde_json::json!({ "state": "error", "error": e, "live_mic": false }),
                );
                Err(e)
            }
            Err(_) => {
                stop.store(true, Ordering::Release);
                let msg = "Timed out initializing microphone.".to_string();
                if let Ok(mut err) = self.last_error.lock() {
                    *err = Some(msg.clone());
                }
                Err(msg)
            }
        }
    }

    pub fn stop_mic(&self, app: Option<AppHandle>) -> VoiceStatus {
        self.live_mic_active.store(false, Ordering::Release);
        self.stop_sapi_live_stt();
        if let Ok(mut guard) = self.capture.lock() {
            let handle = guard.take();
            drop(handle);
        }
        if let Ok(mut st) = self.state.lock() {
            *st = "idle".to_string();
        }
        if let Some(ref handle) = app {
            let _ = handle.emit(
                "alpha://voice-event",
                serde_json::json!({ "state": "idle", "level": 0.0, "live_mic": false }),
            );
        }
        self.status()
    }

    pub async fn stop_recording_and_transcribe(
        &self,
        is_wake_word_context: bool,
    ) -> Result<VoiceStopResult, String> {
        let handle = self.capture.lock().unwrap().take();
        let Some(handle) = handle else {
            return Ok(VoiceStopResult {
                duration_ms: 0,
                sample_count: 0,
                transcript: None,
                engine_used: "none".to_string(),
                used_cloud: false,
                error: None,
            });
        };
        let duration_ms = handle.started_at.elapsed().as_millis() as u64;
        let samples = {
            let guard = handle.buffer.lock().unwrap();
            guard.clone()
        };
        drop(handle); // release microphone BEFORE running STT!
        *self.state.lock().unwrap() = "processing".to_string();

        if samples.is_empty() {
            *self.state.lock().unwrap() = "idle".to_string();
            return Ok(VoiceStopResult {
                duration_ms,
                sample_count: 0,
                transcript: None,
                engine_used: "none".to_string(),
                used_cloud: false,
                error: Some("No audio captured.".to_string()),
            });
        }

        let settings = self.settings();
        let result = self
            .transcribe_pcm16(&samples, &settings, is_wake_word_context)
            .await;

        *self.state.lock().unwrap() = "idle".to_string();
        match &result {
            Ok(Some(text)) => {
                *self.last_transcript.lock().unwrap() = Some(text.clone());
                *self.last_error.lock().unwrap() = None;
                let used_cloud = !is_loopback_url(&settings.stt_endpoint)
                    && settings.stt_engine == "local_http";
                Ok(VoiceStopResult {
                    duration_ms,
                    sample_count: samples.len(),
                    transcript: Some(text.clone()),
                    engine_used: settings.stt_engine,
                    used_cloud,
                    error: None,
                })
            }
            Ok(None) => Ok(VoiceStopResult {
                duration_ms,
                sample_count: samples.len(),
                transcript: None,
                engine_used: settings.stt_engine,
                used_cloud: false,
                error: None,
            }),
            Err(err) => {
                *self.last_error.lock().unwrap() = Some(err.clone());
                Ok(VoiceStopResult {
                    duration_ms,
                    sample_count: samples.len(),
                    transcript: None,
                    engine_used: settings.stt_engine,
                    used_cloud: false,
                    error: Some(err.clone()),
                })
            }
        }
    }

    async fn transcribe_pcm16(
        &self,
        samples: &[i16],
        settings: &VoiceSettings,
        is_wake_word_context: bool,
    ) -> Result<Option<String>, String> {
        // Strict privacy rule: never send wake-word or local_only audio to non-loopback cloud.
        if settings.stt_engine == "local_http" {
            let loopback = is_loopback_url(&settings.stt_endpoint);
            if !loopback && (is_wake_word_context || settings.privacy_mode == "local_only") {
                return Err(
                    "Blocked cloud STT request: privacy mode is local_only (or wake-word detection)."
                        .to_string(),
                );
            }
            let wav = encode_pcm16_wav(samples, TARGET_SAMPLE_RATE);
            let boundary = format!("----AlphaVoice{}", Uuid::new_v4().simple());
            let mut body = Vec::with_capacity(wav.len() + 512);
            let model_name = if settings.whisper_model.trim().is_empty() {
                "whisper-1"
            } else {
                settings.whisper_model.trim()
            };
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n{model_name}\r\n"
                )
                .as_bytes(),
            );
            if settings.input_language != "auto" {
                let lang = settings.input_language.split('-').next().unwrap_or("en");
                body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\n{lang}\r\n"
                    )
                    .as_bytes(),
                );
            }
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
                )
                .as_bytes(),
            );
            body.extend_from_slice(&wav);
            body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .map_err(|e| format!("HTTP STT client error: {e}"))?;
            let resp = client
                .post(settings.stt_endpoint.trim())
                .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
                .body(body)
                .send()
                .await
                .map_err(|e| {
                    format!(
                        "Could not reach STT endpoint ({}): {e}",
                        settings.stt_endpoint
                    )
                })?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(format!(
                    "STT endpoint returned HTTP {}: {}",
                    status.as_u16(),
                    redact_secrets(&text.chars().take(180).collect::<String>())
                ));
            }
            let parsed: serde_json::Value = serde_json::from_str(&text)
                .map_err(|_| "STT endpoint returned invalid JSON (expected { text: ... }).".to_string())?;
            let transcript = parsed
                .get("text")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            return Ok(transcript);
        }

        if settings.stt_engine == "web_speech" {
            return Err(
                "Web Speech mode runs inside the composer UI; switch to local_whisper for native microphone capture."
                    .to_string(),
            );
        }

        // Local whisper-cli (zero audio retention: temp WAV deleted immediately).
        let Some(bin) = find_whisper_binary() else {
            return Err(
                "Local whisper-cli binary not found on PATH. Install whisper.cpp or switch STT engine in Settings → Voice."
                    .to_string(),
            );
        };
        let Some(model) = find_whisper_model(&self.alpha_home, &settings.whisper_model) else {
            return Err(format!(
                "Whisper model 'ggml-{}.bin' not found in {}\\models\\whisper\\. Download it explicitly or choose another model size.",
                settings.whisper_model,
                self.alpha_home.display()
            ));
        };

        let tmp_wav = std::env::temp_dir().join(format!("alpha-voice-{}.wav", Uuid::new_v4().simple()));
        let wav_bytes = encode_pcm16_wav(samples, TARGET_SAMPLE_RATE);
        {
            let mut f = fs::File::create(&tmp_wav)
                .map_err(|e| format!("Failed to create temporary WAV: {e}"))?;
            f.write_all(&wav_bytes)
                .map_err(|e| format!("Failed to write temporary WAV: {e}"))?;
        }

        let mut cmd = Command::new(bin);
        cmd.args(["-m", &model.display().to_string(), "-f", &tmp_wav.display().to_string(), "-nt"]);
        if settings.input_language != "auto" {
            let lang = settings.input_language.split('-').next().unwrap_or("en");
            cmd.args(["-l", lang]);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output();
        // Zero audio retention: always delete the temporary WAV immediately.
        let _ = fs::remove_file(&tmp_wav);

        let out = out.map_err(|e| format!("whisper-cli failed to start: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "whisper-cli exited with {}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            Ok(None)
        } else {
            Ok(Some(text))
        }
    }

    pub fn speak(&self, text: &str) -> Result<bool, String> {
        self.speak_with_events(text, None)
    }

    pub fn speak_with_events(&self, text: &str, app: Option<AppHandle>) -> Result<bool, String> {
        let settings = self.settings();
        if !settings.enabled {
            return Ok(false);
        }
        let clean = redact_secrets(text).trim().to_string();
        if clean.is_empty() {
            return Ok(false);
        }
        let clipped: String = clean.chars().take(1200).collect();

        // Interrupt existing playback & bump generation so stale watchers cannot emit events.
        self.stop_speaking();
        let my_gen = self.tts_gen.fetch_add(1, Ordering::SeqCst) + 1;
        {
            let mut q = self.tts_queue.lock().unwrap();
            if q.len() >= MAX_TTS_QUEUE {
                q.pop_front();
            }
            q.push_back(clipped.clone());
        }
        *self.last_spoken.lock().unwrap() = Some(clipped.clone());

        if settings.tts_engine == "web_speech" {
            if let Some(ref handle) = app {
                emit_caption(handle, "agent", &clipped, true);
            }
            return Ok(false);
        }

        if settings.tts_engine == "local_piper" {
            if let Some(piper) = find_piper_binary() {
                let mut child = Command::new(piper)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| format!("Failed to spawn Piper TTS: {e}"))?;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(clipped.as_bytes());
                }
                *self.tts_child.lock().unwrap() = Some(child);
                *self.state.lock().unwrap() = "speaking".to_string();
                if let Some(ref handle) = app {
                    emit_caption(handle, "agent", &clipped, true);
                    let _ = handle.emit(
                        "alpha://voice-event",
                        serde_json::json!({
                            "state": "speaking",
                            "speaking": true,
                            "subtitle_index": 0,
                            "subtitle_text": clipped,
                            "total_sentences": 1,
                        }),
                    );
                }
                return Ok(true);
            }
        }

        // Default zero-setup offline TTS on Windows: SAPI SpeechSynthesizer with explicit
        // default audio device output, UTF-8 stdin sentences (immune to quoting/markdown),
        // and real per-sentence stdout markers for synchronized subtitles.
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let speech_clean = clean_text_for_speech(&clipped);
            let sentences = split_sentences(&speech_clean);
            if sentences.is_empty() {
                return Ok(false);
            }
            let sapi_rate = ((settings.speech_rate - 1.0) * 6.0).round().clamp(-10.0, 10.0) as i32;
            let sapi_vol = (settings.volume * 100.0).round().clamp(15.0, 100.0) as i32;
            let voice_clause = settings
                .tts_voice
                .as_deref()
                .filter(|v| !v.trim().is_empty())
                .map(|v| format!("try {{ $s.SelectVoice('{}') }} catch {{}}; ", escape_ps_single(v)))
                .unwrap_or_default();
            let script = format!(
                "[Console]::InputEncoding = [System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToDefaultAudioDevice(); {voice_clause}$s.Rate = {sapi_rate}; $s.Volume = {sapi_vol}; $i = 0; while (($line = [Console]::In.ReadLine()) -ne $null) {{ if ($line.Trim().Length -gt 0) {{ [Console]::Out.WriteLine(\"SENT:$i\"); [Console]::Out.Flush(); $s.Speak($line) }}; $i++ }}; $s.Dispose(); [Console]::Out.WriteLine('DONE'); [Console]::Out.Flush()"
            );
            let mut child = Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .creation_flags(0x0800_0000)
                .spawn()
                .map_err(|e| format!("Windows SAPI speech failed to start: {e}"))?;
            if let Some(mut stdin) = child.stdin.take() {
                let payload = sentences.join("\n") + "\n";
                let _ = stdin.write_all(payload.as_bytes());
                let _ = stdin.flush();
            }
            let stdout_opt = child.stdout.take();
            *self.tts_child.lock().unwrap() = Some(child);
            self.tts_speaking.store(true, Ordering::Release);
            *self.state.lock().unwrap() = "speaking".to_string();

            if let Some(stdout) = stdout_opt {
                let gen_ref = Arc::clone(&self.tts_gen);
                let speaking_flag = Arc::clone(&self.tts_speaking);
                let total = sentences.len();
                let app_clone = app.clone();
                let _ = std::thread::Builder::new()
                    .name("alpha-tts-subtitle-sync".to_string())
                    .spawn(move || {
                        let reader = BufReader::new(stdout);
                        for line in reader.lines().map_while(Result::ok) {
                            if gen_ref.load(Ordering::SeqCst) != my_gen {
                                return;
                            }
                            let t = line.trim();
                            if let Some(idx_str) = t.strip_prefix("SENT:") {
                                if let Ok(idx) = idx_str.parse::<usize>() {
                                    if let (Some(handle), Some(text_chunk)) =
                                        (app_clone.as_ref(), sentences.get(idx))
                                    {
                                        emit_caption(handle, "agent", text_chunk, true);
                                        let _ = handle.emit(
                                            "alpha://voice-event",
                                            serde_json::json!({
                                                "state": "speaking",
                                                "speaking": true,
                                                "subtitle_index": idx,
                                                "subtitle_text": text_chunk,
                                                "total_sentences": total,
                                            }),
                                        );
                                    }
                                }
                            } else if t == "DONE" {
                                break;
                            }
                        }
                        if gen_ref.load(Ordering::SeqCst) == my_gen {
                            speaking_flag.store(false, Ordering::Release);
                            if let Some(handle) = app_clone.as_ref() {
                                let _ = handle.emit(
                                    "alpha://voice-event",
                                    serde_json::json!({
                                        "state": "idle",
                                        "speaking": false,
                                        "completed": true,
                                    }),
                                );
                            }
                        }
                    });
            }
            return Ok(true);
        }

        #[cfg(not(target_os = "windows"))]
        {
            Err("No local TTS binary found (install Piper).".to_string())
        }
    }

    pub fn stop_speaking(&self) {
        self.tts_gen.fetch_add(1, Ordering::SeqCst);
        self.tts_speaking.store(false, Ordering::Release);
        self.tts_queue.lock().unwrap().clear();
        if let Some(mut child) = self.tts_child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let mut st = self.state.lock().unwrap();
        if *st == "speaking" {
            *st = "idle".to_string();
        }
    }

    pub fn shutdown(&self) {
        self.cancel_recording();
        self.stop_speaking();
    }
}

impl Drop for VoiceManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vad_rejects_brief_click_and_detects_speech_end() {
        let mut vad = VadDetector::new(0.6, 40, 200);
        let quiet = vec![50i16; 640];
        let loud = vec![6000i16; 640];
        // Single loud spike (keyboard click) must not trigger speech_started.
        let (_, end1) = vad.push_frame(&loud);
        assert!(!vad.speech_started);
        assert!(!end1);
        vad.push_frame(&quiet);
        // Sustained speech triggers speech_started.
        vad.push_frame(&loud);
        vad.push_frame(&loud);
        vad.push_frame(&loud);
        assert!(vad.speech_started);
        // Silence frames trigger utterance end.
        let mut ended = false;
        for _ in 0..8 {
            if vad.push_frame(&quiet).1 {
                ended = true;
                break;
            }
        }
        assert!(ended);
    }

    #[test]
    fn resamples_and_encodes_valid_pcm16_wav() {
        let stereo_48k = vec![0.25f32; 96]; // 48 stereo frames
        let mono_16k = resample_to_mono_16k(&stereo_48k, 2, 48_000);
        assert_eq!(mono_16k.len(), 16);
        let wav = encode_pcm16_wav(&mono_16k, TARGET_SAMPLE_RATE);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + mono_16k.len() * 2);
    }

    #[test]
    fn settings_persist_and_cloud_stt_blocked_in_local_only_mode() {
        let dir = std::env::temp_dir().join(format!("alpha-voice-test-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let mgr = VoiceManager::new(dir.clone());
        let mut s = mgr.settings();
        s.input_language = "en-IN".to_string();
        s.output_language = "ta".to_string();
        s.wake_word_enabled = true;
        s.wake_phrase = "Alpha Listen".to_string();
        s.stt_engine = "local_http".to_string();
        s.stt_endpoint = "https://api.example.com/v1/audio/transcriptions".to_string();
        s.privacy_mode = "local_only".to_string();
        let saved = mgr.update_settings(s).unwrap();
        assert_eq!(saved.input_language, "en-IN");
        assert_eq!(saved.output_language, "ta");

        let reloaded = load_voice_settings(&dir);
        assert!(reloaded.wake_word_enabled);
        assert_eq!(reloaded.wake_phrase, "Alpha Listen");

        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = rt
            .block_on(mgr.transcribe_pcm16(&[100, 200, 300], &reloaded, true))
            .unwrap_err();
        assert!(err.contains("Blocked cloud STT"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loopback_url_check_and_missing_whisper_reported_honestly() {
        assert!(is_loopback_url("http://127.0.0.1:8080/v1/audio/transcriptions"));
        assert!(!is_loopback_url("https://api.openai.com/v1/audio/transcriptions"));

        let dir = std::env::temp_dir().join(format!("alpha-voice-miss-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let mgr = VoiceManager::new(dir.clone());
        let mut s = mgr.settings();
        s.stt_engine = "local_whisper".to_string();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let res = rt.block_on(mgr.transcribe_pcm16(&[0; 160], &s, false));
        // Either whisper-cli is absent (honest error) or model missing (honest error).
        assert!(res.is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shutdown_and_stop_speaking_are_idempotent() {
        let dir = std::env::temp_dir().join(format!("alpha-voice-stop-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let mgr = VoiceManager::new(dir.clone());
        mgr.cancel_recording();
        mgr.stop_speaking();
        mgr.shutdown();
        let st = mgr.status();
        assert!(!st.recording);
        assert!(!st.speaking);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resampler_anti_aliases_and_sanitizes_hallucinations() {
        let mut stereo_48k = Vec::with_capacity(48_000 * 2);
        for i in 0..48_000 {
            let v = ((i as f32) * 0.05).sin() * 0.5;
            stereo_48k.push(v);
            stereo_48k.push(v);
        }
        let mono_16k = resample_to_mono_16k(&stereo_48k, 2, 48_000);
        assert_eq!(mono_16k.len(), 16_000);
        assert!(VadDetector::rms_pcm16(&mono_16k) > 0.2);

        assert_eq!(sanitize_whisper_transcript("[BLANK_AUDIO]  "), None);
        assert_eq!(
            sanitize_whisper_transcript("  open notepad [Music] "),
            Some("open notepad".to_string())
        );

        let slot = LatestSttSlot::new();
        slot.push(SttJob {
            samples: vec![1, 2],
            is_final: false,
            enqueued_at: Instant::now(),
        });
        slot.push(SttJob {
            samples: vec![3, 4, 5],
            is_final: false,
            enqueued_at: Instant::now(),
        });
        let latest = slot.take_blocking(Duration::from_millis(10)).unwrap();
        assert_eq!(latest.samples, vec![3, 4, 5]);
    }
}
