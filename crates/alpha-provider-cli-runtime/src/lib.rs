//! Shared Native CLI Provider Runtimes for ALPHA CODE (TUI + `alpha serve` + Desktop).
//!
//! Zero duplication: reuses `alpha-cli-runtime` for discovery, shim resolution,
//! ACP catalog/text parsing, secret redaction, process-tree cleanup, and
//! baseline `FG-P001`–`FG-P008` permission enforcement.
#![deny(unsafe_code)]

pub mod acp_engine;
pub mod kiro;

pub use acp_engine::{AcpRuntimeConfig, GenericAcpCliProvider};
pub use kiro::KiroCliProvider;

pub const KILO_CONFIG: AcpRuntimeConfig = AcpRuntimeConfig {
    runtime_id: "kilo",
    display_name: "Kilo Code CLI",
    api_method: "kilo-acp",
    model_prefix: "kilo",
    auth_hint: "Run `kilo auth login` in your terminal",
};

pub const KIMI_CONFIG: AcpRuntimeConfig = AcpRuntimeConfig {
    runtime_id: "kimi",
    display_name: "Kimi Code CLI",
    api_method: "kimi-acp",
    model_prefix: "kimi",
    auth_hint: "Run `kimi login` in your terminal",
};

pub fn kilo_provider() -> GenericAcpCliProvider {
    GenericAcpCliProvider::new(KILO_CONFIG)
}

pub fn kimi_provider() -> GenericAcpCliProvider {
    GenericAcpCliProvider::new(KIMI_CONFIG)
}

pub fn kiro_provider() -> KiroCliProvider {
    KiroCliProvider::new()
}
