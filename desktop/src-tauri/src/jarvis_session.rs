//! Unified ALPHA VISION Jarvis Mode session manager.
//!
//! Coordinates ONE persistent assistant identity (`ALPHA`), ONE continuous SQLite v4
//! `conversation_id` across both voice and text inputs, the authoritative 14-state
//! lifecycle, synchronized subtitles, priority interruption (`turn_generation` stale-reply
//! protection), and safety approvals for destructive or ambiguous actions.
//!
//! Reuses existing `VoiceManager`, `AlphaVisionRuntime`, `ExecutionManager`, and
//! `AlphaMemoryEngine` without duplicating any harness or runtime.

use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JarvisState {
    #[default]
    Idle,
    Listening,
    Transcribing,
    Understanding,
    Thinking,
    Observing,
    Planning,
    WaitingForApproval,
    Executing,
    Verifying,
    Speaking,
    Interrupted,
    Completed,
    Error,
}

impl JarvisState {
    #[allow(dead_code)]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Idle => "IDLE",
            Self::Listening => "LISTENING",
            Self::Transcribing => "TRANSCRIBING",
            Self::Understanding => "UNDERSTANDING",
            Self::Thinking => "THINKING",
            Self::Observing => "OBSERVING",
            Self::Planning => "PLANNING",
            Self::WaitingForApproval => "WAITING_FOR_APPROVAL",
            Self::Executing => "EXECUTING",
            Self::Verifying => "VERIFYING",
            Self::Speaking => "SPEAKING",
            Self::Interrupted => "INTERRUPTED",
            Self::Completed => "COMPLETED",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ResponseModality {
    /// Voice reply + subtitles when the user spoke; text-only when typed.
    Auto,
    /// Always speak replies and show synchronized subtitles.
    #[default]
    VoiceSubtitles,
    /// Never auto-speak replies.
    TextOnly,
}

impl ResponseModality {
    pub fn should_speak(&self, input_modality: &str) -> bool {
        match self {
            Self::VoiceSubtitles => true,
            Self::TextOnly => false,
            Self::Auto => input_modality.eq_ignore_ascii_case("voice"),
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "voice_subtitles" | "voice" => Self::VoiceSubtitles,
            "text_only" | "text" => Self::TextOnly,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum JarvisSessionMode {
    #[default]
    Idle,
    PushToTalk,
    Conversation,
}

impl JarvisSessionMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "push_to_talk" | "ptt" => Self::PushToTalk,
            "conversation" | "continuous" => Self::Conversation,
            _ => Self::Idle,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JarvisPendingApproval {
    pub id: String,
    pub kind: String, // "destructive_request" | "dry_run_plan" | "vision_ticket"
    pub title: String,
    pub reason: String,
    pub original_input: String,
    pub input_modality: String,
    pub task_id: Option<String>,
    pub ticket_id: Option<u64>,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JarvisPrefs {
    pub response_modality: ResponseModality,
    pub active_conversation_id: String,
    #[serde(default)]
    pub launch_floating_circle: bool,
    /// Independent ALPHA VISION perception/vision model (never overwrites chat/orchestrator config).
    #[serde(default)]
    pub vision_provider_id: Option<String>,
    #[serde(default)]
    pub vision_model_id: Option<String>,
    /// Optional independent ALPHA VISION reasoning model.
    #[serde(default)]
    pub reasoning_provider_id: Option<String>,
    #[serde(default)]
    pub reasoning_model_id: Option<String>,
    /// Resource profile for Vision capture pipeline (`low_resource` | `balanced` | `high_performance`).
    #[serde(default)]
    pub resource_profile: Option<String>,
}

impl Default for JarvisPrefs {
    fn default() -> Self {
        Self {
            response_modality: ResponseModality::Auto,
            active_conversation_id: format!("conv-{}", Uuid::new_v4().simple()),
            launch_floating_circle: false,
            vision_provider_id: None,
            vision_model_id: None,
            reasoning_provider_id: None,
            reasoning_model_id: None,
            resource_profile: Some("balanced".to_string()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JarvisSnapshot {
    pub state: JarvisState,
    pub session_mode: JarvisSessionMode,
    pub response_modality: ResponseModality,
    pub conversation_id: String,
    pub turn_generation: u64,
    pub active_execution_id: Option<String>,
    pub current_task: Option<String>,
    pub active_window_title: Option<String>,
    pub last_app_launched: Option<String>,
    pub last_observation_frame_id: Option<u64>,
    pub vision_provider_id: Option<String>,
    pub vision_model_id: Option<String>,
    pub reasoning_provider_id: Option<String>,
    pub reasoning_model_id: Option<String>,
    #[serde(default)]
    pub resource_profile: Option<String>,
    pub user_subtitle: String,
    pub user_subtitle_final: bool,
    pub assistant_subtitle: String,
    pub subtitle_index: usize,
    pub subtitle_total: usize,
    pub last_input_modality: String,
    pub last_error: Option<String>,
    pub pending_approval: Option<JarvisPendingApproval>,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct JarvisInputReply {
    pub ok: bool,
    pub turn_generation: u64,
    pub conversation_id: String,
    pub handled_locally: bool,
    pub execution_id: Option<String>,
    pub spoken: bool,
    pub assistant_text: Option<String>,
    pub speech_error: Option<String>,
    pub snapshot: JarvisSnapshot,
}

fn prefs_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("desktop-jarvis.json")
}

pub fn load_prefs(alpha_home: &Path) -> JarvisPrefs {
    let Ok(raw) = fs::read_to_string(prefs_path(alpha_home)) else {
        return JarvisPrefs::default();
    };
    let mut prefs: JarvisPrefs =
        serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_default();
    if prefs.active_conversation_id.trim().is_empty() {
        prefs.active_conversation_id = format!("conv-{}", Uuid::new_v4().simple());
    }
    prefs
}

pub fn save_prefs(alpha_home: &Path, prefs: &JarvisPrefs) -> Result<(), String> {
    write_json_atomic(&prefs_path(alpha_home), prefs)
}

pub struct JarvisManager {
    alpha_home: PathBuf,
    inner: Mutex<JarvisSnapshot>,
    launch_floating_circle: Mutex<bool>,
}

impl JarvisManager {
    pub fn new(alpha_home: PathBuf) -> Self {
        let prefs = load_prefs(&alpha_home);
        let snap = JarvisSnapshot {
            state: JarvisState::Idle,
            session_mode: JarvisSessionMode::Idle,
            response_modality: prefs.response_modality,
            conversation_id: prefs.active_conversation_id,
            turn_generation: 1,
            active_execution_id: None,
            current_task: None,
            active_window_title: None,
            last_app_launched: None,
            last_observation_frame_id: None,
            vision_provider_id: prefs.vision_provider_id,
            vision_model_id: prefs.vision_model_id,
            reasoning_provider_id: prefs.reasoning_provider_id,
            reasoning_model_id: prefs.reasoning_model_id,
            resource_profile: prefs.resource_profile.or_else(|| Some("balanced".to_string())),
            user_subtitle: String::new(),
            user_subtitle_final: false,
            assistant_subtitle: String::new(),
            subtitle_index: 0,
            subtitle_total: 0,
            last_input_modality: "text".to_string(),
            last_error: None,
            pending_approval: None,
            updated_at_ms: chrono::Utc::now().timestamp_millis(),
        };
        Self {
            alpha_home,
            inner: Mutex::new(snap),
            launch_floating_circle: Mutex::new(prefs.launch_floating_circle),
        }
    }

    pub fn snapshot(&self) -> JarvisSnapshot {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn persist_prefs(&self, snap: &JarvisSnapshot) {
        let prefs = JarvisPrefs {
            response_modality: snap.response_modality,
            active_conversation_id: snap.conversation_id.clone(),
            launch_floating_circle: *self
                .launch_floating_circle
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
            vision_provider_id: snap.vision_provider_id.clone(),
            vision_model_id: snap.vision_model_id.clone(),
            reasoning_provider_id: snap.reasoning_provider_id.clone(),
            reasoning_model_id: snap.reasoning_model_id.clone(),
            resource_profile: snap.resource_profile.clone(),
        };
        let _ = save_prefs(&self.alpha_home, &prefs);
    }

    pub fn set_resource_profile(
        &self,
        profile: String,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let normalized = alpha_vision::adaptive_capture::ResourceProfile::from_str_lossy(&profile)
            .as_str()
            .to_string();
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.resource_profile = Some(normalized);
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.persist_prefs(&snap);
        self.emit(app, &snap);
        snap
    }

    pub fn set_vision_model(
        &self,
        provider_id: Option<String>,
        model_id: Option<String>,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let pid = provider_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let mid = model_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            g.vision_provider_id = pid;
            g.vision_model_id = if g.vision_provider_id.is_some() { mid } else { None };
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.persist_prefs(&snap);
        self.emit(app, &snap);
        snap
    }

    pub fn set_reasoning_model(
        &self,
        provider_id: Option<String>,
        model_id: Option<String>,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let pid = provider_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let mid = model_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            g.reasoning_provider_id = pid;
            g.reasoning_model_id = if g.reasoning_provider_id.is_some() { mid } else { None };
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.persist_prefs(&snap);
        self.emit(app, &snap);
        snap
    }

    fn emit(&self, app: Option<&AppHandle>, snap: &JarvisSnapshot) {
        if let Some(handle) = app {
            let _ = handle.emit("alpha://jarvis-event", snap.clone());
        }
    }

    pub fn set_response_modality(
        &self,
        modality: ResponseModality,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.response_modality = modality;
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.persist_prefs(&snap);
        self.emit(app, &snap);
        snap
    }

    pub fn set_session_mode(
        &self,
        mode: JarvisSessionMode,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.session_mode = mode;
            if mode == JarvisSessionMode::Idle && g.state == JarvisState::Listening {
                g.state = JarvisState::Idle;
            } else if mode != JarvisSessionMode::Idle && g.state == JarvisState::Idle {
                g.state = JarvisState::Listening;
            }
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.emit(app, &snap);
        snap
    }

    pub fn set_state(
        &self,
        next: JarvisState,
        task: Option<Option<String>>,
        error: Option<Option<String>>,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.state = next;
            if let Some(t) = task {
                g.current_task = t;
            }
            if let Some(e) = error {
                g.last_error = e;
            }
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.emit(app, &snap);
        snap
    }

    pub fn set_conversation_id(
        &self,
        conversation_id: String,
        bump_generation: bool,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.conversation_id != conversation_id {
                g.conversation_id = conversation_id;
                g.active_execution_id = None;
                g.pending_approval = None;
                g.assistant_subtitle.clear();
                g.user_subtitle.clear();
                g.last_error = None;
                g.current_task = None;
                if bump_generation {
                    g.turn_generation += 1;
                }
            }
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.persist_prefs(&snap);
        self.emit(app, &snap);
        snap
    }

    pub fn begin_turn(
        &self,
        user_text: &str,
        input_modality: &str,
        active_window_title: Option<String>,
        app: Option<&AppHandle>,
    ) -> (u64, JarvisSnapshot) {
        let (gen, snap) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.turn_generation += 1;
            g.state = JarvisState::Understanding;
            g.user_subtitle = user_text.trim().to_string();
            g.user_subtitle_final = true;
            g.assistant_subtitle.clear();
            g.subtitle_index = 0;
            g.subtitle_total = 0;
            g.last_input_modality = input_modality.to_string();
            g.last_error = None;
            g.current_task = Some(user_text.chars().take(80).collect());
            if active_window_title.is_some() {
                g.active_window_title = active_window_title;
            }
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            (g.turn_generation, g.clone())
        };
        self.emit(app, &snap);
        (gen, snap)
    }

    /// Guard against stale async replies arriving after interruption or new conversation.
    pub fn is_current_turn(&self, gen: u64) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .turn_generation
            == gen
    }

    pub fn update_user_subtitle(
        &self,
        text: &str,
        is_final: bool,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.user_subtitle = text.to_string();
            g.user_subtitle_final = is_final;
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.emit(app, &snap);
        snap
    }

    pub fn update_assistant_subtitle(
        &self,
        gen: u64,
        text: &str,
        index: usize,
        total: usize,
        speaking: bool,
        app: Option<&AppHandle>,
    ) -> Option<JarvisSnapshot> {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.turn_generation != gen {
                return None;
            }
            g.assistant_subtitle = text.to_string();
            g.subtitle_index = index;
            g.subtitle_total = total;
            if speaking {
                g.state = JarvisState::Speaking;
            }
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.emit(app, &snap);
        Some(snap)
    }

    pub fn set_execution_link(
        &self,
        gen: u64,
        exec_id: Option<String>,
        app: Option<&AppHandle>,
    ) -> Option<JarvisSnapshot> {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.turn_generation != gen {
                return None;
            }
            g.active_execution_id = exec_id;
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.emit(app, &snap);
        Some(snap)
    }

    pub fn set_context_observation(
        &self,
        frame_id: Option<u64>,
        active_window: Option<String>,
        app_launched: Option<String>,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if frame_id.is_some() {
                g.last_observation_frame_id = frame_id;
            }
            if active_window.is_some() {
                g.active_window_title = active_window;
            }
            if app_launched.is_some() {
                g.last_app_launched = app_launched;
            }
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.emit(app, &snap);
        snap
    }

    pub fn set_pending_approval(
        &self,
        approval: Option<JarvisPendingApproval>,
        app: Option<&AppHandle>,
    ) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let has = approval.is_some();
            g.pending_approval = approval;
            if has {
                g.state = JarvisState::WaitingForApproval;
            } else if g.state == JarvisState::WaitingForApproval {
                g.state = JarvisState::Idle;
            }
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.emit(app, &snap);
        snap
    }

    pub fn interrupt(&self, reason: &str, app: Option<&AppHandle>) -> JarvisSnapshot {
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.turn_generation += 1;
            g.active_execution_id = None;
            g.pending_approval = None;
            g.state = JarvisState::Interrupted;
            g.current_task = Some(reason.to_string());
            g.subtitle_index = 0;
            g.subtitle_total = 0;
            g.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.clone()
        };
        self.emit(app, &snap);
        snap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modality_routing_matches_spec() {
        assert!(ResponseModality::Auto.should_speak("voice"));
        assert!(!ResponseModality::Auto.should_speak("text"));
        assert!(ResponseModality::VoiceSubtitles.should_speak("text"));
        assert!(ResponseModality::VoiceSubtitles.should_speak("voice"));
        assert!(!ResponseModality::TextOnly.should_speak("voice"));
        assert!(!ResponseModality::TextOnly.should_speak("text"));
    }

    #[test]
    fn interruption_increments_turn_generation_and_blocks_stale_updates() {
        let dir = std::env::temp_dir().join(format!("alpha-jarvis-test-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let mgr = JarvisManager::new(dir.clone());
        let conv_id = mgr.snapshot().conversation_id;

        let (gen1, snap1) = mgr.begin_turn("open chrome", "voice", Some("Desktop".into()), None);
        assert_eq!(snap1.conversation_id, conv_id);
        assert_eq!(snap1.state, JarvisState::Understanding);
        assert!(mgr.is_current_turn(gen1));

        let interrupted = mgr.interrupt("User interrupted", None);
        assert_eq!(interrupted.state, JarvisState::Interrupted);
        assert!(!mgr.is_current_turn(gen1));
        assert!(mgr.update_assistant_subtitle(gen1, "stale reply", 0, 1, true, None).is_none());

        // Switching from voice to text MUST preserve the exact same conversation_id!
        let (gen2, snap2) = mgr.begin_turn("actually open notepad", "text", None, None);
        assert_eq!(snap2.conversation_id, conv_id);
        assert!(gen2 > gen1);
        assert!(mgr.update_assistant_subtitle(gen2, "Opening Notepad.", 0, 1, false, None).is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prefs_persist_across_restarts() {
        let dir = std::env::temp_dir().join(format!("alpha-jarvis-persist-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let mgr = JarvisManager::new(dir.clone());
        let orig_conv = mgr.snapshot().conversation_id;
        mgr.set_response_modality(ResponseModality::VoiceSubtitles, None);

        let reloaded = JarvisManager::new(dir.clone());
        assert_eq!(reloaded.snapshot().conversation_id, orig_conv);
        assert_eq!(reloaded.snapshot().response_modality, ResponseModality::VoiceSubtitles);

        reloaded.set_vision_model(Some("openai".to_string()), Some("gpt-4o".to_string()), None);
        reloaded.set_reasoning_model(Some("anthropic".to_string()), Some("claude-sonnet-4-5".to_string()), None);
        let reloaded2 = JarvisManager::new(dir.clone());
        assert_eq!(reloaded2.snapshot().vision_provider_id.as_deref(), Some("openai"));
        assert_eq!(reloaded2.snapshot().vision_model_id.as_deref(), Some("gpt-4o"));
        assert_eq!(reloaded2.snapshot().reasoning_provider_id.as_deref(), Some("anthropic"));
        // Verify desktop-jarvis.json stays isolated from desktop-orchestration.json
        assert!(!dir.join("desktop-orchestration.json").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn voice_intent_safe_apps_and_destructive_gate() {
        assert_eq!(
            crate::voice_intent::resolve_safe_app_launch("vs code"),
            Some(("Visual Studio Code", "code"))
        );
        assert!(crate::voice_intent::resolve_safe_app_launch("rm -rf /").is_none());
        assert!(crate::voice_intent::is_destructive_request("delete my project folder").is_some());
        assert!(crate::voice_intent::is_destructive_request("send email to boss").is_some());
        assert!(crate::voice_intent::is_destructive_request("open notepad").is_none());
    }
}
