//! Standalone blind-mailbox relay server (blueprint §2.10 / §8 limit 2).
//!
//! Deploy this on a public host behind HTTPS. It stores only ciphertext
//! envelopes and token hashes, bounded and expiring, in a SQLite file so
//! pairings and undelivered mail survive restarts. The desktop gateway
//! is never exposed: both desktop and phone connect outbound to this
//! relay. Inference and credentials never move here.
//!
//! Usage: DOMINION_RELAY_BIND=0.0.0.0:8443 \
//!        DOMINION_RELAY_DB=/var/lib/dominion/relay.sqlite3 dominion-relay
//! (terminate TLS in front of it; clients refuse non-HTTPS relay URLs
//! except loopback for local testing. DOMINION_RELAY_DB defaults to
//! ./dominion-relay.sqlite3; set it to :memory: for a throwaway relay.)

#[path = "../addons/operations/relay_wire.rs"]
#[allow(dead_code)] // client half is used by the desktop/phone, not the server
mod relay_wire;

#[tokio::main]
async fn main() {
    let bind = std::env::var("DOMINION_RELAY_BIND").unwrap_or_else(|_| "127.0.0.1:4318".into());
    let db_path =
        std::env::var("DOMINION_RELAY_DB").unwrap_or_else(|_| "dominion-relay.sqlite3".into());
    let state = if db_path == ":memory:" {
        relay_wire::RelayServerState::new()
    } else {
        relay_wire::RelayServerState::open(&db_path)
            .unwrap_or_else(|error| panic!("중계 저장소 열기 실패({db_path}): {error}"))
    };
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .unwrap_or_else(|error| panic!("중계 서버 바인딩 실패({bind}): {error}"));
    println!("dominion-relay listening on {bind} (ciphertext mailbox only, db={db_path})");
    let router = relay_wire::relay_server_router(state);
    axum::serve(listener, router)
        .await
        .expect("중계 서버 실행 실패");
}
