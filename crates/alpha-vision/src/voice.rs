use crate::config::{VoiceConfig, VoiceMode};
use crate::platform::{DesktopAction, MouseButton};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceStatus {
    pub mode: VoiceMode,
    pub mic_streaming: bool,
    pub audio_destination: String,
    pub local_only_capable: bool,
}

pub struct VoiceController {
    cfg: VoiceConfig,
    mic_streaming: bool,
}

impl VoiceController {
    pub fn new(cfg: VoiceConfig) -> Self {
        Self {
            cfg,
            mic_streaming: false,
        }
    }

    pub fn set_mic_streaming(&mut self, active: bool) {
        if self.cfg.mode == VoiceMode::TextOnly {
            self.mic_streaming = false;
        } else {
            self.mic_streaming = active;
        }
    }

    pub fn status(&self) -> VoiceStatus {
        let dest = match self.cfg.mode {
            VoiceMode::TextOnly => "none (text-only mode)".to_string(),
            VoiceMode::LocalWhisper => self
                .cfg
                .whisper_endpoint
                .clone()
                .unwrap_or_else(|| "local whisper process".to_string()),
            VoiceMode::GeminiLiveAudio => "Google Gemini Live WebSocket".to_string(),
            VoiceMode::AlphaVoiceBridge => "ALPHA CODE voice bridge".to_string(),
        };
        VoiceStatus {
            mode: self.cfg.mode,
            mic_streaming: self.mic_streaming,
            audio_destination: dest,
            local_only_capable: matches!(self.cfg.mode, VoiceMode::TextOnly | VoiceMode::LocalWhisper),
        }
    }

    /// Deterministic natural-language desktop command parser for text-only & STT transcripts.
    pub fn parse_instruction(&self, text: &str) -> Option<DesktopAction> {
        let trimmed = text.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("click ") {
            let parts: Vec<&str> = rest.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()).collect();
            if parts.len() >= 2 {
                if let (Ok(x), Ok(y)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) {
                    return Some(DesktopAction::Click {
                        x,
                        y,
                        button: MouseButton::Left,
                        double: false,
                    });
                }
            }
        }
        if let Some(rest) = trimmed.strip_prefix("type ").or_else(|| trimmed.strip_prefix("TYPE ")) {
            return Some(DesktopAction::TypeText {
                text: rest.to_string(),
            });
        }
        if let Some(rest) = trimmed.strip_prefix("focus ").or_else(|| trimmed.strip_prefix("switch to ")) {
            return Some(DesktopAction::SwitchApp {
                title_contains: rest.trim().to_string(),
            });
        }
        if let Some(rest) = lower.strip_prefix("scroll ") {
            if let Ok(dy) = rest.trim().parse::<i32>() {
                return Some(DesktopAction::Scroll { dx: 0, dy });
            }
        }
        None
    }
}
