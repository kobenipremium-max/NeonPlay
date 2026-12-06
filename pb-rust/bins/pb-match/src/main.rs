use pb_match_core::load_match_data;
use pb_match_server::{Config, MatchServer};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;

fn env_str(k: &str, def: &str) -> String {
    std::env::var(k)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| def.to_string())
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cfg = match pb_config::load() {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("[pb-match] failed to load config: {e}");
            std::process::exit(1);
        }
    };

    let addr = env_str("PB_MATCH_ADDR", "127.0.0.1:8091");
    let secret = cfg.ticket_secret_raw.clone();
    if secret.is_empty() {
        tracing::warn!(
            "[pb-match] PB_TICKET_SECRET not set; using ephemeral secret (dev/test only)"
        );
    }

    let data = match load_match_data(&cfg.match_data_path) {
        Ok(d) => d,
        Err(e) => {
            tracing::error!(
                "[pb-match] failed to load matchData ({}): {e}",
                cfg.match_data_path.display()
            );
            std::process::exit(1);
        }
    };
    tracing::info!(
        "[pb-match] loaded matchData: {} maps, {} charaHp, {} itemStats",
        data.maps.len(),
        data.chara_hp.len(),
        data.item_stats.len()
    );

    let srv = MatchServer::new(Config {
        ticket_secret_raw: secret.clone(),
        web_origins: cfg.web_origins.clone(),
        trust_proxy: cfg.trust_proxy,
        udp_addr: cfg.match_udp_addr.clone(),
        public_ip: cfg.match_public_ip.clone(),
        stun_urls: cfg.stun_urls.clone(),
        data: Some(data),
        ..Default::default()
    });

    if let Ok(ac_url) = std::env::var("PB_AC_WEBHOOK_URL") {
        let ac_url = ac_url.trim().to_string();
        if !ac_url.is_empty() {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(3))
                .build()
                .expect("reqwest client");
            let sec_header = secret.clone();
            let url_clone = ac_url.clone();
            srv.set_ac_callback(Arc::new(move |player_id, room_key, slot, reason| {
                let client = client.clone();
                let url = url_clone.clone();
                let sec = sec_header.clone();
                let payload = serde_json::json!({
                    "playerId": player_id,
                    "roomKey": room_key,
                    "slot": slot,
                    "reason": reason,
                });
                tokio::spawn(async move {
                    let mut req = client.post(&url).json(&payload);
                    if !sec.is_empty() {
                        req = req.header("X-PB-Node", &sec);
                    }
                    if let Err(e) = req.send().await {
                        tracing::warn!("[pb-match] AC webhook error: {e}");
                    }
                });
            }));
            tracing::info!("[pb-match] AC webhook enabled -> {ac_url}");
        }
    }

    let listener = match TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("[pb-match] bind {addr} failed: {e}");
            std::process::exit(1);
        }
    };
    tracing::info!("[pb-match] listening on {addr}");

    let app = srv
        .clone()
        .router()
        .into_make_service_with_connect_info::<SocketAddr>();
    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        tracing::error!("[pb-match] serve error: {e}");
        srv.close().await;
        std::process::exit(1);
    }
    srv.close().await;
    tracing::info!("[pb-match] stopped");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
