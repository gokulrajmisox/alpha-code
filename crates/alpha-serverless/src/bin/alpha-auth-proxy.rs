//! Standalone deployable Auth Proxy binary (`alpha-auth-proxy`).
//!
//! Environment variables:
//! - `ALPHA_PROXY_BIND`: listen address (default `127.0.0.1:8787`)
//! - `ALPHA_PROXY_UPSTREAM`: upstream provider socket address (e.g. `127.0.0.1:8788`)
//! - `ALPHA_PROXY_SIGNING_KEY`: shared secret used to verify `X-ALPHA CODE-Tenant-Grant`
//! - `ALPHA_PROXY_VAULT_FILE`: durable mode-0600 full vault snapshot, also accepts
//!   legacy JSON `tenant_id -> { provider -> secret }` seeds and upgrades them.
//!   Use a private persistent directory, and never share a file between proxies.

use anyhow::{Context, Result};
use alpha_serverless::SecretString;
use alpha_serverless::auth_proxy::{AuthProxyServer, TenantGrantSigner, TenantSecretVault};
use std::net::SocketAddr;

#[tokio::main]
async fn main() -> Result<()> {
    let bind_addr: SocketAddr = alpha_env::var("ALPHA_PROXY_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8787".to_string())
        .parse()
        .context("invalid ALPHA_PROXY_BIND")?;
    let upstream_addr: SocketAddr = alpha_env::var("ALPHA_PROXY_UPSTREAM")
        .context("ALPHA_PROXY_UPSTREAM is required")?
        .parse()
        .context("invalid ALPHA_PROXY_UPSTREAM")?;
    let signing_key = SecretString::new(
        alpha_env::var("ALPHA_PROXY_SIGNING_KEY").context("ALPHA_PROXY_SIGNING_KEY is required")?,
    );

    let vault = match alpha_env::var("ALPHA_PROXY_VAULT_FILE") {
        Ok(path) => {
            TenantSecretVault::open(path).context("failed to open durable auth proxy vault")?
        }
        Err(_) => TenantSecretVault::new(),
    };

    let server = AuthProxyServer::start(
        bind_addr,
        upstream_addr,
        TenantGrantSigner::new(signing_key),
        vault,
    )
    .await?;
    eprintln!("alpha-auth-proxy listening on {}", server.addr());
    tokio::signal::ctrl_c().await?;
    Ok(())
}
