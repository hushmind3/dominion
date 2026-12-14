//! Standalone blind-mailbox relay server (blueprint §2.10 / §8 limit 2).
//!
//! Deploy this on a public host behind HTTPS. It stores only ciphertext
//! envelopes and token hashes, in memory, bounded and expiring. The
//! desktop gateway is never exposed: both desktop and phone connect
//! outbound to this relay. Inference and credentials never move here.
//!
//! Usage: DOMINION_RELAY_BIND=0.0.0.0:8443 dominion-relay
//! (terminate TLS in front of it; clients refuse non-HTTPS relay URLs
//! except loopback for local testing.)

#[path = "../addons/operations/relay_wire.rs"]
#[allow(dead_code)] // client half is used by the desktop/phone, not the server
mod relay_wire;

#[tokio::main]
async fn main() {
    let bind = std::env::var("DOMINION_RELAY_BIND").unwrap_or_else(|_| "127.0.0.1:4318".into());
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .unwrap_or_else(|error| panic!("중계 서버 바인딩 실패({bind}): {error}"));
    println!("dominion-relay listening on {bind} (ciphertext mailbox only)");
    let router = relay_wire::relay_server_router(relay_wire::RelayServerState::new());
    axum::serve(listener, router)
        .await
        .expect("중계 서버 실행 실패");
}
