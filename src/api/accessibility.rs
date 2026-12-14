//! OS accessibility backend HTTP boundary (execution ladder rung 3).
//! Reports the same shared session the `computer` tool executes on;
//! a missing bus/permission is a refusal, not a fake ok.
use crate::addons::desktop::accessibility::AccessibilityPort;
use axum::{response::IntoResponse, Json};

/// GET /api/accessibility/status -> backend name + permission verdict.
pub async fn status() -> impl IntoResponse {
    let port = AccessibilityPort::shared();
    let body = tokio::task::spawn_blocking(move || port.status())
        .await
        .unwrap_or_else(|_| {
            serde_json::json!({
                "backend": serde_json::Value::Null,
                "permission": "unavailable",
                "guidanceKo": "접근성 상태 확인 작업이 중단되었습니다.",
            })
        });
    Json(body)
}
