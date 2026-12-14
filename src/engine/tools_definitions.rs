//! Tool catalog definitions handed to the model. Schema order is
//! byte-stable (sorted by name) for prefix-cache discipline.
use serde_json::{json, Value};

/// OpenAI-style tool definitions handed to the model.
pub fn definitions() -> Vec<Value> {
    let object = |properties: Value, required: Vec<&str>| {
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        })
    };
    let text = |description: &str| json!({ "type": "string", "description": description });

    let mut definitions = vec![
        tool("workspace_list", "List files and folders in the workspace", object(json!({"path": text("Relative folder path")}), vec![])),
        tool("workspace_read", "작업 공간의 UTF-8 파일을 기본 8000자씩 읽습니다. partial이면 전체 파일이 아니므로 nextOffset으로 이어 읽거나 필요한 줄 범위를 조회하십시오.", object(json!({"path": text("Relative file path"), "offset":json!({"type":"integer","minimum":0,"description":"문자 단위 시작 위치; 다음 페이지는 nextOffset 사용"}), "maxChars":json!({"type":"integer","minimum":1,"maximum":16000})}), vec!["path"])),
        tool("workspace_read_range", "Read only a line range from a workspace file. Use the line numbers from the repository index instead of reading a large file end to end.", object(json!({"path": text("Relative file path"), "startLine": json!({"type":"integer","minimum":1}), "endLine": json!({"type":"integer","minimum":1, "description":"Inclusive end line; at most 400 lines are returned"})}), vec!["path","startLine"])),
        tool("workspace_git_status","Inspect Git changes in the current workspace without running a shell",object(json!({}),vec![])),
        tool("workspace_git_diff","Inspect the current workspace patch without shell hooks or external diff helpers",object(json!({}),vec![])),
        tool("code_search", "Search the persistent repository index for file paths, symbols and line numbers. Use this before reading a large file.", object(json!({"query": text("Function, type, path or keyword fragment"), "limit": json!({"type":"integer","minimum":1,"maximum":50})}), vec!["query"])),
        tool("workspace_replace_range", "Replace a previously read inclusive line range with newText only. Use startLine/endLine and sourceSha256 returned by workspace_read_range; old text is not required.", object(json!({"path": text("Relative file path"), "startLine": json!({"type":"integer","minimum":1}), "endLine": json!({"type":"integer","minimum":1,"description":"Inclusive line number; at most 120 lines"}), "newText": text("Replacement lines (without old source text)"), "expectedSha256": text("Exact sourceSha256 from the successful prior read")}), vec!["path","startLine","endLine","newText","expectedSha256"])),
        tool("workspace_replace", "Replace one exact block in a workspace file without resending the whole file (approval required). oldText must occur exactly once.", object(json!({"path": text("Relative file path"), "oldText": text("Exact existing text to replace; must occur exactly once"), "newText": text("Replacement text"), "expectedSha256": text("Optional SHA-256 observed before editing")}), vec!["path","oldText","newText"])),
        tool("workspace_write", "Write a UTF-8 file inside the workspace (approval required)", object(json!({"path": text("Relative file path"), "content": text("UTF-8 content")}), vec!["path", "content"])),
        tool("file_list", "List any folder on this computer using an absolute path", object(json!({"path": text("Absolute folder path")}), vec!["path"])),
        tool("file_read", "절대 경로의 UTF-8 파일을 기본 8000자씩 읽습니다. partial이면 전체 파일이 아니므로 nextOffset으로 이어 읽거나 필요한 줄 범위를 조회하십시오.", object(json!({"path": text("Absolute file path"), "offset":json!({"type":"integer","minimum":0,"description":"문자 단위 시작 위치; 다음 페이지는 nextOffset 사용"}), "maxChars":json!({"type":"integer","minimum":1,"maximum":16000})}), vec!["path"])),
        tool("file_write", "Create or overwrite any file using an absolute path (approval required)", object(json!({"path": text("Absolute file path"), "content": text("UTF-8 content")}), vec!["path", "content"])),
        tool("shell_exec", "Run a shell command on this computer and return stdout/stderr (approval required)", object(json!({"command": text("Shell command line"), "cwd": text("Optional absolute working directory")}), vec!["command"])),
        tool("terminal_exec", "Run an executable with an argument array without a shell (approval required)", object(json!({"command": text("Executable"), "args": json!({"type": "array", "items": {"type": "string"}})}), vec!["command"])),
        tool("web_search", "Search the public web for current information", object(json!({"query": text("Search query")}), vec!["query"])),
        tool("http_fetch","웹페이지 읽기",object(json!({"url":text("공개 웹페이지 주소"),"startChar":{"type":"integer","minimum":0},"maxChars":{"type":"integer","minimum":512,"maximum":16000}}),vec!["url"])),
        tool("memory_store", "Save a grounded memory for this agent. Quote the user's exact words; invented facts are rejected. Shared memories are managed by the user.", object(json!({"text": text("Fact to remember, maximum 1600 characters"), "evidenceQuote": text("Exact quote from the current user message supporting the fact"), "sourceMessageId": text("Optional earlier source message ID"), "type": json!({"type":"string","enum":["fact","preference","decision","procedure","lesson"]}), "key": text("Optional stable fact key; a new value replaces the previous value for this key"), "scope": json!({"type":"string","enum":["agent"]})}), vec!["text", "evidenceQuote"])),
        tool("memory_search", "Find saved knowledge relevant to a topic", object(json!({"query": text("Search query")}), vec!["query"])),
        tool("skill_view", "Load an enabled skill's original instructions on demand by exact skill ID or name; page large skills by startLine", object(json!({"id": text("Enabled skill ID or exact name from the skill index"),"startLine":json!({"type":"integer","minimum":1}),"maxLines":json!({"type":"integer","minimum":1,"maximum":160})}), vec!["id"])),
        tool("skill_manage", "스킬 관리. 자가 작성 스킬 활성화는 promote로만 가능하며 출처 궤적·결정론 검증·held-out 과제 2개 이상·작성자와 다른 판정자가 필요합니다.", object(json!({
            "action":{"type":"string","enum":["list","install","enable","disable","promote"]},
            "query":text("찾을 이름"),"repository":text("저장소 HTTPS 주소"),
            "path":text("저장소 안의 스킬 폴더"),"id":text("설정할 스킬 ID"),
            "evidence":json!({"type":"object","description":"promote 증거: trajectoryIds, verifierPassed, heldOut[{taskId,usedInAuthoring,successWithSkill,successWithoutSkill}], moduleCount, judgeId","properties":{"trajectoryIds":{"type":"array","items":{"type":"string"}},"verifierPassed":{"type":"boolean"},"heldOut":{"type":"array","items":{"type":"object"}},"moduleCount":{"type":"integer","minimum":1,"maximum":3},"judgeId":{"type":"string"}}})
        }),vec!["action"])),
        tool("delegate_task", "Delegate a self-contained task to another agent and optionally wait for its result", object(json!({
            "agentId": text("Target agent id"),
            "prompt": text("Task instructions"),
            "wait": json!({"type":"boolean","description":"Wait for completion (default true)"}),
            "timeoutSeconds": json!({"type":"number","description":"5-300 seconds"}),
            "budget": json!({"type":"integer","minimum":1,"description":"Child allowance in the parent budget unit (tokens or USD micros)"}),
            "readOnly":json!({"type":"boolean","description":"Constrain the worker to observational tools"}),
            "isolatedWorktree":json!({"type":"boolean","description":"Use an independent Git worktree and enforced shell sandbox; integrate explicitly with task_integrate"}),
            "externalRuntime":json!({"type":"string","enum":["codex","claude","qwen","codex-app-server","qwen-acp"],
                "description":"Optional external agent inspector (not a model provider). Requires inspection profile and isolatedWorktree. Runs with read-only CLI permissions; its internal actions are not native tool receipts."}),
            "resumeFromJobId":json!({"type":"string","description":"Explicitly continue a completed, same-owner external inspection worker's CLI session. Requires externalRuntime, inspection and isolatedWorktree. Reuses its clean project-scoped read-only checkout; never resumes a crashed or uncertain call."}),
            "dependsOnJobIds":json!({"type":"array","maxItems":16,
                "items":{"type":"string"},"description":"Earlier sibling delegated job IDs from the same parent session. Queued child starts only after all prerequisites are durably completed and any isolated patches are frozen."}),
            "profile": json!({"type":"string","enum":["general","inspection","implementation","verification"],
                "description":"2026 role-scoped child task: inspection is read-only; implementation and verification require isolatedWorktree; verification admits only a sandboxed Cargo test runner and observational tools"})
        }), vec!["agentId", "prompt"])),
        tool("team_execute","Autonomously split a goal, assign existing agents, execute a bounded Lead/Worker DAG, and collect graded evidence. Parallelism is decided by a runtime gate from step tags: sequential work runs single-threaded, independent verifiable work fans out (hard cap 3), unverifiable work needs a verification step by another agent. Every step needs a complete brief (empty fields refuse launch) and declared writes; two steps must never write the same path. Optional steps avoid a separate planner call. Code changes are staged until approved team_integrate.",object(json!({
            "goal":text("Team objective, 1-4000 bytes"),
            "scope":json!({"type":"string","enum":["simple","compare","large"],
                "description":"Effort scale: simple=1 worker, compare=2-4, large=cap. Inferred from step count when omitted."}),
            "steps":json!({"type":"array","maxItems":8,"items":{
                "type":"object","additionalProperties":false,
                "properties":{"id":{"type":"string"},"agentId":{"type":"string"},
                    "profile":{"type":"string","enum":["general","inspection","implementation","verification"]},
                    "prompt":{"type":"string"},"dependsOn":{"type":"array","maxItems":4,
                        "items":{"type":"string"}},"externalRuntime":{"type":"string",
                        "enum":["codex","claude","qwen","codex-app-server","qwen-acp"]},
                    "sequential":{"type":"boolean","description":"Reasoning depends on the previous step result; forces single-thread."},
                    "independent":{"type":"boolean"},"verifiable":{"type":"boolean",
                        "description":"A deterministic check exists for this step."},
                    "toolCount":{"type":"integer","minimum":0,"maximum":200},
                    "writes":{"type":"array","items":{"type":"string"},
                        "description":"Every path this step may write. Overlap with another step rejects the plan."},
                    "brief":{"type":"object","additionalProperties":false,
                        "properties":{"goal":{"type":"string"},"outputFormat":{"type":"string"},
                            "toolGuidance":{"type":"string"},"boundaries":{"type":"string"},
                            "termination":{"type":"string","description":"Observable done condition."},
                            "budget":{"type":"object","additionalProperties":false,
                                "properties":{"tokens":{"type":"integer","minimum":1},
                                    "seconds":{"type":"integer","minimum":1},
                                    "toolCalls":{"type":"integer","minimum":1}},
                                "required":["tokens","seconds","toolCalls"]}},
                        "required":["outputFormat","toolGuidance","boundaries","termination","budget"]},
                    "remoteWorker":{"type":"boolean",
                        "description":"Send this general research step to remote SDK worker; requires allowRemoteWorkers."}},
                "required":["id","prompt","brief"]},
                "description":"Optional concrete Lead-authored DAG. Omit to let Lead model generate a validated plan."}),
            "allowRemoteWorkers":json!({"type":"boolean",
                "description":"Explicit opt-in for remote SDK research workers, whose reports require owner review."}),
            "wait":json!({"type":"boolean","description":"기본 true: 최대 60초 동안 실제 팀 결과를 기다립니다. false는 예약 직후 반환합니다."}),
            "maxParallel":json!({"type":"integer","minimum":1,"maximum":3,
                "description":"Requested concurrency; the gate may lower it."}),
            "workerBudget":json!({"type":"integer","minimum":1})
        }),vec!["goal"])),
        tool("team_integrate","Integrate all verified isolated implementation patches of a completed team in deterministic order, after the normal mutation approval (approval required)",object(json!({"jobId":text("Completed Lead team job ID")}),vec![crate::fields::identity::JOB_ID])),
        tool("task_integrate","Integrate a completed isolated child patch into this parent workspace (approval required)",object(json!({"jobId":text("Completed child job id")}),vec![crate::fields::identity::JOB_ID])),
        tool("task_plan","Read or rewrite this delegated job's own task memo (plan.md). Refine the request, acceptance criteria and steps before starting; record every requirement change while you work.",object(json!({
            "action":{"type":"string","enum":["read","write"]},
            "content":text("Full markdown content for action=write")
        }),vec!["action"])),
        tool("goal_start","Register a long-running objective as a durable goal. The goal loop continues it round after round until goal_finish closes it or an owner approval blocks it. Re-registering the same open goal returns the existing one.",object(json!({"goal":text("Objective statement, 1-4000 characters")}),vec!["goal"])),
        tool("goal_status","List this session's goals with status (open/done/blocked), round counters, and the last round summary",object(json!({}),vec![])),
        tool("goal_finish","Close one of this session's goals: \"done\" when the objective is fully met, \"blocked\" when owner input is required to proceed",object(json!({"goalId":text("Goal id from goal_start or goal_status"),"status":json!({"type":"string","enum":["done","blocked"]}),"note":text("Optional closing summary, max 2000 characters")}),vec!["goalId","status"])),
        tool("task_status", "Check a delegated task's status or its parent-scoped Lead/Worker DAG", object(json!({"jobId": text("Job id"),"includeTeam":json!({"type":"boolean","description":"Include the sibling task DAG with status and dependency edges but no raw prompts"}),"waitSeconds":json!({"type":"integer","minimum":0,"maximum":60,"description":"완료 이벤트를 기다릴 최대 초. 실행 중이면 30~60으로 기다려 반복 모델 조회를 피합니다. 기본 0."})}), vec![crate::fields::identity::JOB_ID])),
        tool("account_status", "List OAuth accounts connected to DOMINION", object(json!({}), vec![])),
        tool("browser_control", "Control a local Chrome/Chromium window: open pages, observe text, dialogs and interactive elements, click, type, press keys and capture screenshots (approval required). Clicks hit-test the element first and are sent as real pointer events at its coordinates, so a covered or disabled control is reported instead of silently ignored; typing goes through native input events, so SPA forms (Angular/React/Lit) register the change and enable their save buttons. With profile \"user\" it uses the operator's real Chrome profile so existing logins carry over; the default \"managed\" profile is isolated.", object(json!({
            "action": json!({"type": "string", "enum": ["status", "open", "observe", "click", "type", "press", "screenshot", "close", "login"]}),
            "profile": json!({"type": "string", "description": "managed: isolated DOMINION profile (default). user: the operator's real Chrome profile — only on explicit request. Or a named session profile id (e.g. gmail) the human logged into; it only opens its own origin. Use action login with a named profile and url to open the sign-in page for the human."}),
            "url": text("URL to open"),
            "index": json!({"type": "number", "description": "Element index returned by observe; a stale index is reported rather than re-pointed at another control"}),
            "text": text("Text to type into the indexed element"),
            "clear": json!({"type": "boolean", "description": "type: replace the field's text (default true). false keeps it and appends at the caret"}),
            "submit": json!({"type": "boolean", "description": "type: press Enter after typing (default false)"}),
            "blur": json!({"type": "boolean", "description": "type: blur the field afterwards so change handlers commit (default false)"}),
            "key": text("Key to press: Enter, Escape, Tab, Backspace, Delete, Home, End, PageUp, PageDown, ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Space"),
            "modifiers": json!({"type": "array", "maxItems": 4, "items": {"type": "string", "enum": ["ctrl", "alt", "shift", "meta"]}, "description": "Keys held while pressing, e.g. [\"ctrl\"] for ctrl+a"}),
            "label": text("Element label from observe (used for takeover detection and script promotion)"),
            "expect": json!({"type": "object", "description": "Expected state change verified after click/type/press. Default: state_changed. kind none records the action as unverified.", "properties": {"kind": {"type": "string", "enum": ["state_changed", "text_contains", "url_contains", "element_appears", "none"]}, "value": {"type": "string"}}})
        }), vec!["action"])),
        tool("computer", "Operate this computer directly like a person would (approval required). Only user-approved apps may be manipulated: a mutating action against an unapproved app fails with CONSENT_REQUIRED naming the app — ask the user, then record their decision with consent_decide (remember=true persists it, the 결정 저장 checkbox). Prefer the accessibility path: snapshot lists interactive elements with refs and owning apps, then click/type by ref (or label+app) acts on the element itself. Raw coordinates are the fallback and must name the target app: pass x/y+app alongside a ref/label to demote if the element vanished, or use screenshot + coordinates on unfamiliar screens. Use status first to learn which surfaces this machine exposes.", object(json!({
            "action": json!({"type": "string", "enum": ["status", "snapshot", "screenshot", "click", "double_click", "move", "type", "key", "scroll", "consent_status", "consent_decide", "consent_revoke"]}),
            "ref": text("Element ref from snapshot, e.g. g1:e0 (click, type). Preferred over coordinates; its owning app is consent-checked automatically"),
            "app": text("Target application name: snapshot filter, consent subject, and required declaration for coordinate/key/scroll actions"),
            "x": json!({"type": "integer", "minimum": 0, "description": "Screen x coordinate in physical pixels (click, double_click, move); with ref/label it is the demotion fallback"}),
            "y": json!({"type": "integer", "minimum": 0, "description": "Screen y coordinate in physical pixels (click, double_click, move); with ref/label it is the demotion fallback"}),
            "button": json!({"type": "string", "enum": ["left", "right", "middle"], "description": "Mouse button; defaults to left"}),
            "text": text("Text to type (type action); with ref/label it sets the element value"),
            "key": text("Key name: Enter, Escape, Tab, ArrowUp/Down/Left/Right, Home, End, PageUp/PageDown, Backspace, Delete, Insert, Space, F1-F20, a-z, 0-9, VolumeUp/Down/Mute, PlayPause"),
            "modifiers": json!({"type": "array", "maxItems": 3, "items": {"type": "string", "enum": ["ctrl", "alt", "shift", "win"]}, "description": "Modifier keys held while pressing key, e.g. [\"ctrl\",\"shift\"] for ctrl+shift+tab"}),
            "delta": json!({"type": "integer", "description": "Scroll notches; positive scrolls down, negative up (scroll action)"}),
            "label": text("Element label to ground against a fresh snapshot when no ref is known, e.g. 저장 버튼 (click, type; pass app too). Credential fields hand over to the human"),
            "decision": json!({"type": "string", "enum": ["allow", "deny"], "description": "consent_decide: the user's decision for the app"}),
            "remember": json!({"type": "boolean", "description": "consent_decide: 결정 저장 — true persists the decision across restarts, false keeps it for this session only"}),
        }), vec!["action"])),
        tool("github_repositories","Discover connected-account repositories before selecting a file and committing edits",object(json!({
            "query":text("Optional owner or repository name fragment, max 100 characters"),
            "page":json!({"type":"integer","minimum":1,"maximum":10}),
            "writableOnly":json!({"type":"boolean","description":"Only show repositories with push permission"})
        }),vec![])),
        tool("github_api", "Call the GitHub REST API as the connected account. Write methods require approval (approval required)", object(json!({"method": json!({"type": "string", "enum": ["GET", "POST", "PATCH", "PUT", "DELETE"]}), "path": text("GitHub API path beginning with /"), "body": json!({"type": "object"})}), vec!["method", "path"])),
        tool("github_file_read","Read a GitHub repository file using the connected account; returns its exact content SHA for safe edits",object(json!({
            "owner":text("Repository owner"),"repo":text("Repository name"),
            "path":text("Repository-relative file path"),
            "branch":text("Branch or commit ref, default branch when omitted")
        }),vec!["owner","repo","path"])),
        tool("github_file_replace","Replace exactly one GitHub text block using a previously observed SHA. Commits and remotely verifies the change without resending the whole file (approval required)",object(json!({
            "owner":text("Repository owner"),"repo":text("Repository name"),
            "path":text("Repository-relative file path"),"branch":text("Explicit branch name"),
            "expectedSha":text("40-character SHA from github_file_read"),
            "oldText":text("Exact non-empty text that appears once in the file"),
            "newText":text("Replacement text, can be empty"),"message":text("Git commit message")
        }),vec!["owner","repo","path","branch","expectedSha","oldText","newText","message"])),
        tool("github_file_update","Update one GitHub repository file using an observed SHA, create a commit and re-read the remote file (approval required)",object(json!({
            "owner":text("Repository owner"),"repo":text("Repository name"),
            "path":text("Repository-relative file path"),
            "branch":text("Target branch name"),"expectedSha":text("SHA from github_file_read, required"),
            "content":text("Complete new UTF-8 file content"),
            "message":text("Git commit message")
        }),vec!["owner","repo","path","branch","expectedSha","content","message"])),
    ];
    definitions.extend(crate::engine::capability::definitions());
    // The computer tool runs on every desktop OS now: accessibility
    // snapshot/ref actions are cross-platform, raw coordinates demote
    // where a coordinate backend exists (Windows today). Status
    // reports which surfaces the machine actually exposes.
    // Prefix-cache discipline: tool schemas sit at the front of every
    // prompt, so their order must be byte-stable across sessions.
    definitions.sort_by(|a, b| {
        a["function"]["name"].as_str().unwrap_or("")
            .cmp(b["function"]["name"].as_str().unwrap_or(""))
    });
    definitions
}

fn tool(name: &str, description: &str, parameters: Value) -> Value {
    static CATALOG: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let catalog=CATALOG.get_or_init(||serde_json::from_str(include_str!("../../assets/tool-catalog.ko.json")).expect("도구 설명 형식 오류"));
    let description=catalog[name]["description"].as_str().unwrap_or(description);
    json!({
        "type": "function",
        "function": { "name": name, "description": description, "parameters": parameters }
    })
}
