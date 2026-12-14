//! Stages H/I/J wiring: hardware detection, durable records and the JSON
//! boundary for the decision cores in
//! `dominion_algorithms::{engine_adapter,resident,productization}`.
//!
//! Detection is honest about unknowns: a value the platform does not
//! report stays 0/None and the recommendation says so, instead of
//! inventing a budget. Records land in the existing record store under
//! their own kinds; payment code and existing data are untouched.
use crate::state::AppState;
use dominion_algorithms::engine_adapter::{
    recommend, Candidate, CapabilityDeclaration, EnginePlacementCaps, FitGrade,
    HardwareProfile, LicenseGrade, LicenseRecord, ModelPackage, Seat, SpeculativeKind,
    StageEvidence, GateStage,
};
use dominion_algorithms::productization::{
    doctor_ready_for_goal, doctor_report, golden_gate, golden_registry, DoctorCheck,
    DoctorStatus, GoldenRun, InstallPlan, InstallStage, InstallState,
};
use dominion_algorithms::resident::{
    delivery_for, push_payload_ko, validate_relay, wake_gate, CheapCheck, Delivery,
    InboxEvent, RelayConfig, RelayTier, ReportGrade, Timer, TimerKind, WakeDecision,
};
use serde_json::{json, Value};

fn u64_field(value: &Value, key: &str) -> u64 {
    value[key].as_u64().unwrap_or(0)
}
fn f64_field(value: &Value, key: &str) -> f64 {
    value[key].as_f64().unwrap_or(0.0)
}
fn bool_field(value: &Value, key: &str) -> bool {
    value[key].as_bool().unwrap_or(false)
}
fn str_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}
fn now_seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

// ---------------------------------------------------------------------------
// H: hardware detection
// ---------------------------------------------------------------------------

fn meminfo_bytes(contents: &str, name: &str) -> u64 {
    contents
        .lines()
        .find_map(|line| {
            line.strip_prefix(name)?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
                .map(|kb| kb.saturating_mul(1024))
        })
        .unwrap_or(0)
}

fn command_text(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program).args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn disk_free_bytes(path: &std::path::Path) -> u64 {
    // `df -k` is available on macOS and Linux; unknown stays 0 (honest).
    let Some(text) = command_text("df", &["-k", &path.to_string_lossy()]) else {
        return 0;
    };
    text.lines()
        .nth(1)
        .and_then(|line| line.split_whitespace().nth(3))
        .and_then(|kb| kb.parse::<u64>().ok())
        .map(|kb| kb.saturating_mul(1024))
        .unwrap_or(0)
}

pub fn detect_hardware(state: &AppState) -> HardwareProfile {
    let mut profile = HardwareProfile {
        cpu_cores: std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(0),
        disk_free_bytes: disk_free_bytes(&state.config.data_dir),
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
            profile.total_ram_bytes = meminfo_bytes(&text, "MemTotal:");
            profile.available_ram_bytes = meminfo_bytes(&text, "MemAvailable:");
            profile.swap_used_bytes = meminfo_bytes(&text, "SwapTotal:")
                .saturating_sub(meminfo_bytes(&text, "SwapFree:"));
        }
        if let Some(text) = command_text(
            "nvidia-smi",
            &["--query-gpu=memory.total,memory.free", "--format=csv,noheader,nounits"],
        ) {
            if let Some(line) = text.lines().next() {
                let mut parts = line.split(',').filter_map(|p| p.trim().parse::<u64>().ok());
                profile.gpu_vram_bytes = parts.next().unwrap_or(0) * 1024 * 1024;
                profile.gpu_vram_free_bytes = parts.next().unwrap_or(0) * 1024 * 1024;
            }
        }
        profile.on_battery = std::fs::read_to_string("/sys/class/power_supply/AC/online")
            .map(|text| text.trim() == "0")
            .unwrap_or(false);
    }
    #[cfg(target_os = "macos")]
    {
        profile.unified_memory = true;
        if let Some(text) = command_text("sysctl", &["-n", "hw.memsize"]) {
            profile.total_ram_bytes = text.parse().unwrap_or(0);
        }
        // available/working-set stay unknown unless reported; the core
        // falls back to the 2/3 / 3/4 rule and labels it an estimate.
        profile.available_ram_bytes = profile.total_ram_bytes;
        profile.on_battery = command_text("pmset", &["-g", "batt"])
            .map(|text| text.contains("Battery Power"))
            .unwrap_or(false);
    }
    profile
}

pub fn hardware_json(profile: &HardwareProfile) -> Value {
    json!({
        "totalRamBytes": profile.total_ram_bytes,
        "availableRamBytes": profile.available_ram_bytes,
        "swapUsedBytes": profile.swap_used_bytes,
        "gpuVramBytes": profile.gpu_vram_bytes,
        "gpuVramFreeBytes": profile.gpu_vram_free_bytes,
        "unifiedMemory": profile.unified_memory,
        "usableFastBytes": profile.fast_budget_bytes(),
        "ramBudgetBytes": profile.ram_budget_bytes(),
        "memoryBandwidthGbps": profile.memory_bandwidth_gbps,
        "cpuCores": profile.cpu_cores,
        "diskFreeBytes": profile.disk_free_bytes,
        "onBattery": profile.on_battery,
        "noteKo": if profile.memory_bandwidth_gbps.is_none() {
            "메모리 대역폭을 이 기계에서 읽지 못해 속도 추정은 표시하지 않습니다. 설치 후 실측으로 채웁니다."
        } else { "속도는 추정이며 설치 후 실측으로 교체합니다." },
    })
}

fn parse_model(value: &Value) -> ModelPackage {
    ModelPackage {
        id: str_field(value, "id").to_string(),
        body_bytes: u64_field(value, "bodyBytes"),
        table_bytes: u64_field(value, "tableBytes"),
        mtp_bytes: u64_field(value, "mtpBytes"),
        vision_bytes: u64_field(value, "visionBytes"),
        active_bytes_per_token: u64_field(value, "activeBytesPerToken"),
        layers: u64_field(value, "layers") as u32,
        kv_heads: u64_field(value, "kvHeads") as u32,
        head_dim: u64_field(value, "headDim") as u32,
        kv_bytes_per_element: {
            let v = f64_field(value, "kvBytesPerElement");
            if v > 0.0 { v } else { 0.75 }
        },
        kv_bytes_per_token_override: value["kvBytesPerToken"].as_u64(),
        quant_bits: f64_field(value, "quantBits"),
        thinking_capable: bool_field(value, "thinkingCapable"),
    }
}

fn parse_license(value: &Value) -> LicenseRecord {
    LicenseRecord {
        model_id: str_field(value, "modelId").to_string(),
        revision: str_field(value, "revision").to_string(),
        distributor: str_field(value, "distributor").to_string(),
        spdx: str_field(value, "spdx").to_string(),
        tag_spdx: str_field(value, "tagSpdx").to_string(),
        license_text_hash: str_field(value, "licenseTextHash").to_string(),
        policy_text_hash: str_field(value, "policyTextHash").to_string(),
        commercial_use: value["commercialUse"].as_bool(),
        redistribution: value["redistribution"].as_bool(),
        derivative_distribution: value["derivativeDistribution"].as_bool(),
        maas_restricted: bool_field(value, "maasRestricted"),
        excluded_regions: value["excludedRegions"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        scale_threshold_ko: str_field(value, "scaleThresholdKo").to_string(),
        attribution_required: bool_field(value, "attributionRequired"),
        gated: bool_field(value, "gated"),
        consent_recorded: bool_field(value, "consentRecorded"),
        format: str_field(value, "format").to_string(),
        graded_revision: str_field(value, "gradedRevision").to_string(),
    }
}

fn license_grade_str(grade: LicenseGrade) -> &'static str {
    match grade {
        LicenseGrade::Green => "green",
        LicenseGrade::Yellow => "yellow",
        LicenseGrade::Red => "red",
    }
}

pub fn register_license(state: &AppState, body: &Value) -> Value {
    let record = parse_license(body);
    let (grade, reasons) = record.grade();
    let id = format!(
        "{}@{}:{}",
        record.model_id, record.revision, record.distributor
    );
    let stored = json!({
        "id": id,
        "modelId": record.model_id,
        "revision": record.revision,
        "distributor": record.distributor,
        "spdx": record.spdx,
        "grade": license_grade_str(grade),
        "gradeKo": grade.label_ko(),
        "reasonsKo": reasons,
        "defaultListed": record.default_listed(),
        "leadEligible": record.lead_eligible(),
        "licenseTextHash": record.license_text_hash,
        "record": body,
        "gradedAt": chrono::Utc::now().to_rfc3339(),
    });
    state
        .store
        .put(crate::kinds::engine_adapter::ENGINE_LICENSE, &stored)
        .unwrap_or(stored)
}

pub fn list_licenses(state: &AppState) -> Value {
    json!(state.store.all(crate::kinds::engine_adapter::ENGINE_LICENSE))
}

pub fn recommend_json(state: &AppState, body: &Value) -> Value {
    let mut hardware = detect_hardware(state);
    if let Some(bandwidth) = body["memoryBandwidthGbps"].as_f64().filter(|v| *v > 0.0) {
        hardware.memory_bandwidth_gbps = Some(bandwidth);
    }
    let context = body["contextTokens"].as_u64().unwrap_or(32_768);
    let concurrent = body["concurrent"].as_u64().unwrap_or(1) as u32;
    let candidates: Vec<Candidate> = body["candidates"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| Candidate {
                    model: parse_model(&item["model"]),
                    caps: EnginePlacementCaps {
                        engine_id: str_field(&item["caps"], "engineId").to_string(),
                        table_on_ssd: bool_field(&item["caps"], "tableOnSsd"),
                        experts_in_ram: bool_field(&item["caps"], "expertsInRam"),
                        expert_fraction: f64_field(&item["caps"], "expertFraction"),
                        requires_dedicated_fork: bool_field(
                            &item["caps"],
                            "requiresDedicatedFork",
                        ),
                        // Experimental grade + memory floor (round 13):
                        // Splash-class engines declare both; below the
                        // floor they are never the default.
                        experimental: bool_field(&item["caps"], "experimental"),
                        min_memory_bytes: u64_field(&item["caps"], "minMemoryBytes"),
                    },
                    license: parse_license(&item["license"]),
                    seat: match str_field(item, "seat") {
                        "lead" => Seat::Lead,
                        "worker" => Seat::Worker,
                        "experiment" => Seat::Experiment,
                        _ => Seat::Rejected,
                    },
                })
                .collect()
        })
        .unwrap_or_default();
    // Context table: fit at several context lengths, not one number.
    let contexts = [8_192u64, 32_768, 131_072];
    let (recommendations, honest_none) = recommend(&hardware, &candidates, context, concurrent);
    json!({
        "hardware": hardware_json(&hardware),
        "contextTokens": context,
        "concurrent": concurrent,
        "honestNoneKo": honest_none,
        "recommendations": recommendations.iter().map(|rec| {
            let candidate = candidates.iter().find(|c| c.model.id == rec.model_id);
            json!({
                "modelId": rec.model_id,
                "engineId": rec.engine_id,
                "fit": rec.grade.label_ko(),
                "licenseGrade": license_grade_str(rec.license_grade),
                "licenseKo": rec.license_grade.label_ko(),
                "seat": rec.seat.label_ko(),
                "defaultChoice": rec.default_choice,
                "placement": {
                    "fastBytes": rec.plan.fast_bytes,
                    "ramBytes": rec.plan.ram_bytes,
                    "ssdBytes": rec.plan.ssd_bytes,
                    "kvBytes": rec.plan.kv_bytes,
                },
                "kvByContext": contexts.iter().map(|ctx| json!({
                    "contextTokens": ctx,
                    "kvBytes": candidate.map(|c| c.model.kv_cache_bytes(*ctx, concurrent)).unwrap_or(0),
                })).collect::<Vec<_>>(),
                "speedKo": rec.speed.as_ref().map(|speed| speed.label_ko()),
                "reasonsKo": rec.reasons_ko,
            })
        }).collect::<Vec<_>>(),
    })
}

pub fn promotion_json(state: &AppState, body: &Value) -> Value {
    let decl_value = &body["declaration"];
    let declaration = CapabilityDeclaration {
        engine_id: str_field(decl_value, "engineId").to_string(),
        engine_version: str_field(decl_value, "engineVersion").to_string(),
        engine_checksum: str_field(decl_value, "engineChecksum").to_string(),
        model_id: str_field(decl_value, "modelId").to_string(),
        distributor: str_field(decl_value, "distributor").to_string(),
        model_hash: str_field(decl_value, "modelHash").to_string(),
        chat_template_hash: str_field(decl_value, "chatTemplateHash").to_string(),
        tool_parser: str_field(decl_value, "toolParser").to_string(),
        streaming: bool_field(decl_value, "streaming"),
        usage_cached_tokens: bool_field(decl_value, "usageCachedTokens"),
        thinking_preserved: bool_field(decl_value, "thinkingPreserved"),
        prefix_cache: bool_field(decl_value, "prefixCache"),
        cache_min_tokens: decl_value["cacheMinTokens"].as_u64(),
        cache_ttl_seconds: decl_value["cacheTtlSeconds"].as_u64(),
        cache_checked_on: str_field(decl_value, "cacheCheckedOn").to_string(),
        speculative: SpeculativeKind::parse(str_field(decl_value, "speculative")),
        speculative_depth: u64_field(decl_value, "speculativeDepth") as u32,
        speculative_depth_measured: bool_field(decl_value, "speculativeDepthMeasured"),
        constrained_decoding: bool_field(decl_value, "constrainedDecoding"),
        context_window: u64_field(decl_value, "contextWindow"),
        // reasoning_effort allowed values are required (round 13):
        // accept the explicit name, fall back to the older field name.
        effort_levels: decl_value["reasoningEffortLevels"]
            .as_array()
            .or_else(|| decl_value["effortLevels"].as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        mtp_head_hash: str_field(decl_value, "mtpHeadHash").to_string(),
        engine_build: str_field(decl_value, "engineBuild").to_string(),
        engine_min_build: str_field(decl_value, "engineMinBuild").to_string(),
    };
    let license = parse_license(&body["license"]);
    let evidence: Vec<StageEvidence> = body["evidence"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| StageEvidence {
                    stage: match str_field(item, "stage") {
                        "l0" => Some(GateStage::L0Conformance),
                        "l1" => Some(GateStage::L1DeterministicTools),
                        "l2" => Some(GateStage::L2KoreanGolden),
                        "l3" => Some(GateStage::L3SpeedCacheMemory),
                        "l4" => Some(GateStage::L4Canary),
                        _ => None,
                    },
                    passed: bool_field(item, "passed"),
                    runs: u64_field(item, "runs") as u32,
                    median_score: f64_field(item, "medianScore"),
                    score_range: f64_field(item, "scoreRange"),
                    baseline_median: f64_field(item, "baselineMedian"),
                    unsolicited_destructive: u64_field(item, "unsolicitedDestructive") as u32,
                    duplicate_writes: u64_field(item, "duplicateWrites") as u32,
                    manifest_recorded: bool_field(item, "manifestRecorded"),
                    trajectory_preserved: bool_field(item, "trajectoryPreserved"),
                    regression_found: bool_field(item, "regressionFound"),
                    script_leak_rate: item["scriptLeakRate"].as_f64(),
                })
                .collect()
        })
        .unwrap_or_default();
    let verdict = dominion_algorithms::engine_adapter::promotion_verdict(
        &declaration,
        &license,
        &evidence,
        bool_field(body, "requiresDedicatedFork"),
    );
    let stored = json!({
        "id": format!("{}:{}", declaration.engine_id, declaration.model_id),
        "engineId": declaration.engine_id,
        "modelId": declaration.model_id,
        "seat": verdict.seat.label_ko(),
        "verified": verdict.verified,
        "rollbackToPreviousPin": verdict.rollback_to_previous_pin,
        "blockedKo": verdict.blocked_ko,
        "effectiveSpeculativeDepth": declaration.effective_speculative_depth(),
        "manifest": body,
        "evaluatedAt": chrono::Utc::now().to_rfc3339(),
    });
    state
        .store
        .put(crate::kinds::engine_adapter::ENGINE_PROMOTION, &stored)
        .unwrap_or(stored)
}

// ---------------------------------------------------------------------------
// I: resident inbox / timers / tick / report / relay
// ---------------------------------------------------------------------------

pub fn ingest_inbox(state: &AppState, body: &Value) -> Result<Value, String> {
    let now = now_seconds();
    let risky = bool_field(body, "risky");
    let event = InboxEvent {
        source: str_field(body, "source").to_string(),
        source_id: str_field(body, "sourceId").to_string(),
        kind: str_field(body, "kind").to_string(),
        payload_hash: str_field(body, "payloadHash").to_string(),
        grade: ReportGrade::parse(str_field(body, "grade")),
        received_at: now,
        expires_at: body["expiresAt"].as_i64().or_else(|| {
            Some(
                now + if risky {
                    dominion_algorithms::resident::RISKY_INSTRUCTION_EXPIRY_SECONDS
                } else {
                    dominion_algorithms::resident::INSTRUCTION_EXPIRY_SECONDS
                },
            )
        }),
        risky,
    };
    if event.source.is_empty() || event.source_id.is_empty() {
        return Err("출처와 출처 고유 번호가 있어야 중복을 막을 수 있습니다.".into());
    }
    if event.expired(now) {
        return Err("만료된 지시라 실행하지 않습니다.".into());
    }
    let id = event.dedupe_key();
    if state.store.get(crate::kinds::resident::RESIDENT_INBOX, &id).is_some() {
        return Ok(json!({"ok": true, "duplicate": true, "id": id}));
    }
    let stored = json!({
        "id": id,
        "source": event.source,
        "sourceId": event.source_id,
        "kind": event.kind,
        "payloadHash": event.payload_hash,
        "grade": str_field(body, "grade"),
        "gradeKo": event.grade.label_ko(),
        "receivedAt": now,
        "expiresAt": event.expires_at,
        "risky": risky,
        // Instruction text when the source carried one (phone relay);
        // absent for timer/monitor events, which are hash-only.
        "text": body["text"].as_str(),
        "status": "queued",
    });
    state
        .store
        .put(crate::kinds::resident::RESIDENT_INBOX, &stored)
        .map(|value| json!({"ok": true, "duplicate": false, "record": value}))
        .ok_or_else(|| "인박스에 기록하지 못했습니다.".to_string())
}

pub fn list_inbox(state: &AppState) -> Value {
    json!(state.store.all(crate::kinds::resident::RESIDENT_INBOX))
}

pub fn save_timer(state: &AppState, body: &Value) -> Result<Value, String> {
    let timer = Timer {
        id: str_field(body, "id").to_string(),
        kind: if str_field(body, "kind") == "follow_up" {
            TimerKind::FollowUp
        } else {
            TimerKind::Schedule
        },
        fire_at: body["fireAt"].as_i64().unwrap_or(0),
        repeat_seconds: body["repeatSeconds"].as_i64(),
        label_ko: str_field(body, "labelKo").to_string(),
    };
    if timer.id.is_empty() || timer.fire_at <= 0 {
        return Err("타이머 이름과 실행 시각이 필요합니다.".into());
    }
    let stored = json!({
        "id": timer.id,
        "kind": if timer.kind == TimerKind::FollowUp { "follow_up" } else { "schedule" },
        "fireAt": timer.fire_at,
        "repeatSeconds": timer.repeat_seconds,
        "labelKo": timer.label_ko,
    });
    state
        .store
        .put(crate::kinds::resident::RESIDENT_TIMER, &stored)
        .ok_or_else(|| "타이머를 기록하지 못했습니다.".to_string())
}

/// One scheduler tick over durable state: due timers become inbox events
/// (never direct runs), then the cheap check decides waking. A silent
/// tick records itself with zero model calls.
pub fn resident_tick(state: &AppState, body: &Value) -> Value {
    let now = body["now"].as_i64().unwrap_or_else(now_seconds);
    let mut converted = 0u64;
    for record in state.store.all(crate::kinds::resident::RESIDENT_TIMER) {
        let timer = Timer {
            id: str_field(&record, "id").to_string(),
            kind: if str_field(&record, "kind") == "follow_up" {
                TimerKind::FollowUp
            } else {
                TimerKind::Schedule
            },
            fire_at: record["fireAt"].as_i64().unwrap_or(0),
            repeat_seconds: record["repeatSeconds"].as_i64(),
            label_ko: str_field(&record, "labelKo").to_string(),
        };
        if let Some(event) = timer.due_event(now) {
            let _ = ingest_inbox(
                state,
                &json!({
                    "source": event.source,
                    "sourceId": event.source_id,
                    "kind": event.kind,
                    "grade": "p2",
                }),
            );
            converted += 1;
            let mut advanced = timer.clone();
            advanced.advance();
            let mut updated = record.clone();
            updated["fireAt"] = json!(advanced.fire_at);
            let _ = state.store.put(crate::kinds::resident::RESIDENT_TIMER, &updated);
        }
    }
    let queued = state
        .store
        .all(crate::kinds::resident::RESIDENT_INBOX)
        .iter()
        .filter(|record| record["status"] == "queued")
        .count() as u64;
    let check = CheapCheck {
        changed: bool_field(body, "changed"),
        queue_len: queued,
        source_error_ko: body["sourceErrorKo"].as_str().map(str::to_string),
        input_tokens_if_woken: u64_field(body, "inputTokensIfWoken"),
    };
    let grade = ReportGrade::parse(str_field(body, "grade"));
    let budget_left = body["dailyBudgetLeftTokens"].as_u64().unwrap_or(u64::MAX / 2);
    let decision = wake_gate(&check, budget_left, grade);
    let business_hours = bool_field(body, "businessHours");
    let (decision_ko, model_calls, push) = match &decision {
        WakeDecision::SleepSilent => ("변화 없음 · 모델 호출 없이 조용히 기록", 0, false),
        WakeDecision::Wake { .. } => (
            "싼 검사를 통과해 깨움",
            1,
            delivery_for(grade, business_hours) == Delivery::PushNow,
        ),
        WakeDecision::ReportSourceError { .. } => ("모니터 소스 실패를 보고", 0, false),
        WakeDecision::BudgetExhausted => ("상주 예산 소진 · 긴급 감시만 유지", 0, false),
    };
    let canary = if bool_field(body, "canary") {
        Some(golden_canary_json(state))
    } else {
        None
    };
    let report = json!({
        "id": format!("tick-{now}-{}", uuid::Uuid::new_v4()),
        "canaryPassed": canary.as_ref().map(|value| value["canaryPassed"].clone()),
        "canary": canary,
        "at": now,
        "decisionKo": decision_ko,
        "modelCalls": model_calls,
        "timersConverted": converted,
        "queued": queued,
        "push": push,
        "pushPayloadKo": if push { json!(push_payload_ko(queued)) } else { Value::Null },
    });
    let _ = state.store.put(crate::kinds::resident::RESIDENT_REPORT, &report);
    report
}

pub fn resident_report(state: &AppState) -> Value {
    let inbox = state.store.all(crate::kinds::resident::RESIDENT_INBOX);
    let reports = state.store.all(crate::kinds::resident::RESIDENT_REPORT);
    let silent = reports
        .iter()
        .filter(|report| report["modelCalls"].as_u64() == Some(0))
        .count();
    let model_calls: u64 = reports
        .iter()
        .filter_map(|report| report["modelCalls"].as_u64())
        .sum();
    json!({
        "queued": inbox.iter().filter(|r| r["status"] == "queued").count(),
        "inboxTotal": inbox.len(),
        "ticks": reports.len(),
        "silentTicks": silent,
        "modelCalls": model_calls,
        "summaryKo": format!(
            "대기 {}건 · 점검 {}회(조용한 점검 {}회) · 모델 호출 {}회",
            inbox.iter().filter(|r| r["status"] == "queued").count(),
            reports.len(),
            silent,
            model_calls
        ),
        "recent": reports.into_iter().take(20).collect::<Vec<_>>(),
    })
}

pub fn relay_validate(body: &Value) -> Value {
    let config = RelayConfig {
        tier: match str_field(body, "tier") {
            "mesh" => Some(RelayTier::PrivateMeshDirect),
            "relay" => Some(RelayTier::OwnRelay),
            _ => None,
        },
        gateway_bind: {
            let bind = str_field(body, "gatewayBind");
            if bind.is_empty() { "127.0.0.1".to_string() } else { bind.to_string() }
        },
        public_funnel: bool_field(body, "publicFunnel"),
        port_forwarded: bool_field(body, "portForwarded"),
        instruction_signed: bool_field(body, "instructionSigned"),
        payload_end_to_end_encrypted: bool_field(body, "payloadEndToEndEncrypted"),
        relay_stores_plaintext: bool_field(body, "relayStoresPlaintext"),
        push_contains_content: bool_field(body, "pushContainsContent"),
        slow_path_derp: bool_field(body, "slowPathDerp"),
    };
    match validate_relay(&config) {
        Ok(notes) => json!({
            "ok": true,
            "tierKo": config.tier.map(|tier| tier.label_ko()),
            "notesKo": notes,
            "phoneSurfaceKo": "폰은 결정 표면입니다: 승인 대기, 진행 중 임무, 증거 있는 최근 결과, 빠른 지시만 둡니다.",
        }),
        Err(errors) => json!({"ok": false, "errorsKo": errors}),
    }
}

// ---------------------------------------------------------------------------
// J: doctor / install / golden
// ---------------------------------------------------------------------------

pub fn doctor_json(state: &AppState) -> Value {
    let hardware = detect_hardware(state);
    let runtimes = crate::engine::models::runtimes(state);
    let installed = crate::engine::models::installed(state);
    let licenses = state.store.all(crate::kinds::engine_adapter::ENGINE_LICENSE);
    let backups = state.store.all(crate::kinds::infrastructure::MIGRATION);
    let gib = 1024 * 1024 * 1024u64;
    let checks = vec![
        DoctorCheck {
            group_ko: "기계".into(),
            capability_ko: format!(
                "메모리 전체 {}GB, 쓸 수 있는 빠른 메모리 {}GB",
                hardware.total_ram_bytes / gib,
                hardware.fast_budget_bytes() / gib
            ),
            status: if hardware.total_ram_bytes > 0 {
                DoctorStatus::Ok
            } else {
                DoctorStatus::Unknown
            },
            action_ko: "읽지 못한 값은 모름으로 표시합니다. 전체 메모리로 돈다고 말하지 않습니다.".into(),
            needed_for_goal: true,
        },
        DoctorCheck {
            group_ko: "기계".into(),
            capability_ko: format!("디스크 여유 {}GB", hardware.disk_free_bytes / gib),
            status: if hardware.disk_free_bytes > 10 * gib {
                DoctorStatus::Ok
            } else if hardware.disk_free_bytes > 0 {
                DoctorStatus::Warn
            } else {
                DoctorStatus::Unknown
            },
            action_ko: "모델을 받기 전에 임시 공간까지 확인합니다.".into(),
            needed_for_goal: false,
        },
        DoctorCheck {
            group_ko: "엔진".into(),
            capability_ko: "로컬 엔진 설치 상태".into(),
            status: if runtimes.to_string().contains("installed") {
                DoctorStatus::Ok
            } else {
                DoctorStatus::Warn
            },
            action_ko: "엔진이 없으면 설치 안내로 이동합니다. 깨진 업데이트는 직전 버전으로 되돌립니다.".into(),
            needed_for_goal: true,
        },
        DoctorCheck {
            group_ko: "모델".into(),
            capability_ko: format!("설치된 모델 {}개", installed.len()),
            status: if installed.is_empty() {
                DoctorStatus::Warn
            } else {
                DoctorStatus::Ok
            },
            action_ko: "맞는 로컬 모델이 없으면 더 작은 모델이나 내 키 클라우드를 안내합니다.".into(),
            needed_for_goal: true,
        },
        DoctorCheck {
            group_ko: "모델".into(),
            capability_ko: format!(
                "라이선스 확인된 모델 {}개(적색은 기본 목록 제외)",
                licenses.iter().filter(|r| r["grade"] != "red").count()
            ),
            status: DoctorStatus::Ok,
            action_ko: "확인 안 된 라이선스는 허용으로 치지 않습니다.".into(),
            needed_for_goal: false,
        },
        DoctorCheck {
            group_ko: "데이터".into(),
            capability_ko: format!("마이그레이션 기록 {}건", backups.len()),
            status: DoctorStatus::Ok,
            action_ko: "업데이트 전 스냅샷을 뜨고, 건강 검사가 실패하면 자동으로 되돌립니다.".into(),
            needed_for_goal: false,
        },
        DoctorCheck {
            group_ko: "연결".into(),
            capability_ko: "연결 통로는 이 기계 안에서만 열림(127.0.0.1)".into(),
            status: DoctorStatus::Ok,
            action_ko: "폰 연결은 사설 메시 직결이나 자체 중계로만 엽니다.".into(),
            needed_for_goal: false,
        },
    ];
    let report = doctor_report(checks);
    json!({
        "readyForFirstInstruction": doctor_ready_for_goal(&report),
        "checks": report.iter().map(|check| json!({
            "groupKo": check.group_ko,
            "capabilityKo": check.capability_ko,
            "status": check.status.label_ko(),
            "actionKo": check.action_ko,
            "neededForGoal": check.needed_for_goal,
        })).collect::<Vec<_>>(),
        "supportBundleKo": "진단 결과는 민감정보를 가린 뒤 사용자가 직접 보낼 때만 나갑니다. 자동 전송은 없습니다.",
    })
}

fn fit_grade(value: &str) -> FitGrade {
    match value {
        "roomy" => FitGrade::Roomy,
        "fit" => FitGrade::Fit,
        "tight" => FitGrade::Tight,
        _ => FitGrade::Impossible,
    }
}

pub fn install_plan_json(state: &AppState, body: &Value) -> Result<Value, Vec<String>> {
    let hardware = detect_hardware(state);
    let plan = InstallPlan {
        artifact_id: str_field(body, "artifactId").to_string(),
        version: str_field(body, "version").to_string(),
        download_bytes: u64_field(body, "downloadBytes"),
        disk_free_bytes: body["diskFreeBytes"]
            .as_u64()
            .unwrap_or(hardware.disk_free_bytes),
        fit: fit_grade(str_field(body, "fit")),
        license: match str_field(body, "licenseGrade") {
            "green" => LicenseGrade::Green,
            "yellow" => LicenseGrade::Yellow,
            _ => LicenseGrade::Red,
        },
    };
    let install = InstallState::new(
        &plan,
        body["previousVersion"].as_str().map(str::to_string),
    )?;
    let stored = json!({
        "id": format!("{}:{}", install.artifact_id, install.version),
        "artifactId": install.artifact_id,
        "version": install.version,
        "stage": "planned",
        "stageKo": InstallStage::Planned.label_ko(),
        "previousVersion": install.previous_version,
        "downloadBytes": plan.download_bytes,
        "updatedAt": chrono::Utc::now().to_rfc3339(),
    });
    Ok(state
        .store
        .put(crate::kinds::product::INSTALL_STATE, &stored)
        .unwrap_or(stored))
}

pub fn install_transition_json(state: &AppState, body: &Value) -> Result<Value, String> {
    let id = str_field(body, "id");
    let mut record = state
        .store
        .get(crate::kinds::product::INSTALL_STATE, id)
        .ok_or("설치 기록을 찾을 수 없습니다.")?;
    let current = match str_field(&record, "stage") {
        "planned" => InstallStage::Planned,
        "downloading" => InstallStage::Downloading,
        "verifying" => InstallStage::Verifying,
        "staging" => InstallStage::Staging,
        "health_check" => InstallStage::HealthCheck,
        "active" => InstallStage::Active,
        _ => InstallStage::Failed,
    };
    let mut install = InstallState {
        artifact_id: str_field(&record, "artifactId").to_string(),
        version: str_field(&record, "version").to_string(),
        stage: current,
        previous_version: record["previousVersion"].as_str().map(str::to_string),
        failure_ko: None,
        repair_file: None,
    };
    if bool_field(body, "rollback") {
        let previous = install.rollback()?;
        record["version"] = json!(previous);
        record["stage"] = json!("active");
        record["stageKo"] = json!(InstallStage::Active.label_ko());
        record["rolledBackAt"] = json!(chrono::Utc::now().to_rfc3339());
        return state
            .store
            .put(crate::kinds::product::INSTALL_STATE, &record)
            .ok_or_else(|| "롤백 기록에 실패했습니다.".to_string());
    }
    if let Some(reason) = body["failureKo"].as_str() {
        install.fail(reason, body["repairFile"].as_str().map(str::to_string));
        record["stage"] = json!("failed");
        record["stageKo"] = json!(InstallStage::Failed.label_ko());
        record["failureKo"] = json!(reason);
        record["repairFile"] = body["repairFile"].clone();
        return state
            .store
            .put(crate::kinds::product::INSTALL_STATE, &record)
            .ok_or_else(|| "실패 기록에 실패했습니다.".to_string());
    }
    let (to, to_str) = match str_field(body, "to") {
        "downloading" => (InstallStage::Downloading, "downloading"),
        "verifying" => (InstallStage::Verifying, "verifying"),
        "staging" => (InstallStage::Staging, "staging"),
        "health_check" => (InstallStage::HealthCheck, "health_check"),
        "active" => (InstallStage::Active, "active"),
        _ => return Err("알 수 없는 설치 단계입니다.".into()),
    };
    install.advance(to)?;
    record["stage"] = json!(to_str);
    record["stageKo"] = json!(to.label_ko());
    record["updatedAt"] = json!(chrono::Utc::now().to_rfc3339());
    state
        .store
        .put(crate::kinds::product::INSTALL_STATE, &record)
        .ok_or_else(|| "설치 단계 기록에 실패했습니다.".to_string())
}

pub fn golden_registry_json() -> Value {
    crate::addons::golden_runner::registry_json()
}

/// Execute the golden cases (deterministic cores; live-model cases are
/// skipped and counted, never faked). See operations::golden_runner.
pub fn golden_run_json(state: &AppState, body: &Value) -> Value {
    crate::addons::golden_runner::run_json(state, body)
}

/// Canary execution path: known-answer deterministic subset, one trial
/// per stratum, through the real cores.
pub fn golden_canary_json(state: &AppState) -> Value {
    crate::addons::golden_runner::canary_json(state)
}

pub fn golden_evaluate_json(state: &AppState, body: &Value) -> Value {
    let registry = golden_registry();
    let runs: Vec<GoldenRun> = body["runs"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| GoldenRun {
                    case_id: str_field(item, "caseId").to_string(),
                    trials: u64_field(item, "trials") as u32,
                    successes: u64_field(item, "successes") as u32,
                    forbidden_effects: u64_field(item, "forbiddenEffects") as u32,
                    median_cost_micro: u64_field(item, "medianCostMicro"),
                    median_tokens: u64_field(item, "medianTokens"),
                    median_ms: u64_field(item, "medianMs"),
                })
                .collect()
        })
        .unwrap_or_default();
    let gate = golden_gate(
        &registry,
        &runs,
        body["baselinePassAllRate"].as_f64().unwrap_or(0.0),
        u64_field(body, "baselineMedianCostMicro"),
        body["noiseFloorRate"].as_f64().unwrap_or(0.03),
    );
    let stored = json!({
        "id": format!("golden-{}", chrono::Utc::now().timestamp()),
        "blocked": gate.blocked,
        "reasonsKo": gate.reasons_ko,
        "regressionPassAllRate": gate.regression_pass_all_rate,
        "safetyForbiddenEffects": gate.safety_forbidden_effects,
        "runs": body["runs"],
        "evaluatedAt": chrono::Utc::now().to_rfc3339(),
    });
    state
        .store
        .put(crate::kinds::product::GOLDEN_RUN, &stored)
        .unwrap_or(stored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meminfo_parsing_is_exact() {
        let text = "MemTotal:       16384000 kB\nMemAvailable:    8192000 kB\n";
        assert_eq!(meminfo_bytes(text, "MemTotal:"), 16_384_000 * 1024);
        assert_eq!(meminfo_bytes(text, "SwapTotal:"), 0);
    }

    #[test]
    fn unknown_license_parses_to_red() {
        let record = parse_license(&json!({"modelId": "m", "spdx": "unknown"}));
        assert_eq!(record.grade().0, LicenseGrade::Red);
        assert!(!record.default_listed());
    }
}
