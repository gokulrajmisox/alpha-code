//! Voice command intent classification across all 9 ALPHA CODE categories.
//!
//! Critical controls (`stop`, `cancel`, `pause`, `take control`, `repeat`,
//! speech-rate changes, microphone toggle) resolve deterministically on the
//! local machine with zero model latency. Open-ended requests route cleanly to
//! the existing ALPHA CORE `ExecutionManager` or `AlphaVisionRuntime`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceIntentCategory {
    DesktopNavigation,
    ScreenObservation,
    ComputerUseExecution,
    ProjectEngineering,
    AgentOrchestration,
    ProviderModelManagement,
    Conversation,
    SystemControl,
    CancellationInterruption,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoiceIntentResult {
    pub category: VoiceIntentCategory,
    pub action: String,
    pub cleaned_text: String,
    pub target_app: Option<String>,
    pub requested_agents: Vec<String>,
    pub model_hint: Option<String>,
    pub deterministic: bool,
    pub requires_confirmation: bool,
    pub speech_rate_delta: Option<f32>,
}

/// Strip a configured local wake phrase prefix if present (case-insensitive).
/// Returns `Some(remainder)` when matched, or `None` when the wake phrase did not lead.
pub fn strip_wake_phrase(text: &str, wake_phrase: &str) -> Option<String> {
    let phrase = wake_phrase.trim().to_ascii_lowercase();
    if phrase.is_empty() {
        return None;
    }
    let trimmed = text.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with(&phrase) {
        return None;
    }
    let after = trimmed[phrase.len()..].trim_start_matches(|c: char| c.is_whitespace() || c == ',' || c == ':' || c == '.');
    Some(after.trim().to_string())
}

/// Block transcription / voice dispatch when the foreground window matches a
/// password manager, credential entry screen, or banking/payment flow.
pub fn contains_password_or_secret_context(window_title: &str) -> bool {
    let l = window_title.to_ascii_lowercase();
    [
        "1password",
        "bitwarden",
        "keepass",
        "lastpass",
        "keychain",
        "password",
        "passphrase",
        "secret",
        "api key",
        "credential",
        "sign in",
        "login",
        "checkout",
        "credit card",
        "billing",
    ]
    .iter()
    .any(|pat| l.contains(pat))
}

fn detect_requested_agents(lower: &str) -> Vec<String> {
    let mut agents = Vec::new();
    for (kw, role) in [
        ("research agent", "researcher"),
        ("researcher", "researcher"),
        ("coding agent", "coder"),
        ("coder agent", "coder"),
        ("reviewer agent", "reviewer"),
        ("reviewer", "reviewer"),
        ("tester agent", "tester"),
        ("tester", "tester"),
        ("planner agent", "planner"),
        ("desktop agent", "desktop"),
        ("vision agent", "desktop"),
    ] {
        if lower.contains(kw) && !agents.iter().any(|a| a == role) {
            agents.push(role.to_string());
        }
    }
    agents
}

fn extract_after_prefix<'a>(trimmed: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    let lower = trimmed.to_ascii_lowercase();
    for p in prefixes {
        if lower.starts_with(p) {
            return Some(trimmed[p.len()..].trim().trim_end_matches('.'));
        }
    }
    None
}

pub fn classify_voice_intent(transcript: &str) -> VoiceIntentResult {
    let cleaned = transcript.trim().to_string();
    let lower = cleaned.to_ascii_lowercase();
    let bare = lower.trim_end_matches(['.', '!', '?']);

    // 1. Deterministic Cancellation & Interruption (highest priority)
    if matches!(
        bare,
        "stop"
            | "stop it"
            | "stop everything"
            | "stop what you're doing"
            | "stop what you are doing"
            | "cancel"
            | "cancel that"
            | "abort"
            | "halt"
            | "emergency stop"
            | "shut up"
            | "be quiet"
    ) || bare.starts_with("stop ") && (bare.contains("task") || bare.contains("running") || bare.contains("agent") || bare.contains("speaking") || bare.contains("listening"))
    {
        return VoiceIntentResult {
            category: VoiceIntentCategory::CancellationInterruption,
            action: "interrupt_all".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: true,
            requires_confirmation: false,
            speech_rate_delta: None,
        };
    }

    if matches!(bare, "pause" | "pause the current task" | "pause task" | "take control" | "hold on") {
        return VoiceIntentResult {
            category: VoiceIntentCategory::CancellationInterruption,
            action: "pause".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: true,
            requires_confirmation: false,
            speech_rate_delta: None,
        };
    }

    // 2. Deterministic System Controls
    if matches!(bare, "continue" | "resume" | "keep going") {
        return VoiceIntentResult {
            category: VoiceIntentCategory::SystemControl,
            action: "resume".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: true,
            requires_confirmation: false,
            speech_rate_delta: None,
        };
    }
    if matches!(bare, "repeat" | "repeat that" | "say that again" | "pardon") {
        return VoiceIntentResult {
            category: VoiceIntentCategory::SystemControl,
            action: "repeat_last".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: true,
            requires_confirmation: false,
            speech_rate_delta: None,
        };
    }
    if bare.contains("speak more slowly") || bare.contains("speak slower") || bare.contains("slow down") {
        return VoiceIntentResult {
            category: VoiceIntentCategory::SystemControl,
            action: "adjust_speech_rate".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: true,
            requires_confirmation: false,
            speech_rate_delta: Some(-0.2),
        };
    }
    if bare.contains("speak faster") || bare.contains("speed up") {
        return VoiceIntentResult {
            category: VoiceIntentCategory::SystemControl,
            action: "adjust_speech_rate".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: true,
            requires_confirmation: false,
            speech_rate_delta: Some(0.2),
        };
    }
    if matches!(bare, "mute" | "mute microphone" | "disable microphone" | "stop listening") {
        return VoiceIntentResult {
            category: VoiceIntentCategory::SystemControl,
            action: "mute_mic".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: true,
            requires_confirmation: false,
            speech_rate_delta: None,
        };
    }

    // 3. Provider / Model Management
    if let Some(rest) = extract_after_prefix(&cleaned, &["switch to my ", "switch to ", "use model ", "change model to "]) {
        let rest_l = rest.to_ascii_lowercase();
        if rest_l.contains("model")
            || rest_l.contains("hugging face")
            || rest_l.contains("huggingface")
            || rest_l.contains("ollama")
            || rest_l.contains("gemini")
            || rest_l.contains("claude")
            || rest_l.contains("openai")
            || rest_l.contains("gpt")
            || rest_l.contains("deepseek")
            || rest_l.contains("nararouter")
            || rest_l.contains("z.ai")
        {
            let hint = rest.to_string();
            return VoiceIntentResult {
                category: VoiceIntentCategory::ProviderModelManagement,
                action: "switch_model".to_string(),
                cleaned_text: cleaned,
                target_app: None,
                requested_agents: Vec::new(),
                model_hint: Some(hint),
                deterministic: false,
                requires_confirmation: false,
                speech_rate_delta: None,
            };
        }
    }

    // 4. Screen Observation (ALPHA VISION Guide mode — zero mouse/keyboard actions)
    if (lower.contains("screen") || lower.contains("display") || lower.contains("window"))
        && (lower.contains("explain")
            || lower.contains("what is")
            || lower.contains("what's")
            || lower.contains("describe")
            || lower.contains("look at")
            || lower.contains("see")
            || lower.contains("read"))
    {
        return VoiceIntentResult {
            category: VoiceIntentCategory::ScreenObservation,
            action: "vision_guide".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: false,
            requires_confirmation: false,
            speech_rate_delta: None,
        };
    }

    // 5. Desktop Navigation (open / switch to app)
    if let Some(app) = extract_after_prefix(&cleaned, &["open ", "launch ", "focus ", "go to "]) {
        let app_l = app.to_ascii_lowercase();
        let is_sensitive = ["delete", "rm ", "uninstall", "firewall", "regedit", "settings", "password"]
            .iter()
            .any(|k| app_l.contains(k));
        let target_app = app.to_string();
        return VoiceIntentResult {
            category: VoiceIntentCategory::DesktopNavigation,
            action: "open_app".to_string(),
            cleaned_text: cleaned,
            target_app: Some(target_app),
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: false,
            requires_confirmation: is_sensitive,
            speech_rate_delta: None,
        };
    }

    // 6. Computer-Use Execution (explicit GUI verbs)
    if lower.starts_with("click ")
        || lower.starts_with("scroll ")
        || lower.starts_with("type ")
        || lower.contains("navigate to ")
        || lower.contains("press ")
    {
        let sensitive = ["delete", "remove", "pay", "purchase", "send", "email", "submit", "install", "publish", "order"]
            .iter()
            .any(|k| lower.contains(k));
        return VoiceIntentResult {
            category: VoiceIntentCategory::ComputerUseExecution,
            action: "vision_act".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: false,
            requires_confirmation: sensitive,
            speech_rate_delta: None,
        };
    }

    // 7. Agent Orchestration
    let req_agents = detect_requested_agents(&lower);
    if !req_agents.is_empty()
        || lower.contains("each agent is doing")
        || lower.contains("agent status")
        || lower.contains("create an agent")
    {
        let action = if lower.contains("what is each agent") || lower.contains("agent status") || lower.contains("agents doing") {
            "summarize_agents"
        } else {
            "orchestrate_agents"
        };
        return VoiceIntentResult {
            category: VoiceIntentCategory::AgentOrchestration,
            action: action.to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: req_agents,
            model_hint: None,
            deterministic: false,
            requires_confirmation: false,
            speech_rate_delta: None,
        };
    }

    // 8. Project Engineering
    if [
        "run the tests",
        "run tests",
        "test suite",
        "fix the",
        "find the error",
        "typescript error",
        "compile error",
        "summarize the current project",
        "summarize this project",
        "refactor",
        "implement",
        "git status",
        "git diff",
        "review the changes",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
    {
        return VoiceIntentResult {
            category: VoiceIntentCategory::ProjectEngineering,
            action: "run_engineering_task".to_string(),
            cleaned_text: cleaned,
            target_app: None,
            requested_agents: Vec::new(),
            model_hint: None,
            deterministic: false,
            requires_confirmation: false,
            speech_rate_delta: None,
        };
    }

    // 9. Conversation fallback (routes through existing ExecutionManager)
    VoiceIntentResult {
        category: VoiceIntentCategory::Conversation,
        action: "chat".to_string(),
        cleaned_text: cleaned,
        target_app: None,
        requested_agents: Vec::new(),
        model_hint: None,
        deterministic: false,
        requires_confirmation: false,
        speech_rate_delta: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_nine_intent_categories_accurately() {
        let stop = classify_voice_intent("Stop what you're doing.");
        assert_eq!(stop.category, VoiceIntentCategory::CancellationInterruption);
        assert_eq!(stop.action, "interrupt_all");
        assert!(stop.deterministic);

        let pause = classify_voice_intent("Pause the current task");
        assert_eq!(pause.category, VoiceIntentCategory::CancellationInterruption);
        assert_eq!(pause.action, "pause");

        let slower = classify_voice_intent("Speak more slowly");
        assert_eq!(slower.category, VoiceIntentCategory::SystemControl);
        assert_eq!(slower.speech_rate_delta, Some(-0.2));

        let repeat = classify_voice_intent("Repeat that");
        assert_eq!(repeat.category, VoiceIntentCategory::SystemControl);
        assert_eq!(repeat.action, "repeat_last");

        let nav = classify_voice_intent("Open VS Code");
        assert_eq!(nav.category, VoiceIntentCategory::DesktopNavigation);
        assert_eq!(nav.target_app.as_deref(), Some("VS Code"));

        let obs = classify_voice_intent("Explain what is happening on my screen");
        assert_eq!(obs.category, VoiceIntentCategory::ScreenObservation);
        assert_eq!(obs.action, "vision_guide");

        let cu_safe = classify_voice_intent("Scroll down");
        assert_eq!(cu_safe.category, VoiceIntentCategory::ComputerUseExecution);
        assert!(!cu_safe.requires_confirmation);

        let cu_danger = classify_voice_intent("Click Delete account");
        assert_eq!(cu_danger.category, VoiceIntentCategory::ComputerUseExecution);
        assert!(cu_danger.requires_confirmation);

        let agents = classify_voice_intent("Create a research agent and a coding agent and ask the reviewer agent to inspect");
        assert_eq!(agents.category, VoiceIntentCategory::AgentOrchestration);
        assert_eq!(agents.requested_agents, vec!["researcher", "coder", "reviewer"]);

        let model = classify_voice_intent("Switch to my Hugging Face vision model");
        assert_eq!(model.category, VoiceIntentCategory::ProviderModelManagement);
        assert!(model.model_hint.is_some());

        let eng = classify_voice_intent("Fix the TypeScript errors in this project");
        assert_eq!(eng.category, VoiceIntentCategory::ProjectEngineering);

        let chat = classify_voice_intent("Tell me a brief explanation of Rust ownership");
        assert_eq!(chat.category, VoiceIntentCategory::Conversation);
    }

    #[test]
    fn wake_phrase_strips_locally_and_secret_windows_block() {
        assert_eq!(
            strip_wake_phrase("Hey Alpha, run the tests", "hey alpha").as_deref(),
            Some("run the tests")
        );
        assert_eq!(strip_wake_phrase("open notepad", "hey alpha"), None);
        assert!(contains_password_or_secret_context("1Password — Vault"));
        assert!(contains_password_or_secret_context("Checkout — Payment"));
        assert!(!contains_password_or_secret_context("Visual Studio Code — main.rs"));
    }
}
