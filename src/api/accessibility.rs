//! OS accessibility backend HTTP boundary (execution ladder rung 3).
//! Assembles `platform_backend()` at exactly one point and reports its
//! honest status; a missing bus/permission is a refusal, not a fake ok.
use axum::{response::IntoResponse, Json};
use dominion_accessibility::{platform_backend, AccessibilityBackend, PermissionStatus};
use serde_json::{json, Value};

/// GET /api/accessibility/status -> backend name + permission verdict.
pub async fn status() -> impl IntoResponse {
    let body: Value = match platform_backend() {
        Ok(mut backend) => {
            let (permission, guidance) = match backend.permission() {
                PermissionStatus::Granted => ("granted", Value::Null),
                PermissionStatus::Denied { guidance_ko } => {
                    ("denied", Value::String(guidance_ko))
                }
                PermissionStatus::Unavailable { guidance_ko } => {
                    ("unavailable", Value::String(guidance_ko))
                }
            };
            json!({
                "backend": backend.name(),
                "permission": permission,
                "guidanceKo": guidance,
            })
        }
        Err(error) => json!({
            "backend": Value::Null,
            "permission": "unavailable",
            "guidanceKo": error.to_string(),
        }),
    };
    Json(body)
}
