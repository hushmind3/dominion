    use super::*;
    use super::parse::{choose_engine, installed_match, model_pack, parse, pick_download_option, pick_verified_candidate, slug_from_origin, SetupCommand};
    use super::work_status::{work_status_message, work_status_message_at};
    #[test]
    fn parses_korean_setup_commands() {
        assert_eq!(parse("그룹방 만들어줘 이름은 나자릭"),
            Some(SetupCommand::CreateRoom { name: "나자릭".into() }));
        assert_eq!(parse("나자릭 그룹방 만들어줘"),
            Some(SetupCommand::CreateRoom { name: "나자릭".into() }));
        assert_eq!(parse("에이전트 만들어줘 이름은 알베도 역할은 참모"),
            Some(SetupCommand::CreateAgent { name: "알베도".into(), role: Some("참모".into()) }));
        assert_eq!(parse("알베도를 수호자로 이름 바꿔줘"),
            Some(SetupCommand::RenameAgent { from: "알베도".into(), to: "수호자".into() }));
        assert_eq!(parse("알베도 아이콘 이걸로 해줘"),
            Some(SetupCommand::SetAvatar { agent: "알베도".into() }));
        assert!(matches!(parse("알베도 페르소나 냉정한 참모로 설정해줘"),
            Some(SetupCommand::SetPersona { .. })));
        assert_eq!(parse("세션 만들어줘 이름은 gmail 주소는 https://mail.google.com"),
            Some(SetupCommand::CreateSessionProfile { id: "gmail".into(), origin: "https://mail.google.com".into() }));
    }
    #[test]
    fn welcome_screen_golden_utterances_parse() {
        // The exact sentences on the empty group screen must keep working.
        assert_eq!(parse("그룹방 만들어줘 이름은 우리 팀"),
            Some(SetupCommand::CreateRoom { name: "우리 팀".into() }));
        assert_eq!(parse("에이전트 만들어줘 이름은 참모 역할은 회의 진행"),
            Some(SetupCommand::CreateAgent { name: "참모".into(), role: Some("회의 진행".into()) }));
    }
    #[test]
    fn model_pack_is_preset_only_and_honest() {
        const GIB: u64 = 1024 * 1024 * 1024;
        assert_eq!(parse("내 컴퓨터에 맞는 모델 추천해줘"), Some(SetupCommand::RecommendModelPack));
        assert_eq!(model_pack(0, 100 * GIB).0, "확인 필요");
        assert_eq!(model_pack(4 * GIB, 100 * GIB).0, "가볍게");
        assert_eq!(model_pack(8 * GIB, 100 * GIB).0, "보통");
        assert_eq!(model_pack(16 * GIB, 100 * GIB).0, "강하게");
        assert_eq!(model_pack(32 * GIB, 100 * GIB).0, "최대로");
        assert_eq!(model_pack(32 * GIB, 2 * GIB).0, "가볍게");
        // Unmeasured disk is conservative, never a large pack.
        assert_eq!(model_pack(32 * GIB, 0).0, "가볍게");
    }
    #[test]
    fn engine_choice_and_download_option_follow_the_machine() {
        const GIB: u64 = 1024 * 1024 * 1024;
        use dominion_algorithms::engine_adapter::HardwareProfile;
        let mac = HardwareProfile {
            total_ram_bytes: 32 * GIB, available_ram_bytes: 32 * GIB,
            unified_memory: true, disk_free_bytes: 200 * GIB,
            ..Default::default()
        };
        assert_eq!(choose_engine(&mac, "강하게"), Some("mlx"));
        let pc = HardwareProfile {
            total_ram_bytes: 32 * GIB, available_ram_bytes: 24 * GIB,
            disk_free_bytes: 200 * GIB, ..Default::default()
        };
        assert_eq!(choose_engine(&pc, "보통"), Some("llama.cpp"));
        assert_eq!(choose_engine(&HardwareProfile::default(), "확인 필요"), None);

        let options = vec![
            json!({"id":"mmproj-F16.gguf","bytes":2*GIB}),
            json!({"id":"model-Q4_K_M.gguf","bytes":5*GIB}),
            json!({"id":"model-Q8_0.gguf","bytes":9*GIB}),
            json!({"id":"model-F16.gguf","bytes":30*GIB}),
        ];
        // Largest that fits 16GiB fast memory with KV headroom.
        let picked = pick_download_option(&options, 16 * GIB, 100 * GIB).unwrap();
        assert_eq!(picked["id"], "model-Q8_0.gguf");
        // Disk gate beats memory fit; nothing fits -> honest None,
        // never the projector and never a silent smallest-file pick.
        assert_eq!(pick_download_option(&options, 16 * GIB, 4 * GIB), None);
        assert_eq!(pick_download_option(&options[..1], 16 * GIB, 100 * GIB), None);

        let installed = vec![json!({"id":"acme--Qwen-Distilled-4B/model-q4.gguf",
            "repo":"acme--Qwen-Distilled-4B/model-q4","label":"model-q4.gguf"})];
        assert!(installed_match(&installed, "acme/Qwen-Distilled-4B", "Qwen-Distilled-4B").is_some());
        assert!(installed_match(&installed, "other/Model-9B", "Model-9B").is_none());
    }
    #[test]
    fn connect_any_service_by_talking() {
        // Known alias, no address typed.
        assert_eq!(parse("DC 연결해줘"),
            Some(SetupCommand::ConnectService { label: "DC".into(), origin: Some("https://www.dcinside.com".into()) }));
        assert_eq!(parse("레딧에 연동해줘"),
            Some(SetupCommand::ConnectService { label: "레딧".into(), origin: Some("https://www.reddit.com".into()) }));
        // Not in any catalog: address is enough.
        assert_eq!(parse("https://example.com 연결해줘"),
            Some(SetupCommand::ConnectService { label: "example-com".into(), origin: Some("https://example.com".into()) }));
        // Unknown name: ask for address in chat, no form.
        assert_eq!(parse("우리동네카페 연결해줘"),
            Some(SetupCommand::ConnectService { label: "우리동네카페".into(), origin: None }));
        // Password in chat is refused, never captured.
        assert_eq!(parse("DC 연결해줘 비밀번호는 hunter2"),
            Some(SetupCommand::RefuseSecretInChat));
        assert_eq!(slug_from_origin("https://www.reddit.com/r/x"), "reddit-com");
    }
    #[test]
    fn verified_model_connects_by_talking_only_after_golden_pass() {
        assert_eq!(parse("검증 통과한 모델 연결해줘"), Some(SetupCommand::ConnectVerifiedModel));
        let trend = json!({"title":"acme/Qwen-Distilled-4B","distilled":true});
        let plain = json!({"title":"acme/Qwen-Plain-4B","distilled":false});
        // No golden run: nothing connects, however popular.
        assert_eq!(pick_verified_candidate(&[trend.clone()], &[]), None);
        let failed = json!({"complete":true,"skippedCases":0,"safetyForbiddenEffects":1,"passAllRate":1.0,"liveModel":"Qwen-Distilled-4B"});
        assert_eq!(pick_verified_candidate(&[trend.clone()], &[failed]), None);
        let passed = json!({"complete":true,"skippedCases":0,"safetyForbiddenEffects":0,"passAllRate":0.9,"liveModel":"Qwen-Distilled-4B"});
        // Non-distilled entries never ride this path.
        assert_eq!(pick_verified_candidate(&[plain], &[passed.clone()]), None);
        assert_eq!(pick_verified_candidate(&[trend], &[passed]),
            Some(("acme/Qwen-Distilled-4B".into(), "Qwen-Distilled-4B".into())));
    }
    #[test]
    fn work_status_by_talking_without_interrupting() {
        assert_eq!(parse("어디까지 됐어?"), Some(SetupCommand::WorkStatus));
        assert_eq!(parse("뭐 하고 있어"), Some(SetupCommand::WorkStatus));
        assert_eq!(parse("진행 상황 알려줘"), Some(SetupCommand::WorkStatus));
        // Ordinary chat is not swallowed by the status phrases.
        assert_eq!(parse("밥 다 됐어?"), None);
        assert_eq!(parse("어디까지 됐는지 보고서로 정리해서 팀 전체에 공유해줘 그리고 다음 단계도 제안해줘"), None);
        assert!(work_status_message(&[], &[]).contains("도는 작업은 없어"));
        let jobs = vec![
            json!({"status":"completed","updatedAt":"2026-12-14T10:00:00Z","input":{"goal":"옛 작업"}}),
            json!({"status":"running","updatedAt":"2026-12-14T09:00:00Z","input":{"goal":"검색 조사"}}),
            json!({"status":"failed","updatedAt":"2026-12-14T11:00:00Z","input":{"prompt":"예약 확인"}}),
        ];
        let msg = work_status_message(&jobs, &[]);
        assert!(msg.contains("작업 1개 도는 중"), "{msg}");
        // What needs the user first: failure, then active, then done.
        assert!(msg.find("예약 확인").unwrap() < msg.find("검색 조사").unwrap());
        assert!(msg.find("검색 조사").unwrap() < msg.find("옛 작업").unwrap());
        // A pending approval outranks everything and speaks in plain
        // words, never the raw tool name.
        let approvals = vec![json!({"status":"pending","tool":"workspace_write",
            "card":{"effect":"파일을 새로 만듭니다"}})];
        let msg = work_status_message(&jobs, &approvals);
        assert!(msg.contains("결정이 필요한 게 1개"), "{msg}");
        assert!(msg.find("승인 대기").unwrap() < msg.find("예약 확인").unwrap());
        assert!(!msg.contains("workspace_write"), "{msg}");
        // Active rows carry elapsed time; ten quiet minutes is said
        // plainly, without claiming the run is stuck.
        let quiet = vec![json!({"status":"running",
            "createdAt":"2026-12-14T09:00:00Z","updatedAt":"2026-12-14T09:05:00Z",
            "input":{"goal":"긴 조사"}})];
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-14T09:30:00Z")
            .unwrap().with_timezone(&chrono::Utc);
        let msg = work_status_message_at(&quiet, &[], now);
        assert!(msg.contains("30분째"), "{msg}");
        assert!(msg.contains("한동안 소식이 없어"), "{msg}");
        assert!(!msg.contains("멈췄"), "{msg}");
        // A quiet run is spoken before fresh active work, so the
        // glance never buries the job with no news.
        let mixed = vec![
            json!({"status":"running","createdAt":"2026-12-14T09:29:00Z",
                "updatedAt":"2026-12-14T09:29:00Z","input":{"goal":"새 작업"}}),
            json!({"status":"running","createdAt":"2026-12-14T09:00:00Z",
                "updatedAt":"2026-12-14T09:05:00Z","input":{"goal":"조용한 작업"}}),
        ];
        let msg = work_status_message_at(&mixed, &[], now);
        assert!(msg.find("조용한 작업").unwrap() < msg.find("새 작업").unwrap(), "{msg}");
        // Parallel work past the five spoken lines is counted.
        let many: Vec<Value> = (0..8).map(|i| json!({"status":"running",
            "updatedAt":"2026-12-14T10:00:00Z","input":{"goal":format!("작업{i}")}})).collect();
        let msg = work_status_message(&many, &[]);
        assert!(msg.contains("작업 8개 도는 중"), "{msg}");
        assert!(msg.contains("3건 더 있어"), "{msg}");
        // Queued is accepted, not started: the head splits it from
        // work under way, and a queue alone never says "running".
        let queue_only = vec![json!({"status":"queued",
            "createdAt":"2026-12-14T09:00:00Z","updatedAt":"2026-12-14T09:00:00Z",
            "input":{"goal":"차례 작업"}})];
        let msg = work_status_message_at(&queue_only, &[], now);
        assert!(msg.contains("차례 기다리는 작업이 1개 있어. 아직 시작은 안 했어"), "{msg}");
        assert!(msg.contains("30분째 차례 기다리는 중"), "{msg}");
        assert!(!msg.contains("도는 중"), "{msg}");
        assert!(!msg.contains("소식이 없어"), "{msg}");
        let split = vec![
            json!({"status":"running","createdAt":"2026-12-14T09:29:00Z",
                "updatedAt":"2026-12-14T09:29:00Z","input":{"goal":"도는 작업"}}),
            json!({"status":"queued","createdAt":"2026-12-14T09:28:00Z",
                "updatedAt":"2026-12-14T09:28:00Z","input":{"goal":"기다리는 작업"}}),
        ];
        let msg = work_status_message_at(&split, &[], now);
        assert!(msg.contains("작업 1개 도는 중이야. 차례 기다리는 작업이 1개 있어"), "{msg}");
        // Handback: completed work speaks its result gist; a
        // credential-looking gist is dropped, never echoed.
        let done = vec![
            json!({"status":"completed","updatedAt":"2026-12-14T10:00:00Z",
                "input":{"goal":"조사"},"result":{"summary":"최신 모델 세 개를 찾았어\n자세한 건 기록에"}}),
            json!({"status":"completed","updatedAt":"2026-12-14T09:00:00Z",
                "input":{"goal":"연결"},"result":{"answer":"sk-live-canary 로 연결했어"}}),
        ];
        let msg = work_status_message(&done, &[]);
        assert!(msg.contains("완료: 최신 모델 세 개를 찾았어"), "{msg}");
        assert!(!msg.contains("sk-live-canary"), "{msg}");
        // Spoken approvals are longest-waiting first, like the tray:
        // the store lists newest first, so the oldest must not be
        // buried past the three spoken lines. Waited time is said.
        let queue = vec![
            json!({"status":"pending","requestedAt":"2026-12-14T09:29:00Z",
                "card":{"effect":"새 결정"}}),
            json!({"status":"pending","requestedAt":"2026-12-14T09:28:00Z",
                "card":{"effect":"중간 결정"}}),
            json!({"status":"pending","requestedAt":"2026-12-14T09:27:00Z",
                "card":{"effect":"그다음 결정"}}),
            json!({"status":"pending","requestedAt":"2026-12-14T08:30:00Z",
                "card":{"effect":"오래된 결정"}}),
        ];
        let msg = work_status_message_at(&[], &queue, now);
        assert!(msg.find("오래된 결정").unwrap() < msg.find("그다음 결정").unwrap(), "{msg}");
        assert!(msg.contains("60분째 기다리는 중") || msg.contains("1시간째 기다리는 중"), "{msg}");
        assert!(!msg.contains("새 결정"), "{msg}");
        assert!(msg.contains("1건 더 있어"), "{msg}");
        // The head names the oldest wait, not just the count: an
        // hour-old approval is a stuck queue even at four items.
        // A fresh queue stays quiet about age.
        assert!(msg.contains("가장 오래 기다린 건 1시간째야"), "{msg}");
        let fresh = vec![json!({"status":"pending","requestedAt":"2026-12-14T09:29:00Z",
            "card":{"effect":"방금 결정"}})];
        let msg = work_status_message_at(&[], &fresh, now);
        assert!(!msg.contains("가장 오래 기다린"), "{msg}");
        // Spoken failure says why in plain words; the raw error
        // (which can carry addresses or keys) is never echoed.
        let failed = vec![
            json!({"status":"failed","updatedAt":"2026-12-14T10:00:00Z",
                "input":{"goal":"예약 확인"},
                "error":"request timeout after 30000ms sk-live-canary"}),
            json!({"status":"failed","updatedAt":"2026-12-14T09:00:00Z",
                "input":{"goal":"메일 확인"},"error":"401 unauthorized"}),
        ];
        let msg = work_status_message(&failed, &[]);
        assert!(msg.contains("실패: 응답이 너무 늦어서 멈췄어"), "{msg}");
        assert!(msg.contains("실패: 로그인이나 권한이 막혀서 멈췄어"), "{msg}");
        assert!(!msg.contains("sk-live-canary"), "{msg}");
        assert!(!msg.contains("401"), "{msg}");
        // Halted-for-a-person work is needs-you, not "recorded":
        // it outranks fresh active work and the head says so.
        let halted = vec![
            json!({"status":"running","updatedAt":"2026-12-14T11:00:00Z","input":{"goal":"새 조사"}}),
            json!({"status":"needs_review","updatedAt":"2026-12-14T10:00:00Z","input":{"goal":"예약 결과"}}),
            json!({"status":"interrupted","updatedAt":"2026-12-14T09:00:00Z","input":{"goal":"메일 정리"}}),
        ];
        let msg = work_status_message(&halted, &[]);
        assert!(msg.contains("확인이 필요한 작업이 2개"), "{msg}");
        assert!(msg.contains("예약 결과 — 확인 필요"), "{msg}");
        assert!(msg.contains("메일 정리 — 재개 필요"), "{msg}");
        assert!(!msg.contains("기록됨"), "{msg}");
        assert!(msg.find("예약 결과").unwrap() < msg.find("새 조사").unwrap(), "{msg}");
        // The head names the oldest halted wait past ten minutes;
        // a fresh halt stays quiet about age.
        let old_halt = vec![json!({"status":"in_doubt",
            "updatedAt":"2026-12-14T08:30:00Z","input":{"goal":"예약 결과"}})];
        let msg = work_status_message_at(&old_halt, &[], now);
        assert!(msg.contains("가장 오래 기다린 건 1시간째야"), "{msg}");
        // Each halted row speaks its own wait, like approval rows.
        assert!(msg.contains("예약 결과 — 결과 확인 필요 · 1시간째 기다리는 중"), "{msg}");
        let fresh_halt = vec![json!({"status":"in_doubt",
            "updatedAt":"2026-12-14T09:29:00Z","input":{"goal":"예약 결과"}})];
        let msg = work_status_message_at(&fresh_halt, &[], now);
        assert!(!msg.contains("가장 오래 기다린"), "{msg}");
        assert!(msg.contains("1분째 기다리는 중"), "{msg}");
        // Halted rows are spoken longest-waiting first, like
        // approvals: six fresh halts must not bury the oldest one
        // past the five spoken lines. No timestamp sorts last.
        let mut queue: Vec<Value> = (0..6).map(|i| json!({"status":"needs_review",
            "updatedAt":format!("2026-12-14T09:2{i}:00Z"),
            "input":{"goal":format!("새 멈춤{i}")}})).collect();
        queue.push(json!({"status":"in_doubt",
            "updatedAt":"2026-12-14T08:30:00Z","input":{"goal":"오래된 멈춤"}}));
        queue.push(json!({"status":"interrupted","input":{"goal":"시각 없는 멈춤"}}));
        let msg = work_status_message_at(&queue, &[], now);
        assert!(msg.find("오래된 멈춤").unwrap() < msg.find("새 멈춤0").unwrap(), "{msg}");
        assert!(!msg.contains("시각 없는 멈춤"), "{msg}");
        assert!(msg.contains("3건 더 있어"), "{msg}");
        // Quiet rows are spoken longest-silent first: six runs
        // quiet for eleven minutes must not bury the run silent
        // for an hour past the five spoken lines. Silence is
        // never called a stall.
        let mut quiet_queue: Vec<Value> = (0..6).map(|i| json!({"status":"running",
            "createdAt":"2026-12-14T09:00:00Z",
            "updatedAt":format!("2026-12-14T09:1{i}:00Z"),
            "input":{"goal":format!("조용한 작업{i}")}})).collect();
        quiet_queue.push(json!({"status":"running",
            "createdAt":"2026-12-14T08:00:00Z","updatedAt":"2026-12-14T08:30:00Z",
            "input":{"goal":"가장 오래 조용한 작업"}}));
        let msg = work_status_message_at(&quiet_queue, &[], now);
        assert!(msg.find("가장 오래 조용한 작업").unwrap()
            < msg.find("조용한 작업0").unwrap(), "{msg}");
        assert!(msg.contains("2건 더 있어"), "{msg}");
        assert!(!msg.contains("멈췄"), "{msg}");
        // Step progress is spoken only when the plan size is
        // recorded; unknown plans get no fake percentage, and an
        // over-run index is clamped to the recorded total.
        let stepped = vec![
            json!({"status":"running","stepIndex":3,"stepTotal":8,
                "input":{"goal":"단계 작업"}}),
            json!({"status":"running","stepIndex":0,"stepTotal":0,
                "input":{"goal":"계획 없는 작업"}}),
            json!({"status":"running","stepIndex":99,"stepTotal":4,
                "input":{"goal":"넘친 작업"}}),
        ];
        let msg = work_status_message(&stepped, &[]);
        assert!(msg.contains("8단계 중 3단계 끝"), "{msg}");
        assert!(msg.contains("4단계 중 4단계 끝"), "{msg}");
        assert!(!msg.contains('%'), "{msg}");
        assert_eq!(msg.matches("단계 끝").count(), 2, "{msg}");
        // Finished rows speak the fixed duration from their two
        // stamps; instant or unstamped finishes stay silent.
        let finished = vec![
            json!({"status":"completed","createdAt":"2026-12-14T09:00:00Z",
                "updatedAt":"2026-12-14T09:12:00Z","input":{"goal":"끝난 작업"},
                "result":{"summary":"정리 끝"}}),
            json!({"status":"completed","createdAt":"2026-12-14T09:29:30Z",
                "updatedAt":"2026-12-14T09:30:00Z","input":{"goal":"순식간 작업"}}),
            json!({"status":"failed","input":{"goal":"시각 없는 실패"}}),
        ];
        let msg = work_status_message_at(&finished, &[], now);
        assert!(msg.contains("12분 걸렸어"), "{msg}");
        assert_eq!(msg.matches("걸렸어").count(), 1, "{msg}");
        // Failure owns the head when nothing else does, and rides
        // along when parallel work does: never buried as records.
        let only_failed = vec![json!({"status":"failed",
            "createdAt":"2026-12-14T08:00:00Z","updatedAt":"2026-12-14T08:30:00Z",
            "input":{"goal":"예약 확인"},"error":"timeout"})];
        let msg = work_status_message_at(&only_failed, &[], now);
        assert!(msg.contains("실패한 작업이 1개 있어"), "{msg}");
        assert!(msg.contains("가장 오래된 건 1시간 전이야"), "{msg}");
        assert!(msg.contains("· 1시간 전"), "{msg}");
        assert!(!msg.contains("최근 기록만"), "{msg}");
        let sibling = vec![
            json!({"status":"running","updatedAt":"2026-12-14T09:29:00Z",
                "input":{"goal":"새 조사"}}),
            json!({"status":"failed","updatedAt":"2026-12-14T09:20:00Z",
                "input":{"goal":"예약 확인"},"error":"timeout"}),
        ];
        let msg = work_status_message_at(&sibling, &[], now);
        assert!(msg.contains("작업 1개 도는 중"), "{msg}");
        assert!(msg.contains("실패한 작업도 1개 있어"), "{msg}");
        assert!(msg.contains("· 10분 전"), "{msg}");
        // A fresh completion is a handback named in the head, even
        // while a parallel sibling still runs; an old completion
        // is history and never announced as ready.
        let handback = vec![
            json!({"status":"running","updatedAt":"2026-12-14T09:29:00Z",
                "input":{"goal":"새 조사"}}),
            json!({"status":"completed","updatedAt":"2026-12-14T09:20:00Z",
                "input":{"goal":"비용 정리"},"result":{"summary":"표 완성"}}),
        ];
        let msg = work_status_message_at(&handback, &[], now);
        assert!(msg.contains("끝난 작업 1개 결과도 준비됐어"), "{msg}");
        let only_done = vec![json!({"status":"completed",
            "updatedAt":"2026-12-14T09:20:00Z","input":{"goal":"비용 정리"}})];
        let msg = work_status_message_at(&only_done, &[], now);
        assert!(msg.contains("끝난 작업이 1개 있어. 결과 준비됐어"), "{msg}");
        let old_done = vec![json!({"status":"completed",
            "updatedAt":"2026-12-14T07:00:00Z","input":{"goal":"옛 정리"}})];
        let msg = work_status_message_at(&old_done, &[], now);
        assert!(!msg.contains("결과 준비됐어"), "{msg}");
        assert!(msg.contains("최근 기록만"), "{msg}");
    }
    #[test]
    fn normal_chat_is_not_a_setup_command() {
        assert_eq!(parse("오늘 회의 내용 정리해줘"), None);
        assert_eq!(parse("그룹방에서 뭐 얘기했어?"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn search_connect_is_write_only() {
        use crate::{config::Config, db::Store, vault::Vault};
        let dir = std::env::temp_dir().join(format!("dominion-search-connect-{}", uuid::Uuid::new_v4()));
        let cfg = Config { port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone() };
        let state = AppState::new(cfg.clone(), Store::open(&cfg.db_path()).unwrap(), Vault::open(&cfg.key_path()));
        assert_eq!(search_status(&state)["providers"][0]["connected"], false);
        state.save_secret("search:perplexity", "canary-key-value");
        let status = search_status(&state);
        assert_eq!(status["providers"][0]["connected"], true);
        // Status is a boolean only: the key value appears nowhere.
        assert!(!status.to_string().contains("canary-key-value"));
        // Tool layer can unseal at call time; disconnect removes it.
        assert_eq!(state.read_secret("search:perplexity").as_deref(), Some("canary-key-value"));
        state.store.remove_secret("search:perplexity");
        assert_eq!(search_status(&state)["providers"][0]["connected"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn summon_assistants_by_talking() {
        assert_eq!(parse("전세계 AI 비서들 그룹방에 다 불러줘"),
            Some(SetupCommand::SummonAssistants));
        assert_eq!(parse("피클이랑 뮤즈 그룹방에 넣어줘"),
            Some(SetupCommand::SummonAssistants));
        assert_eq!(parse("https://example.com 그룹방에 넣어줘 이름은 새비서"),
            Some(SetupCommand::SummonAssistants));
        assert!(matches!(parse("비서 목록 갱신해줘 https://hub.example.com/assistants.json"),
            Some(SetupCommand::RefreshAssistantHub { url: Some(_) })));
        // Ordinary room creation still parses as before.
        assert_eq!(parse("그룹방 만들어줘 이름은 나자릭"),
            Some(SetupCommand::CreateRoom { name: "나자릭".into() }));
    }
