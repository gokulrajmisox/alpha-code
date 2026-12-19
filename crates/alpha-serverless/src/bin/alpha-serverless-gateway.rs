//! Standalone deployable Serverless Gateway binary (`alpha-serverless-gateway`).
//!
//! Environment variables:
//! - `ALPHA_GATEWAY_BIND`: listen address (default `0.0.0.0:8080`)
//! - `ALPHA_GATEWAY_STORAGE_ROOT`: directory for per-tenant isolated stores (default `/var/lib/alpha-serverless`)
//! - `ALPHA_AUTH_PROXY_URL`: URL of the out-of-process `alpha-auth-proxy` (default `http://127.0.0.1:8787`)
//! - `ALPHA_PROXY_SIGNING_KEY`: shared secret used to verify `X-ALPHA CODE-Tenant-Grant`

use anyhow::{Context, Result};
use alpha_serverless::SecretString;
use alpha_serverless::auth_proxy::TenantGrantSigner;
use alpha_serverless::gateway::ServerlessGateway;
use std::net::SocketAddr;
use std::path::PathBuf;

#[tokio::main]
async fn main() -> Result<()> {
    let bind_addr: SocketAddr = alpha_env::var("ALPHA_GATEWAY_BIND")
        .unwrap_or_else(|_| "0.0.0.0:8080".to_string())
        .parse()
        .context("invalid ALPHA_GATEWAY_BIND")?;
    let storage_root = PathBuf::from(
        alpha_env::var("ALPHA_GATEWAY_STORAGE_ROOT")
            .unwrap_or_else(|_| "/var/lib/alpha-serverless".to_string()),
    );
    let proxy_endpoint = alpha_env::var("ALPHA_AUTH_PROXY_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8787".to_string());
    let signing_key = SecretString::new(
        alpha_env::var("ALPHA_PROXY_SIGNING_KEY").context("ALPHA_PROXY_SIGNING_KEY is required")?,
    );

    let gw = ServerlessGateway::start(
        bind_addr,
        storage_root,
        proxy_endpoint,
        TenantGrantSigner::new(signing_key),
    )
    .await?;
    eprintln!("alpha-serverless-gateway listening on {}", gw.addr());
    tokio::signal::ctrl_c().await?;
    Ok(())
}
