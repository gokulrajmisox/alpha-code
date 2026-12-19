use crate::provider_catalog;

pub const ALPHA_API_KEY_ENV: &str = "ALPHA_API_KEY";
pub const ALPHA_API_BASE_ENV: &str = "ALPHA_API_BASE";
pub const ALPHA_ACCOUNT_ID_ENV: &str = "ALPHA_ACCOUNT_ID";
pub const ALPHA_ACCOUNT_EMAIL_ENV: &str = "ALPHA_ACCOUNT_EMAIL";
pub const ALPHA_TIER_ENV: &str = "ALPHA_TIER";
pub const ALPHA_ENV_FILE: &str = "alpha-subscription.env";
pub const ALPHA_CACHE_NAMESPACE: &str = "alpha-subscription";
pub const ALPHA_SUBSCRIPTION_ACTIVE_ENV: &str = "ALPHA_SUBSCRIPTION_ACTIVE";
pub const DEFAULT_ALPHA_API_BASE: &str = "https://api.alpha.sh/v1";
pub const ALPHA_PRICING_URL: &str = "https://alpha-code.dev/pricing";
pub const ALPHA_ACCOUNT_URL: &str = "https://alpha-code.dev/account";

/// Opening sentences of the ALPHA CODE Cloud account failures. The cloud CLI prints
/// them and the TUI recognizes them to show onboarding steps instead of a
/// generic failure, so keep each one a stable prefix of its full message.
pub const CLOUD_ACCOUNT_REQUIRED: &str = "ALPHA CODE Cloud needs a ALPHA CODE account.";
pub const CLOUD_SIGN_IN_EXPIRED: &str = "Your ALPHA CODE sign-in expired.";
pub const CLOUD_NOT_ENTITLED: &str = "ALPHA CODE Cloud requires an active paid ALPHA CODE subscription.";

/// Signed out: how to get an account from a shell.
pub fn cloud_account_required_message() -> String {
    format!(
        "{CLOUD_ACCOUNT_REQUIRED} Run `alpha account login` to sign in or create one. A paid plan includes your ALPHA CODE Cloud machine: {ALPHA_PRICING_URL}"
    )
}

/// The saved account key was rejected.
pub fn cloud_sign_in_expired_message() -> String {
    format!("{CLOUD_SIGN_IN_EXPIRED} Run `alpha account login` again.")
}

/// Signed in, but the plan does not include the managed machine.
pub fn cloud_not_entitled_message() -> String {
    format!(
        "{CLOUD_NOT_ENTITLED} See plans at {ALPHA_PRICING_URL} or change yours with `alpha account manage`."
    )
}
/// User-facing runtime identity. Keep "Subscription" in the name so picker,
/// header, status, and diagnostics never resemble a generic model host.
pub const ALPHA_PROVIDER_DISPLAY_NAME: &str = "ALPHA CODE Subscription";
pub const ALPHA_ROUTE_API_METHOD: &str = "alpha-subscription";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AlphaTier {
    Plus,
    Pro,
    Max,
    Ultra,
    Flagship,
}

impl AlphaTier {
    pub const ALL: &'static [AlphaTier] = &[
        AlphaTier::Plus,
        AlphaTier::Pro,
        AlphaTier::Max,
        AlphaTier::Ultra,
        AlphaTier::Flagship,
    ];

    pub fn retail_price_usd(self) -> u32 {
        match self {
            Self::Plus => 10,
            Self::Pro => 20,
            Self::Max => 100,
            Self::Ultra => 200,
            Self::Flagship => 1000,
        }
    }

    pub fn usable_budget_usd(self) -> f64 {
        f64::from(self.retail_price_usd()) * 4.0
    }

    /// Provider-price inference included with the monthly plan. Every
    /// subscription dollar buys four dollars of inference. Usage after this
    /// allowance is billed at provider API price.
    pub fn included_inference_usd(self) -> f64 {
        self.usable_budget_usd()
    }

    pub fn overage_api_price_multiplier(self) -> f64 {
        1.0
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Plus => "Plus",
            Self::Pro => "Pro",
            Self::Max => "Max",
            Self::Ultra => "Ultra",
            Self::Flagship => "Solo",
        }
    }

    /// Stable machine identifier used for wire values and local persistence.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plus => "plus",
            Self::Pro => "pro",
            Self::Max => "max",
            Self::Ultra => "ultra",
            Self::Flagship => "flagship",
        }
    }

    /// Parse a tier from a wire/persisted value (case-insensitive).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "plus" => Some(Self::Plus),
            "pro" => Some(Self::Pro),
            "max" => Some(Self::Max),
            "ultra" => Some(Self::Ultra),
            "flagship" | "solo" => Some(Self::Flagship),
            _ => None,
        }
    }

    /// Whether an account on this tier may use a model gated at `required`.
    pub fn allows(self, required: AlphaTier) -> bool {
        self >= required
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamRoutingPolicy {
    /// Routing is decided server-side by the alpha router (model -> provider +
    /// org key). The client does not pick upstreams; this is the only policy for
    /// the managed subscription.
    ServerManaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CuratedModel {
    pub id: &'static str,
    pub display_name: &'static str,
    pub aliases: &'static [&'static str],
    pub default_enabled: bool,
    pub routing_policy: UpstreamRoutingPolicy,
    /// Minimum subscription tier that may use this model.
    pub min_tier: AlphaTier,
    pub note: &'static str,
}

pub const CURATED_MODELS: &[CuratedModel] = &[
    // Preserve existing selections while also accepting exact deployed router IDs.
    CuratedModel {
        id: "claude-opus-5-5",
        display_name: "Claude Opus 5.5",
        aliases: &["claude-opus-5-5", "opus-5-5", "opus 5.5", "claude opus 5.5"],
        default_enabled: true,
        routing_policy: UpstreamRoutingPolicy::ServerManaged,
        min_tier: AlphaTier::Plus,
        note: "Frontier model; routed server-side to Anthropic by the alpha router.",
    },
    CuratedModel {
        id: "claude-sonnet-5-5",
        display_name: "Claude Sonnet 5.5",
        aliases: &[
            "claude-sonnet-5-5",
            "sonnet-5-5",
            "sonnet 5.5",
            "claude sonnet 5.5",
        ],
        default_enabled: false,
        routing_policy: UpstreamRoutingPolicy::ServerManaged,
        min_tier: AlphaTier::Plus,
        note: "Balanced frontier model; routed server-side to Anthropic by the alpha router.",
    },
    CuratedModel {
        id: "claude-haiku-5-5",
        display_name: "Claude Haiku 5.5",
        aliases: &[
            "claude-haiku-5-5",
            "haiku-5-5",
            "haiku 5.5",
            "claude haiku 5.5",
        ],
        default_enabled: false,
        routing_policy: UpstreamRoutingPolicy::ServerManaged,
        min_tier: AlphaTier::Plus,
        note: "Fast, low-cost model; routed server-side to Anthropic by the alpha router.",
    },
    CuratedModel {
        id: "gpt-6.1-sol",
        display_name: "GPT-6.1 Sol",
        aliases: &["gpt-6.1-sol", "gpt 6.1 sol", "sol"],
        default_enabled: false,
        routing_policy: UpstreamRoutingPolicy::ServerManaged,
        min_tier: AlphaTier::Plus,
        note: "Frontier model; routed server-side to OpenAI by the alpha router.",
    },
    CuratedModel {
        id: "claude-sonnet-4-6",
        display_name: "Claude Sonnet 4.6",
        aliases: &[
            "claude-sonnet-4-6",
            "sonnet-4-6",
            "sonnet 4.6",
            "claude sonnet 4.6",
        ],
        default_enabled: false,
        routing_policy: UpstreamRoutingPolicy::ServerManaged,
        min_tier: AlphaTier::Plus,
        note: "Deployed managed model; routed server-side to Anthropic by the alpha router.",
    },
];

pub fn curated_models() -> &'static [CuratedModel] {
    CURATED_MODELS
}

/// Default subscription model: the newest flagship in the curated catalog,
/// ranked by the same policy as every other provider's post-login selection.
/// Every curated entry is served by the alpha router, so adding a newer
/// flagship to [`CURATED_MODELS`] moves the default without editing flags.
/// `default_enabled` remains the fallback when nothing ranks.
pub fn default_model() -> &'static CuratedModel {
    static DEFAULT: std::sync::OnceLock<&'static CuratedModel> = std::sync::OnceLock::new();
    DEFAULT.get_or_init(|| {
        let ids: Vec<&str> = CURATED_MODELS.iter().map(|model| model.id).collect();
        crate::auth::lifecycle::ranked_flagship_for_provider("claude", &ids)
            .and_then(|best| CURATED_MODELS.iter().find(|model| model.id == best))
            .or_else(|| CURATED_MODELS.iter().find(|model| model.default_enabled))
            .unwrap_or(&CURATED_MODELS[0])
    })
}

/// Normalize a model id for curated-catalog matching: strips any `@provider`
/// routing suffix, the `[1m]` long-context suffix, and lowercases.
fn normalize_model_key(model: &str) -> String {
    let base = model.trim().split('@').next().unwrap_or("").trim();
    alpha_provider_core::model_id::canonical(base)
}

pub fn find_curated_model(model: &str) -> Option<&'static CuratedModel> {
    let normalized = normalize_model_key(model);
    CURATED_MODELS.iter().find(|candidate| {
        candidate.id.eq_ignore_ascii_case(&normalized)
            || candidate
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(&normalized))
    })
}

pub fn canonical_model_id(model: &str) -> Option<&'static str> {
    find_curated_model(model).map(|model| model.id)
}

pub fn is_curated_model(model: &str) -> bool {
    canonical_model_id(model).is_some()
}

/// Legacy tier metadata retained for compatibility with account servers that
/// still return tier-shaped responses. Metered hosted billing does not use it
/// for client-side model gates.
pub fn effective_tier() -> AlphaTier {
    cached_tier().unwrap_or(AlphaTier::Plus)
}

/// The last tier reported by the backend, if any was persisted.
pub fn cached_tier() -> Option<AlphaTier> {
    provider_catalog::load_env_value_from_env_or_config(ALPHA_TIER_ENV, ALPHA_ENV_FILE)
        .as_deref()
        .and_then(AlphaTier::parse)
}

/// Persist the last-known tier reported by the backend (`None` clears it).
pub fn store_cached_tier(tier: Option<AlphaTier>) -> anyhow::Result<()> {
    provider_catalog::save_env_value_to_env_file(
        ALPHA_TIER_ENV,
        ALPHA_ENV_FILE,
        tier.map(AlphaTier::as_str),
    )
}

/// Whether `model` is in the hosted catalog. Spending limits and model policy
/// are enforced by the router, never by stale client-side subscription tiers.
/// Non-curated models return `false`.
pub fn is_model_allowed_for_current_tier(model: &str) -> bool {
    is_curated_model(model)
}

pub fn routing_policy_detail(model: &CuratedModel) -> String {
    match model.routing_policy {
        UpstreamRoutingPolicy::ServerManaged => {
            "ALPHA CODE hosted routing · managed server-side".to_string()
        }
    }
}

pub fn configured_api_key() -> Option<String> {
    provider_catalog::load_env_value_from_env_or_config(ALPHA_API_KEY_ENV, ALPHA_ENV_FILE)
}

pub fn configured_api_base() -> Option<String> {
    provider_catalog::load_env_value_from_env_or_config(ALPHA_API_BASE_ENV, ALPHA_ENV_FILE)
}

pub fn has_credentials() -> bool {
    configured_api_key().is_some()
}

/// Persist an account API key and its non-secret account metadata in alpha's
/// owner-only hosted-account file.
pub fn persist_account_credentials(
    api_key: &str,
    account_id: Option<&str>,
    email: Option<&str>,
    tier: Option<&str>,
) -> anyhow::Result<()> {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        anyhow::bail!("refusing to persist an empty alpha account API key");
    }

    provider_catalog::save_named_api_key(ALPHA_ENV_FILE, ALPHA_API_KEY_ENV, api_key)?;
    for (key, value) in [
        (ALPHA_ACCOUNT_ID_ENV, nonempty(account_id)),
        (ALPHA_ACCOUNT_EMAIL_ENV, nonempty(email)),
        (ALPHA_TIER_ENV, nonempty(tier)),
    ] {
        provider_catalog::save_env_value_to_env_file(key, ALPHA_ENV_FILE, value)?;
    }
    ensure_account_credential_permissions()
}

/// Remove the local account credential and cached account identity/tier. The
/// configured API base is intentionally retained because it is endpoint
/// configuration, not an authorization credential.
pub fn clear_account_credentials() -> anyhow::Result<()> {
    for key in [
        ALPHA_API_KEY_ENV,
        ALPHA_ACCOUNT_ID_ENV,
        ALPHA_ACCOUNT_EMAIL_ENV,
        ALPHA_TIER_ENV,
    ] {
        provider_catalog::save_env_value_to_env_file(key, ALPHA_ENV_FILE, None)?;
    }
    clear_runtime_env();
    ensure_account_credential_permissions()
}

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

pub fn account_credential_path() -> anyhow::Result<std::path::PathBuf> {
    Ok(crate::storage::app_config_dir()?.join(ALPHA_ENV_FILE))
}

/// Re-harden and verify the hosted account file after every credential mutation.
/// This is deliberately an explicit postcondition even though the shared secret
/// writer also applies owner-only permissions.
pub fn ensure_account_credential_permissions() -> anyhow::Result<()> {
    let path = account_credential_path()?;
    if !path.exists() {
        return Ok(());
    }
    crate::storage::harden_secret_file_permissions(&path);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path)?.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            anyhow::bail!(
                "alpha account credential file has unsafe permissions {:03o}; expected owner-only access",
                mode
            );
        }
    }
    Ok(())
}

pub fn has_router_base() -> bool {
    configured_api_base().is_some()
}

pub fn is_runtime_mode_enabled() -> bool {
    alpha_env::var(ALPHA_SUBSCRIPTION_ACTIVE_ENV)
        .ok()
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes"
            )
        })
        .unwrap_or(false)
}

pub fn apply_runtime_env() {
    crate::env::set_var(ALPHA_SUBSCRIPTION_ACTIVE_ENV, "1");
    crate::env::set_var(
        "ALPHA_OPENROUTER_API_BASE",
        configured_api_base().unwrap_or_else(|| DEFAULT_ALPHA_API_BASE.to_string()),
    );
    crate::env::set_var("ALPHA_OPENROUTER_API_KEY_NAME", ALPHA_API_KEY_ENV);
    crate::env::set_var("ALPHA_OPENROUTER_ENV_FILE", ALPHA_ENV_FILE);
    crate::env::set_var("ALPHA_OPENROUTER_CACHE_NAMESPACE", ALPHA_CACHE_NAMESPACE);
    crate::env::set_var("ALPHA_OPENROUTER_PROVIDER_FEATURES", "0");
    crate::env::set_var("ALPHA_OPENROUTER_TRANSPORT_STATE", "alpha-subscription");
    crate::env::remove_var("ALPHA_OPENROUTER_ALLOW_NO_AUTH");
    crate::env::remove_var("ALPHA_OPENROUTER_PROVIDER");
    crate::env::remove_var("ALPHA_OPENROUTER_NO_FALLBACK");
}

pub fn clear_runtime_env() {
    crate::env::remove_var(ALPHA_SUBSCRIPTION_ACTIVE_ENV);
    crate::env::remove_var("ALPHA_OPENROUTER_API_BASE");
    crate::env::remove_var("ALPHA_OPENROUTER_API_KEY_NAME");
    crate::env::remove_var("ALPHA_OPENROUTER_ENV_FILE");
    crate::env::remove_var("ALPHA_OPENROUTER_CACHE_NAMESPACE");
    crate::env::remove_var("ALPHA_OPENROUTER_PROVIDER_FEATURES");
    crate::env::remove_var("ALPHA_OPENROUTER_TRANSPORT_STATE");
    crate::env::remove_var("ALPHA_OPENROUTER_ALLOW_NO_AUTH");
    crate::env::remove_var("ALPHA_OPENROUTER_PROVIDER");
    crate::env::remove_var("ALPHA_OPENROUTER_NO_FALLBACK");
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPECTED_PLUS_MODELS: &[&str] = &[
        "claude-opus-5-5",
        "claude-sonnet-5-5",
        "claude-haiku-5-5",
        "gpt-6.1-sol",
        "claude-sonnet-4-6",
    ];

    #[test]
    fn curated_model_aliases_resolve_to_canonical_ids() {
        assert_eq!(canonical_model_id("opus 5.5"), Some("claude-opus-5-5"));
        assert_eq!(
            canonical_model_id("Claude Opus 5.5"),
            Some("claude-opus-5-5")
        );
        assert_eq!(
            canonical_model_id("Claude Sonnet 5.5"),
            Some("claude-sonnet-5-5")
        );
        assert_eq!(canonical_model_id("sonnet 5.5"), Some("claude-sonnet-5-5"));
        assert_eq!(canonical_model_id("haiku-5-5"), Some("claude-haiku-5-5"));
        assert_eq!(
            canonical_model_id("Claude Haiku 5.5"),
            Some("claude-haiku-5-5")
        );
        assert_eq!(canonical_model_id("sol"), Some("gpt-6.1-sol"));
        assert_eq!(canonical_model_id("GPT 6.1 Sol"), Some("gpt-6.1-sol"));
        assert_eq!(canonical_model_id("unknown-model"), None);
    }

    #[test]
    fn deployed_sonnet_id_is_preserved_for_managed_selection() {
        for selection in [
            "claude-sonnet-4-6",
            "sonnet 4.6",
            "Claude Sonnet 4.6",
            "claude-sonnet-4-6@anthropic",
            "claude-sonnet-4-6[1m]",
        ] {
            assert_eq!(canonical_model_id(selection), Some("claude-sonnet-4-6"));
            assert!(is_model_allowed_for_current_tier(selection));
        }
        let model = find_curated_model("claude-sonnet-4-6").unwrap();
        assert_eq!(model.routing_policy, UpstreamRoutingPolicy::ServerManaged);
        assert_eq!(model.min_tier, AlphaTier::Plus);
        let route = crate::provider::ModelRoute {
            model: model.id.to_string(),
            provider: ALPHA_PROVIDER_DISPLAY_NAME.to_string(),
            api_method: ALPHA_ROUTE_API_METHOD.to_string(),
            available: true,
            detail: routing_policy_detail(model),
            usage: None,
            cheapness: None,
        };
        let selection = alpha_provider_core::RouteSelection::from_model_route(&route);
        assert_eq!(selection.routed_model_spec(), "claude-sonnet-4-6");
        assert_eq!(
            selection.runtime_key,
            alpha_provider_core::RuntimeKey::AlphaSubscription
        );
    }

    #[test]
    fn retired_models_and_unsupported_generations_are_not_curated() {
        for model in [
            "claude-opus-4-8",
            "opus 4.8",
            "claude-opus-5",
            "claude-fable-5",
            "gpt-5.4",
            "gpt-5.5",
            "gpt-5.6-sol",
            "gpt-6-sol",
            "gpt-6-astra",
            "gpt-6-luna",
            "gpt-6.1-sol-pro",
            "qwen3-coder-next",
            "devstral-2-123b",
            "deepseek-v3.2",
            "nova-2-lite",
            "minimax-m2.5",
            "mistral-large-3",
            "kimi-k2.5",
            "kimi-k2-thinking",
            "nemotron-nano-3-30b",
            "gpt-oss-120b",
            "gpt-oss-20b",
            "qwen3-next-80b",
            "glm-5",
            "glm-4.7-flash",
        ] {
            assert_eq!(canonical_model_id(model), None, "{model}");
            assert_eq!(
                canonical_model_id(&format!("{model}@openai")),
                None,
                "{model}"
            );
            assert!(!is_model_allowed_for_current_tier(model), "{model}");
        }
    }

    #[test]
    fn curated_model_lookup_ignores_provider_pin_suffix() {
        assert_eq!(
            canonical_model_id("claude-opus-5-5@anthropic"),
            Some("claude-opus-5-5")
        );
        assert_eq!(
            canonical_model_id("gpt-6.1-sol@openai"),
            Some("gpt-6.1-sol")
        );
    }

    #[test]
    fn default_model_is_newest_curated_flagship() {
        let ids: Vec<&str> = CURATED_MODELS.iter().map(|model| model.id).collect();
        let expected = crate::auth::lifecycle::ranked_flagship_for_provider("claude", &ids)
            .expect("curated catalog has a ranked Claude flagship");
        assert_eq!(default_model().id, expected);
        assert_eq!(default_model().id, "claude-opus-5-5");
    }

    #[test]
    fn curated_catalog_has_exact_hosted_set_without_legacy_model_gates() {
        assert_eq!(
            CURATED_MODELS
                .iter()
                .filter(|model| model.min_tier == AlphaTier::Plus)
                .map(|model| model.id)
                .collect::<Vec<_>>(),
            EXPECTED_PLUS_MODELS
        );
        assert_eq!(
            CURATED_MODELS
                .iter()
                .filter(|model| model.min_tier == AlphaTier::Ultra)
                .map(|model| model.id)
                .collect::<Vec<_>>(),
            Vec::<&str>::new()
        );
        assert!(
            CURATED_MODELS
                .iter()
                .all(|model| model.min_tier != AlphaTier::Flagship)
        );
        assert_eq!(CURATED_MODELS.len(), 5);
        assert!(find_curated_model("magistral-small-1.2").is_none());
        assert!(find_curated_model("gemma-3-27b").is_none());
        assert!(find_curated_model("llama-4-maverick").is_none());
        assert!(find_curated_model("llama-4-scout").is_none());
        assert!(find_curated_model("nemotron-super-3-120b").is_none());
    }

    #[test]
    fn tier_pricing_matches_launched_plans() {
        let expected = [
            (AlphaTier::Plus, "plus", "Plus", 10, 40.00),
            (AlphaTier::Pro, "pro", "Pro", 20, 80.00),
            (AlphaTier::Max, "max", "Max", 100, 400.00),
            (AlphaTier::Ultra, "ultra", "Ultra", 200, 800.00),
            (AlphaTier::Flagship, "flagship", "Solo", 1000, 4000.00),
        ];

        assert_eq!(AlphaTier::ALL, expected.map(|(tier, ..)| tier));
        for (tier, id, display_name, retail_price, usable_budget) in expected {
            assert_eq!(tier.as_str(), id);
            assert_eq!(tier.display_name(), display_name);
            assert_eq!(tier.retail_price_usd(), retail_price);
            assert_eq!(tier.usable_budget_usd(), usable_budget);
            assert_eq!(tier.included_inference_usd(), usable_budget);
            assert_eq!(tier.overage_api_price_multiplier(), 1.0);
        }
    }

    #[test]
    fn tier_parse_round_trips() {
        for tier in AlphaTier::ALL {
            assert_eq!(AlphaTier::parse(tier.as_str()), Some(*tier));
        }
        assert_eq!(AlphaTier::parse("PLUS"), Some(AlphaTier::Plus));
        assert_eq!(AlphaTier::parse(" Pro "), Some(AlphaTier::Pro));
        assert_eq!(AlphaTier::parse("MAX"), Some(AlphaTier::Max));
        assert_eq!(AlphaTier::parse(" ultra "), Some(AlphaTier::Ultra));
        assert_eq!(AlphaTier::parse(" Flagship "), Some(AlphaTier::Flagship));
        assert_eq!(AlphaTier::parse(" Solo "), Some(AlphaTier::Flagship));
        assert_eq!(AlphaTier::parse("starter"), None);
    }

    #[test]
    fn tier_gating_follows_catalog_order() {
        for (account_index, account_tier) in AlphaTier::ALL.iter().copied().enumerate() {
            for (required_index, required_tier) in AlphaTier::ALL.iter().copied().enumerate() {
                assert_eq!(
                    account_tier.allows(required_tier),
                    account_index >= required_index,
                    "{} gating {}",
                    account_tier.display_name(),
                    required_tier.display_name()
                );
            }
        }
    }

    #[test]
    fn every_hosted_model_is_available_from_the_base_subscription() {
        for model in CURATED_MODELS {
            assert_eq!(model.min_tier, AlphaTier::Plus, "{}", model.id);
        }

        for tier in AlphaTier::ALL {
            for model in EXPECTED_PLUS_MODELS {
                assert!(tier.allows(find_curated_model(model).unwrap().min_tier));
            }
        }
    }

    #[test]
    fn hosted_catalog_access_does_not_depend_on_legacy_cached_tier() {
        let _guard = crate::storage::lock_test_env();
        crate::env::remove_var(ALPHA_TIER_ENV);
        let temp = tempfile::tempdir().expect("temp home");
        crate::env::set_var("ALPHA_HOME", temp.path().to_string_lossy().to_string());

        assert_eq!(cached_tier(), None);
        assert_eq!(effective_tier(), AlphaTier::Plus);
        for model in EXPECTED_PLUS_MODELS {
            assert!(is_model_allowed_for_current_tier(model));
        }
        assert!(is_model_allowed_for_current_tier("claude-opus-5-5"));

        crate::env::set_var(ALPHA_TIER_ENV, "mystery");
        assert_eq!(cached_tier(), None);
        assert_eq!(effective_tier(), AlphaTier::Plus);

        for tier in [AlphaTier::Pro, AlphaTier::Max] {
            crate::env::set_var(ALPHA_TIER_ENV, tier.as_str());
            assert_eq!(effective_tier(), tier);
            for model in EXPECTED_PLUS_MODELS {
                assert!(is_model_allowed_for_current_tier(model));
            }
            assert!(is_model_allowed_for_current_tier("claude-haiku-5-5"));
        }

        crate::env::set_var(ALPHA_TIER_ENV, AlphaTier::Ultra.as_str());
        assert_eq!(effective_tier(), AlphaTier::Ultra);
        assert!(!is_model_allowed_for_current_tier("not-a-hosted-model"));
        store_cached_tier(Some(AlphaTier::Flagship)).expect("persist tier");
        assert_eq!(cached_tier(), Some(AlphaTier::Flagship));
        assert!(is_model_allowed_for_current_tier("claude-sonnet-5-5"));
        assert!(!is_model_allowed_for_current_tier("gpt-5.6-sol"));

        store_cached_tier(None).expect("clear tier");
        assert_eq!(cached_tier(), None);

        crate::env::remove_var("ALPHA_HOME");
        crate::env::remove_var(ALPHA_TIER_ENV);
    }

    #[test]
    fn runtime_mode_flag_tracks_subscription_activation() {
        let _guard = crate::storage::lock_test_env();
        clear_runtime_env();
        assert!(!is_runtime_mode_enabled());

        apply_runtime_env();
        assert!(is_runtime_mode_enabled());

        clear_runtime_env();
        assert!(!is_runtime_mode_enabled());
    }
}
