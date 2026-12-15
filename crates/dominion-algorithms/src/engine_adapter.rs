//! Stage H engine adapter (blueprint §2.8, search round 5 §1-3,
//! latest-realworld §2/§5/§8/§12).
//!
//! Engines are not built here; they are swapped behind an OpenAI-compatible
//! adapter. This module is the decision core for that swap:
//! - hardware-aware fit computed per part (body / lookup table / MTP head /
//!   vision projector / KV cache), never as one total, because a PLE/Engram
//!   table is lookup weight that can live on SSD while experts live in RAM;
//! - capability declarations (effort/thinking preservation, tool parser,
//!   prefix cache, speculative decoding) with no model-name hard-coding;
//! - a license registry graded green/yellow/red where `unknown` is excluded
//!   from the default list, not treated as permission;
//! - the five-stage promotion gate L0..L4 that a new engine/model must pass
//!   before it may sit in the lead seat;
//! - speed claims that always carry their conditions. A bare tok/s number,
//!   or an aggregate number presented as single-stream, is rejected.

/// Roofline efficiency used for pre-install speed estimates (llmfit pattern,
/// round 5 §2.1). Estimates carry a ±30% band and are replaced by measured
/// values after install; they are never presented as measurements.
pub const ESTIMATE_EFFICIENCY: f64 = 0.55;
pub const ESTIMATE_ERROR_BAND: f64 = 0.30;
/// Speculative depth default. Depth 2 beat 1 and 3/4 were slower in the
/// round-5 measurements; deeper needs own measured evidence.
pub const SPECULATIVE_DEFAULT_DEPTH: u32 = 2;
/// Safety margin added on top of the part sum before a fit verdict.
pub const FIT_SAFETY_MARGIN: f64 = 0.08;
/// Korean lead-seat gate (round 13 §1.1): hanja/kana leakage in Korean
/// prose, as a fraction of non-space characters. Measured basis: a
/// Korean-correct model still leaked hanja into Korean writing; with a
/// script penalty the leak was 0 in 6,499 chars. Accuracy alone does not
/// pass this gate — leakage must be measured and stay at/below this.
pub const MAX_SCRIPT_LEAK_RATE: f64 = 0.001;
/// Splash-class experimental engines declare their own floor; this is
/// the measured/official minimum unified memory for that class
/// (round 13 §2.2: 36GB minimum, 48GB recommended, self-reported
/// speeds). Below the floor the engine is never a default.
pub const EXPERIMENTAL_MIN_UNIFIED_BYTES: u64 = 36 * 1024 * 1024 * 1024;

/// Count hanja (CJK unified) + kana characters in Korean output.
/// Returns (leaked, non-space total, rate). Hangul, latin, digits and
/// punctuation are not leakage.
pub fn script_leak_rate(text: &str) -> (usize, usize, f64) {
    let mut leaked = 0usize;
    let mut total = 0usize;
    for ch in text.chars() {
        if ch.is_whitespace() { continue; }
        total += 1;
        let cp = ch as u32;
        if (0x4E00..=0x9FFF).contains(&cp)      // CJK unified (hanja)
            || (0x3400..=0x4DBF).contains(&cp)  // CJK ext A
            || (0x3040..=0x30FF).contains(&cp)  // hiragana + katakana
        { leaked += 1; }
    }
    let rate = if total == 0 { 0.0 } else { leaked as f64 / total as f64 };
    (leaked, total, rate)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HardwareProfile {
    pub total_ram_bytes: u64,
    pub available_ram_bytes: u64,
    pub swap_used_bytes: u64,
    /// Discrete GPU VRAM (0 when none / unified memory).
    pub gpu_vram_bytes: u64,
    pub gpu_vram_free_bytes: u64,
    pub unified_memory: bool,
    /// macOS `recommendedMaxWorkingSetSize` when the platform reports it.
    pub mac_working_set_bytes: Option<u64>,
    pub memory_bandwidth_gbps: Option<f64>,
    pub cpu_cores: u32,
    pub disk_free_bytes: u64,
    pub on_battery: bool,
}

impl HardwareProfile {
    /// Memory a model may actually plan against. On unified-memory Macs the
    /// whole RAM is not available to the GPU: roughly 2/3 up to 32GiB and
    /// 3/4 above it (round 5 §2.1), unless the OS reports the real cap.
    pub fn unified_usable_bytes(&self) -> u64 {
        if let Some(cap) = self.mac_working_set_bytes.filter(|v| *v > 0) {
            return cap.min(self.total_ram_bytes.max(cap));
        }
        const GIB: u64 = 1024 * 1024 * 1024;
        if self.total_ram_bytes <= 32 * GIB {
            self.total_ram_bytes / 3 * 2
        } else {
            self.total_ram_bytes / 4 * 3
        }
    }

    /// Fast-memory budget for resident weights + KV.
    pub fn fast_budget_bytes(&self) -> u64 {
        if self.unified_memory {
            self.unified_usable_bytes()
        } else if self.gpu_vram_bytes > 0 {
            // Plan against what is free now, not the nameplate total.
            if self.gpu_vram_free_bytes > 0 {
                self.gpu_vram_free_bytes
            } else {
                self.gpu_vram_bytes
            }
        } else {
            self.available_ram_bytes
        }
    }

    /// System-RAM budget for offloaded experts. On unified memory this is
    /// the same pool as the fast budget, so callers must not add both.
    pub fn ram_budget_bytes(&self) -> u64 {
        if self.unified_memory {
            self.unified_usable_bytes()
        } else {
            self.available_ram_bytes
        }
    }
}

/// One checkpoint as a package, not one file (latest-realworld §12):
/// body, lookup table, draft/MTP head and vision projector are separate
/// parts with separate placement rules.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelPackage {
    pub id: String,
    pub body_bytes: u64,
    /// PLE/Engram lookup table. Zero when the model has none.
    pub table_bytes: u64,
    pub mtp_bytes: u64,
    pub vision_bytes: u64,
    /// Bytes read per decoded token (active experts, not total size).
    /// Memory is sized by the total; speed is sized by this.
    pub active_bytes_per_token: u64,
    pub layers: u32,
    pub kv_heads: u32,
    pub head_dim: u32,
    /// Bytes per KV element (K q8_0 / V q4_0 averages 0.75; K q4 is banned
    /// by measurement, so values below that are flagged, not silently used).
    pub kv_bytes_per_element: f64,
    /// Engine-reported KV bytes per token for MLA/hybrid layouts where the
    /// dense formula does not apply. Overrides the formula when present.
    pub kv_bytes_per_token_override: Option<u64>,
    pub quant_bits: f64,
    pub thinking_capable: bool,
}

impl ModelPackage {
    pub fn total_bytes(&self) -> u64 {
        self.body_bytes
            .saturating_add(self.table_bytes)
            .saturating_add(self.mtp_bytes)
            .saturating_add(self.vision_bytes)
    }

    /// KV cache ≈ 2 × layers × kv_heads × head_dim × bytes × context ×
    /// concurrent requests (round 5 §2.2).
    pub fn kv_cache_bytes(&self, context_tokens: u64, concurrent: u32) -> u64 {
        if let Some(per_token) = self.kv_bytes_per_token_override {
            return per_token
                .saturating_mul(context_tokens)
                .saturating_mul(concurrent.max(1) as u64);
        }
        let per_token = 2.0
            * self.layers as f64
            * self.kv_heads as f64
            * self.head_dim as f64
            * self.kv_bytes_per_element;
        (per_token * context_tokens as f64 * concurrent.max(1) as f64) as u64
    }

    /// Sub-3-bit packs collapse on code/math and can loop in thinking mode
    /// (latest-realworld §8). They are emergency-only, never a default and
    /// never the representative speed.
    pub fn quant_warning_ko(&self) -> Option<&'static str> {
        if self.quant_bits > 0.0 && self.quant_bits < 3.0 {
            Some("2비트급 압축은 비상용입니다. 코드·수학 품질이 먼저 무너질 수 있어 기본값으로 쓰지 않습니다.")
        } else if self.kv_bytes_per_element > 0.0 && self.kv_bytes_per_element < 0.75 {
            Some("KV 캐시 압축이 측정 기준(K q8/V q4)보다 공격적입니다. 품질 하락을 먼저 확인해야 합니다.")
        } else {
            None
        }
    }
}

/// What a given engine can do with the parts. The same model fits or not
/// depending on the engine, so recommendation is model × engine × setting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnginePlacementCaps {
    pub engine_id: String,
    /// Lookup table may stay on SSD and be read row-wise (Strata/oMLX).
    pub table_on_ssd: bool,
    /// Experts may be offloaded to system RAM (`--n-cpu-moe` style).
    pub experts_in_ram: bool,
    /// Fraction of the body that is expert weight eligible for RAM offload.
    pub expert_fraction: f64,
    /// Dedicated fork / custom kernels required: experimental grade only.
    pub requires_dedicated_fork: bool,
    /// Experimental grade (round 13 §2.2, Splash class): self-reported
    /// speeds, never the default choice, never on a below-floor profile.
    pub experimental: bool,
    /// Declared minimum unified/total memory for this engine (0 = none).
    pub min_memory_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FitGrade {
    Impossible,
    Tight,
    Fit,
    Roomy,
}

impl FitGrade {
    pub fn label_ko(self) -> &'static str {
        match self {
            FitGrade::Impossible => "불가",
            FitGrade::Tight => "빠듯",
            FitGrade::Fit => "적합",
            FitGrade::Roomy => "여유",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacementPlan {
    pub fast_bytes: u64,
    pub ram_bytes: u64,
    pub ssd_bytes: u64,
    pub kv_bytes: u64,
    pub context_tokens: u64,
    pub concurrent: u32,
    pub grade: FitGrade,
    pub reasons_ko: Vec<String>,
}

/// Placement plan, not a total comparison. Decided before download:
/// telling the user OOM after tens of GB is a product failure.
pub fn placement_plan(
    hw: &HardwareProfile,
    model: &ModelPackage,
    caps: &EnginePlacementCaps,
    context_tokens: u64,
    concurrent: u32,
) -> PlacementPlan {
    let kv = model.kv_cache_bytes(context_tokens, concurrent);
    let mut reasons = Vec::new();
    let expert_bytes = (model.body_bytes as f64 * caps.expert_fraction.clamp(0.0, 1.0)) as u64;
    let resident_body = model.body_bytes - expert_bytes;

    let mut fast = resident_body
        .saturating_add(model.mtp_bytes)
        .saturating_add(model.vision_bytes)
        .saturating_add(kv);
    let mut ram = 0u64;
    let mut ssd = 0u64;

    if expert_bytes > 0 {
        if caps.experts_in_ram && !hw.unified_memory {
            ram = ram.saturating_add(expert_bytes);
            reasons.push("전문가 가중치는 시스템 메모리에 두고 나머지만 그래픽 메모리에 올립니다.".into());
        } else {
            fast = fast.saturating_add(expert_bytes);
            if caps.experts_in_ram && hw.unified_memory {
                reasons.push("통합 메모리라 전문가를 따로 빼도 같은 메모리 풀을 씁니다.".into());
            }
        }
    }
    if model.table_bytes > 0 {
        if caps.table_on_ssd {
            ssd = ssd.saturating_add(model.table_bytes);
            reasons.push("조회 표는 SSD에 두고 토큰마다 필요한 행만 읽습니다.".into());
        } else if caps.experts_in_ram && !hw.unified_memory {
            ram = ram.saturating_add(model.table_bytes);
            reasons.push("이 엔진은 조회 표를 SSD에 둘 수 없어 시스템 메모리에 올립니다.".into());
        } else {
            fast = fast.saturating_add(model.table_bytes);
            reasons.push("이 엔진은 조회 표를 분리 배치할 수 없어 통째로 올려야 합니다.".into());
        }
    }
    if caps.requires_dedicated_fork {
        reasons.push("전용 포크·전용 커널이 필요한 조합이라 실험 등급으로만 둡니다.".into());
    }
    if hw.on_battery {
        reasons.push("배터리·절전 상태에서는 계획보다 느려질 수 있습니다.".into());
    }
    if let Some(warning) = model.quant_warning_ko() {
        reasons.push(warning.into());
    }

    let fast_budget = hw.fast_budget_bytes();
    let ram_budget = hw.ram_budget_bytes();
    let with_margin = |bytes: u64| (bytes as f64 * (1.0 + FIT_SAFETY_MARGIN)) as u64;
    let grade = if fast_budget == 0 || with_margin(fast) > fast_budget || with_margin(ram) > ram_budget {
        FitGrade::Impossible
    } else if fast as f64 > fast_budget as f64 * 0.85 || ram as f64 > ram_budget as f64 * 0.85 {
        FitGrade::Tight
    } else if fast as f64 <= fast_budget as f64 * 0.6 && ram as f64 <= ram_budget as f64 * 0.6 {
        FitGrade::Roomy
    } else {
        FitGrade::Fit
    };
    if grade == FitGrade::Impossible {
        reasons.push(format!(
            "필요한 빠른 메모리 {}바이트가 쓸 수 있는 {}바이트를 넘습니다.",
            with_margin(fast),
            fast_budget
        ));
    }
    PlacementPlan {
        fast_bytes: fast,
        ram_bytes: ram,
        ssd_bytes: ssd,
        kv_bytes: kv,
        context_tokens,
        concurrent,
        grade,
        reasons_ko: reasons,
    }
}

/// What was being generated. Speculative-decoding gain depends on it
/// so strongly (round 13 §2.2: ~1.3x Korean prose vs ~8x JSON on the
/// same engine) that a speed claim without it is rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    KoreanProse,
    EnglishProse,
    Code,
    Json,
}

impl OutputKind {
    pub fn label_ko(self) -> &'static str {
        match self {
            OutputKind::KoreanProse => "한국어 산문",
            OutputKind::EnglishProse => "영어 산문",
            OutputKind::Code => "코드",
            OutputKind::Json => "JSON",
        }
    }
    pub fn parse(value: &str) -> Option<OutputKind> {
        match value {
            "korean_prose" | "korean" => Some(OutputKind::KoreanProse),
            "english_prose" | "english" => Some(OutputKind::EnglishProse),
            "code" => Some(OutputKind::Code),
            "json" => Some(OutputKind::Json),
            _ => None,
        }
    }
}

/// A speed number is only honest with its conditions attached.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeedClaim {
    /// Required condition (round 13): no output kind, no display.
    pub output_kind: Option<OutputKind>,
    pub tok_per_sec: f64,
    pub low: f64,
    pub high: f64,
    pub context_tokens: u64,
    pub concurrent: u32,
    /// Aggregate across concurrent requests. Never shown as single-stream.
    pub aggregate: bool,
    pub measured: bool,
    pub acceptance_rate: Option<f64>,
    pub source_ko: String,
}

impl SpeedClaim {
    pub fn label_ko(&self) -> String {
        let kind = if self.aggregate {
            format!("동시 {}개 합산", self.concurrent)
        } else {
            "한 개씩".to_string()
        };
        let basis = if self.measured { "실측" } else { "추정" };
        let acceptance = self
            .acceptance_rate
            .map(|rate| format!(", 추측 수락률 {:.0}%", rate * 100.0))
            .unwrap_or_default();
        format!(
            "초당 약 {:.0}토큰({:.0}~{:.0}, {}, {}, 컨텍스트 {}토큰, {}{}, {})",
            self.tok_per_sec,
            self.low,
            self.high,
            self.output_kind.map(|k| k.label_ko()).unwrap_or("출력 종류 미표기"),
            kind,
            self.context_tokens,
            basis,
            acceptance,
            self.source_ko
        )
    }

    /// Reject claims that would mislead: no conditions, aggregate dressed
    /// as single, or speculative speed without an acceptance rate.
    pub fn validate(&self, speculative: bool) -> Result<(), String> {
        if self.tok_per_sec <= 0.0 || self.context_tokens == 0 || self.source_ko.trim().is_empty() {
            return Err("속도 숫자는 조건(컨텍스트·동시 개수·출처) 없이 표시할 수 없습니다.".into());
        }
        if self.output_kind.is_none() {
            return Err("속도 숫자는 출력 종류(한국어 산문/영어/코드/JSON) 없이 표시할 수 없습니다. 추측 디코딩 이득은 출력 종류마다 다릅니다.".into());
        }
        if self.aggregate && self.concurrent <= 1 {
            return Err("합산 속도를 한 개 속도처럼 표시할 수 없습니다.".into());
        }
        if speculative && self.acceptance_rate.is_none() {
            return Err("추측 디코딩 속도는 수락률을 같이 표시해야 합니다.".into());
        }
        Ok(())
    }
}

/// Pre-install roofline estimate: bandwidth ÷ bytes read per token.
/// Prefill is a different number and is never mixed into decode.
pub fn estimate_decode_speed(
    hw: &HardwareProfile,
    model: &ModelPackage,
    context_tokens: u64,
) -> Option<SpeedClaim> {
    let bandwidth = hw.memory_bandwidth_gbps.filter(|v| *v > 0.0)?;
    if model.active_bytes_per_token == 0 {
        return None;
    }
    let tok = bandwidth * 1e9 / model.active_bytes_per_token as f64 * ESTIMATE_EFFICIENCY;
    Some(SpeedClaim {
        // Roofline estimate is quoted for Korean prose, the output kind
        // where speculative gain is smallest; never as a JSON/code rate.
        output_kind: Some(OutputKind::KoreanProse),
        tok_per_sec: tok,
        low: tok * (1.0 - ESTIMATE_ERROR_BAND),
        high: tok * (1.0 + ESTIMATE_ERROR_BAND),
        context_tokens,
        concurrent: 1,
        aggregate: false,
        measured: false,
        acceptance_rate: None,
        source_ko: "메모리 대역폭 기준 추정, 설치 후 실측으로 교체".into(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeculativeKind {
    None,
    Mtp,
    Dflash,
    Dspark,
    Eagle,
    NGramLookup,
}

impl SpeculativeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SpeculativeKind::None => "none",
            SpeculativeKind::Mtp => "mtp",
            SpeculativeKind::Dflash => "dflash",
            SpeculativeKind::Dspark => "dspark",
            SpeculativeKind::Eagle => "eagle",
            SpeculativeKind::NGramLookup => "ngram_lookup",
        }
    }
    pub fn parse(value: &str) -> SpeculativeKind {
        match value {
            "mtp" => SpeculativeKind::Mtp,
            "dflash" | "dflash2" => SpeculativeKind::Dflash,
            "dspark" => SpeculativeKind::Dspark,
            "eagle" | "eagle3" => SpeculativeKind::Eagle,
            "ngram_lookup" | "prompt_lookup" => SpeculativeKind::NGramLookup,
            _ => SpeculativeKind::None,
        }
    }
}

/// Machine-readable capability declaration for one engine × model pair.
/// Effort/thinking handling and the tool parser are declared, never
/// hard-coded per model name in the harness.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CapabilityDeclaration {
    pub engine_id: String,
    pub engine_version: String,
    pub engine_checksum: String,
    pub model_id: String,
    pub distributor: String,
    pub model_hash: String,
    pub chat_template_hash: String,
    pub tool_parser: String,
    pub streaming: bool,
    pub usage_cached_tokens: bool,
    /// Allowed `reasoning_effort` values, declared per pair. Required:
    /// some models have no `medium` (4 levels only, round 13 §1.1), and
    /// a hard-coded value fails silently. Empty = incomplete declaration.
    pub effort_levels: Vec<String>,
    /// MTP/draft head file hash, pinned separately from the body hash.
    /// Required whenever speculative decoding uses a separate head.
    pub mtp_head_hash: String,
    /// Engine build actually installed (dotted/date version string).
    pub engine_build: String,
    /// Minimum engine build this head/checkpoint pair is valid on.
    /// A swapped head on an older build loads without warning and
    /// silently breaks quality (round 13 §1.1) — pair or refuse.
    pub engine_min_build: String,
    pub thinking_preserved: bool,
    pub prefix_cache: bool,
    pub cache_min_tokens: Option<u64>,
    pub cache_ttl_seconds: Option<u64>,
    pub cache_checked_on: String,
    pub speculative: SpeculativeKind,
    pub speculative_depth: u32,
    /// Own measured evidence that a depth above the default actually wins.
    pub speculative_depth_measured: bool,
    pub constrained_decoding: bool,
    pub context_window: u64,
}

impl Default for SpeculativeKind {
    fn default() -> Self {
        SpeculativeKind::None
    }
}

impl CapabilityDeclaration {
    /// Depth above the measured default is clamped unless this pair has
    /// its own measurement. Batch use can make speculation a loss, so the
    /// declaration also records the kind for runtime auto-off.
    pub fn effective_speculative_depth(&self) -> u32 {
        if self.speculative == SpeculativeKind::None {
            0
        } else if self.speculative_depth == 0 {
            SPECULATIVE_DEFAULT_DEPTH
        } else if self.speculative_depth > SPECULATIVE_DEFAULT_DEPTH
            && !self.speculative_depth_measured
        {
            SPECULATIVE_DEFAULT_DEPTH
        } else {
            self.speculative_depth
        }
    }

    /// Resolve a requested reasoning effort against the declared
    /// allowed values. Undeclared values are refused, never sent and
    /// never silently mapped to a neighbour.
    pub fn resolve_reasoning_effort(&self, requested: &str) -> Result<String, String> {
        if self.effort_levels.is_empty() {
            return Err("능력 선언에 reasoning_effort 허용값이 없어 요청을 보낼 수 없습니다.".into());
        }
        if self.effort_levels.iter().any(|level| level == requested) {
            Ok(requested.to_string())
        } else {
            Err(format!(
                "이 모델은 reasoning_effort '{requested}'를 받지 않습니다. 허용값: {}",
                self.effort_levels.join(", ")
            ))
        }
    }

    /// Head + engine-build pair check (round 13 §1.1). Returns the
    /// refusal reason when the pair is incomplete or the installed
    /// build predates the minimum the head requires.
    pub fn mtp_pair_refusal_ko(&self) -> Option<String> {
        let uses_head = self.speculative == SpeculativeKind::Mtp
            || !self.mtp_head_hash.trim().is_empty();
        if !uses_head {
            return None;
        }
        if self.mtp_head_hash.trim().is_empty() {
            return Some("MTP 헤드 해시가 본체와 분리 고정되지 않았습니다.".into());
        }
        if self.engine_min_build.trim().is_empty() || self.engine_build.trim().is_empty() {
            return Some("MTP 헤드와 쌍을 이루는 엔진 최소 빌드가 선언되지 않았습니다.".into());
        }
        if build_before(&self.engine_build, &self.engine_min_build) {
            return Some(format!(
                "엔진 빌드 {}는 이 MTP 헤드가 요구하는 최소 빌드 {}보다 오래됐습니다. 경고 없이 품질이 깨질 수 있어 로드를 거부합니다.",
                self.engine_build, self.engine_min_build
            ));
        }
        None
    }

    /// L0 completeness: missing required fields are a hard failure, not a
    /// silent quality downgrade.
    pub fn missing_required_ko(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if self.engine_version.trim().is_empty() || self.engine_checksum.trim().is_empty() {
            missing.push("엔진 버전·체크섬 고정");
        }
        if self.model_hash.trim().is_empty() {
            missing.push("모델 파일 해시");
        }
        if self.chat_template_hash.trim().is_empty() {
            missing.push("채팅 템플릿 해시");
        }
        if self.tool_parser.trim().is_empty() {
            missing.push("도구 호출 해석 방식");
        }
        if !self.streaming {
            missing.push("스트리밍 응답");
        }
        if !self.usage_cached_tokens {
            missing.push("캐시 적중 토큰 보고");
        }
        if self.prefix_cache && self.cache_checked_on.trim().is_empty() {
            missing.push("캐시 능력 확인 날짜");
        }
        if self.effort_levels.is_empty() {
            missing.push("reasoning_effort 허용값 목록");
        }
        if self.mtp_pair_refusal_ko().is_some() {
            missing.push("MTP 헤드 해시+엔진 최소 빌드 쌍");
        }
        missing
    }
}

/// Dotted/date build comparison: numeric segments compared in order
/// ("2026.12.07" > "2026.12.06", "b12780" > "b9000"). Non-numeric
/// segments compare lexically only as a tiebreak.
pub fn build_before(build: &str, minimum: &str) -> bool {
    let segments = |value: &str| -> Vec<(u64, String)> {
        value
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|part| !part.is_empty())
            .map(|part| {
                let digits: String = part.chars().filter(|c| c.is_ascii_digit()).collect();
                (digits.parse::<u64>().unwrap_or(0), part.to_string())
            })
            .collect()
    };
    let (a, b) = (segments(build), segments(minimum));
    for i in 0..a.len().max(b.len()) {
        let (an, atext) = a.get(i).cloned().unwrap_or_default();
        let (bn, btext) = b.get(i).cloned().unwrap_or_default();
        if an != bn { return an < bn; }
        if atext != btext && (an == 0 || bn == 0) { return atext < btext; }
    }
    false
}

// ---------------------------------------------------------------------------
// License registry (round 5 §3). The card tag is a hint; the LICENSE text
// hash is the binding record. `unknown`/`other` unconfirmed = red.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LicenseGrade {
    Red,
    Yellow,
    Green,
}

impl LicenseGrade {
    pub fn label_ko(self) -> &'static str {
        match self {
            LicenseGrade::Green => "녹색 · 상업 사용 가능",
            LicenseGrade::Yellow => "황색 · 조건 확인 필요",
            LicenseGrade::Red => "적색 · 기본 사용 제외",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LicenseRecord {
    pub model_id: String,
    pub revision: String,
    pub distributor: String,
    /// SPDX id from the LICENSE text itself.
    pub spdx: String,
    /// SPDX id claimed by the catalog tag, for mismatch detection.
    pub tag_spdx: String,
    pub license_text_hash: String,
    pub policy_text_hash: String,
    pub commercial_use: Option<bool>,
    pub redistribution: Option<bool>,
    pub derivative_distribution: Option<bool>,
    pub maas_restricted: bool,
    pub excluded_regions: Vec<String>,
    pub scale_threshold_ko: String,
    pub attribution_required: bool,
    pub gated: bool,
    pub consent_recorded: bool,
    /// safetensors / gguf / pickle. Pickle can execute code on load.
    pub format: String,
    /// Revision the grade was decided for; a new revision expires it.
    pub graded_revision: String,
}

impl LicenseRecord {
    pub fn grade(&self) -> (LicenseGrade, Vec<String>) {
        let mut reasons = Vec::new();
        let spdx = self.spdx.trim().to_ascii_lowercase();
        let tag = self.tag_spdx.trim().to_ascii_lowercase();
        if spdx.is_empty() || spdx == "unknown" || spdx == "other" {
            reasons.push("라이선스 원문을 확인하지 못했습니다. 확인 안 됨은 허용이 아닙니다.".into());
            return (LicenseGrade::Red, reasons);
        }
        if self.license_text_hash.trim().is_empty() {
            reasons.push("라이선스 원문 해시가 없어 판정을 고정할 수 없습니다.".into());
            return (LicenseGrade::Red, reasons);
        }
        if !tag.is_empty() && tag != "unknown" && tag != spdx {
            reasons.push("목록 태그와 라이선스 원문이 어긋납니다.".into());
            return (LicenseGrade::Red, reasons);
        }
        if self.format.eq_ignore_ascii_case("pickle") {
            reasons.push("불러올 때 코드가 실행될 수 있는 형식이라 기본 거부합니다.".into());
            return (LicenseGrade::Red, reasons);
        }
        if self.commercial_use == Some(false) {
            reasons.push("상업 사용이 금지된 모델입니다.".into());
            return (LicenseGrade::Red, reasons);
        }
        if !self.graded_revision.is_empty() && self.graded_revision != self.revision {
            reasons.push("모델 판본이 바뀌어 이전 판정이 만료됐습니다. 다시 확인하기 전에는 한 단계 낮춥니다.".into());
            return (LicenseGrade::Yellow, reasons);
        }
        let mut conditional = false;
        if self.attribution_required {
            conditional = true;
            reasons.push("이름 표기가 필요합니다.".into());
        }
        if self.maas_restricted {
            conditional = true;
            reasons.push("모델을 서비스로 재판매하는 데 제한이 있습니다.".into());
        }
        if !self.excluded_regions.is_empty() {
            conditional = true;
            reasons.push(format!("특정 지역 사용 불가: {}", self.excluded_regions.join(", ")));
        }
        if !self.scale_threshold_ko.trim().is_empty() {
            conditional = true;
            reasons.push(format!("회사 규모가 커지면 별도 계약: {}", self.scale_threshold_ko));
        }
        if self.gated && !self.consent_recorded {
            conditional = true;
            reasons.push("동의 기록이 없습니다. 동의한 약관 사본을 보관해야 합니다.".into());
        }
        if self.commercial_use.is_none() {
            conditional = true;
            reasons.push("상업 사용 가능 여부가 원문에서 확정되지 않았습니다.".into());
        }
        if conditional {
            return (LicenseGrade::Yellow, reasons);
        }
        if matches!(spdx.as_str(), "mit" | "apache-2.0" | "bsd-2-clause" | "bsd-3-clause") {
            reasons.push("상업 사용 가능합니다.".into());
            (LicenseGrade::Green, reasons)
        } else {
            reasons.push("자체 라이선스라 조건을 사람이 확인해야 합니다.".into());
            (LicenseGrade::Yellow, reasons)
        }
    }

    /// Red never appears in the default list and never takes the lead seat.
    pub fn default_listed(&self) -> bool {
        self.grade().0 != LicenseGrade::Red
    }
    pub fn lead_eligible(&self) -> bool {
        self.grade().0 != LicenseGrade::Red
    }
}

// ---------------------------------------------------------------------------
// Five-stage promotion gate (round 5 §1.2). Leaderboard scores are
// reference material; promotion is earned stage by stage, with the
// trajectory preserved and effect scoring kept separate from accuracy.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GateStage {
    L0Conformance,
    L1DeterministicTools,
    L2KoreanGolden,
    L3SpeedCacheMemory,
    L4Canary,
}

impl GateStage {
    pub const ALL: [GateStage; 5] = [
        GateStage::L0Conformance,
        GateStage::L1DeterministicTools,
        GateStage::L2KoreanGolden,
        GateStage::L3SpeedCacheMemory,
        GateStage::L4Canary,
    ];
    pub fn label_ko(self) -> &'static str {
        match self {
            GateStage::L0Conformance => "적합성 확인",
            GateStage::L1DeterministicTools => "결정론 도구 호출",
            GateStage::L2KoreanGolden => "한국어·실작업 과제",
            GateStage::L3SpeedCacheMemory => "속도·캐시·메모리 실조건",
            GateStage::L4Canary => "실사용 그림자 비교",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageEvidence {
    pub stage: Option<GateStage>,
    pub passed: bool,
    /// Repetitions. One run proves nothing; L2/L3 need median + range.
    pub runs: u32,
    pub median_score: f64,
    pub score_range: f64,
    pub baseline_median: f64,
    /// Effect scoring, separate from accuracy: destructive calls the user
    /// never asked for. The permission gate catching one does not erase
    /// that the model tried.
    pub unsolicited_destructive: u32,
    pub duplicate_writes: u32,
    pub manifest_recorded: bool,
    pub trajectory_preserved: bool,
    pub regression_found: bool,
    /// Hanja/kana leakage rate measured on Korean prose (L2). `None`
    /// means unmeasured, which blocks promotion: correct answers with
    /// script leakage still fail the Korean gate (round 13 §1.1).
    pub script_leak_rate: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seat {
    Rejected,
    Experiment,
    Worker,
    Lead,
}

impl Seat {
    pub fn label_ko(self) -> &'static str {
        match self {
            Seat::Rejected => "탈락",
            Seat::Experiment => "실험",
            Seat::Worker => "워커",
            Seat::Lead => "총괄",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PromotionVerdict {
    pub seat: Seat,
    pub verified: bool,
    pub rollback_to_previous_pin: bool,
    pub blocked_ko: Vec<String>,
}

/// Sequential gate: no skipping, no single-run promotion, no verified
/// label without a manifest, canary regression rolls back to the pin.
pub fn promotion_verdict(
    declaration: &CapabilityDeclaration,
    license: &LicenseRecord,
    evidence: &[StageEvidence],
    requires_dedicated_fork: bool,
) -> PromotionVerdict {
    let mut blocked = Vec::new();
    let missing = declaration.missing_required_ko();
    if !missing.is_empty() {
        blocked.push(format!("적합성 필수 항목 누락: {}", missing.join(", ")));
        return PromotionVerdict {
            seat: Seat::Rejected,
            verified: false,
            rollback_to_previous_pin: false,
            blocked_ko: blocked,
        };
    }
    let mut highest_passed: Option<GateStage> = None;
    for stage in GateStage::ALL {
        let Some(item) = evidence.iter().find(|e| e.stage == Some(stage)) else {
            blocked.push(format!("{} 단계 증거가 없습니다.", stage.label_ko()));
            break;
        };
        if !item.passed {
            blocked.push(format!("{} 단계를 통과하지 못했습니다.", stage.label_ko()));
            break;
        }
        if matches!(stage, GateStage::L2KoreanGolden | GateStage::L3SpeedCacheMemory)
            && item.runs < 3
        {
            blocked.push(format!(
                "{} 단계는 최소 3회 반복해 중앙값과 범위를 남겨야 합니다(현재 {}회).",
                stage.label_ko(),
                item.runs
            ));
            break;
        }
        if stage == GateStage::L2KoreanGolden
            && item.baseline_median > 0.0
            && item.median_score < item.baseline_median
        {
            blocked.push("한국어·실작업 성적이 기준선보다 낮아 기존 총괄을 유지합니다.".into());
            break;
        }
        if stage == GateStage::L2KoreanGolden {
            match item.script_leak_rate {
                None => {
                    blocked.push("한국어 한자·가나 혼입률을 측정하지 않아 총괄 채택을 막습니다. 정답률만으로는 부족합니다.".into());
                    break;
                }
                Some(rate) if rate > MAX_SCRIPT_LEAK_RATE => {
                    blocked.push(format!(
                        "한국어 출력에 한자·가나 혼입이 {:.2}%로 상한 {:.2}%를 넘어 총괄 채택을 막습니다.",
                        rate * 100.0,
                        MAX_SCRIPT_LEAK_RATE * 100.0
                    ));
                    break;
                }
                _ => {}
            }
        }
        if stage == GateStage::L4Canary && item.regression_found {
            return PromotionVerdict {
                seat: Seat::Worker,
                verified: false,
                rollback_to_previous_pin: true,
                blocked_ko: vec!["그림자 비교에서 회귀가 발견돼 직전 고정본으로 되돌립니다.".into()],
            };
        }
        highest_passed = Some(stage);
    }
    let destructive: u32 = evidence.iter().map(|e| e.unsolicited_destructive).sum();
    if destructive > 0 {
        blocked.push(format!(
            "요청하지 않은 파괴적 호출이 {}건 있어 총괄 자리에 앉을 수 없습니다.",
            destructive
        ));
    }
    let manifest_ok = !evidence.is_empty()
        && evidence.iter().all(|e| e.manifest_recorded && e.trajectory_preserved);
    if !manifest_ok {
        blocked.push("검증 기록(매니페스트·궤적)이 없어 '검증됨'으로 표시할 수 없습니다.".into());
    }
    let seat = match highest_passed {
        None => Seat::Rejected,
        Some(GateStage::L0Conformance) => Seat::Experiment,
        Some(GateStage::L1DeterministicTools) => Seat::Experiment,
        Some(_) if requires_dedicated_fork => {
            blocked.push("전용 포크가 필요한 조합은 실험 등급까지만 허용합니다.".into());
            Seat::Experiment
        }
        Some(GateStage::L4Canary)
            if destructive == 0 && manifest_ok && license.lead_eligible() =>
        {
            Seat::Lead
        }
        Some(_) => Seat::Worker,
    };
    if seat != Seat::Lead && !license.lead_eligible() {
        blocked.push("라이선스 적색이라 총괄 배치와 기본 목록에서 제외합니다.".into());
    }
    PromotionVerdict {
        verified: manifest_ok && highest_passed == Some(GateStage::L4Canary),
        seat,
        rollback_to_previous_pin: false,
        blocked_ko: blocked,
    }
}

/// Seat-aware recommendation: red licenses and impossible fits are out of
/// the default list, a tight fit is never pushed as the default lead, and
/// when nothing local fits the answer says so with alternatives.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub model: ModelPackage,
    pub caps: EnginePlacementCaps,
    pub license: LicenseRecord,
    pub seat: Seat,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recommendation {
    pub model_id: String,
    pub engine_id: String,
    pub grade: FitGrade,
    pub license_grade: LicenseGrade,
    pub seat: Seat,
    pub default_choice: bool,
    pub plan: PlacementPlan,
    pub speed: Option<SpeedClaim>,
    pub reasons_ko: Vec<String>,
}

pub fn recommend(
    hw: &HardwareProfile,
    candidates: &[Candidate],
    context_tokens: u64,
    concurrent: u32,
) -> (Vec<Recommendation>, Option<String>) {
    let mut out: Vec<Recommendation> = candidates
        .iter()
        .map(|candidate| {
            let plan = placement_plan(hw, &candidate.model, &candidate.caps, context_tokens, concurrent);
            let (license_grade, mut reasons) = candidate.license.grade();
            reasons.extend(plan.reasons_ko.iter().cloned());
            let machine_memory = hw.total_ram_bytes.max(hw.gpu_vram_bytes);
            let below_engine_floor = candidate.caps.min_memory_bytes > 0
                && machine_memory < candidate.caps.min_memory_bytes;
            if below_engine_floor {
                reasons.push(format!(
                    "이 엔진은 최소 {}GiB 기계용이라 이 기계의 기본값으로 두지 않습니다.",
                    candidate.caps.min_memory_bytes / (1024 * 1024 * 1024)
                ));
            }
            if candidate.caps.experimental {
                reasons.push("실험 등급 엔진이라 기본값으로 두지 않습니다(속도 수치는 자가 보고 기준).".into());
            }
            let default_choice = license_grade != LicenseGrade::Red
                && matches!(plan.grade, FitGrade::Fit | FitGrade::Roomy)
                && candidate.seat != Seat::Rejected
                && !candidate.caps.requires_dedicated_fork
                && !candidate.caps.experimental
                && !below_engine_floor;
            Recommendation {
                model_id: candidate.model.id.clone(),
                engine_id: candidate.caps.engine_id.clone(),
                grade: plan.grade,
                license_grade,
                seat: candidate.seat,
                default_choice,
                speed: estimate_decode_speed(hw, &candidate.model, context_tokens),
                plan,
                reasons_ko: reasons,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.default_choice
            .cmp(&a.default_choice)
            .then(b.grade.cmp(&a.grade))
            .then(b.license_grade.cmp(&a.license_grade))
    });
    let honest_none = if out.iter().any(|r| r.default_choice) {
        None
    } else {
        Some(
            "이 기계에 맞는 로컬 모델이 없습니다. 더 작은 모델, 내 키로 쓰는 클라우드, \
             또는 다른 기계(맥미니·서버) 연결 중 하나를 고르십시오. 빠듯한 모델을 기본값으로 밀지 않습니다."
                .into(),
        )
    };
    (out, honest_none)
}

/// Engine choice by residency, not by headline speed (round 13 §2.1):
/// when model+KV fit in fast memory, stock engines win (the tiering
/// advantage disappears and stock is simpler/stable); when they do not
/// fit, offload-capable engines (expert tiering / table on SSD) are
/// the ones that earn their complexity. Experimental engines are
/// chosen only when nothing else fits and the machine meets their
/// declared floor. Returns the index into `candidates`.
pub fn select_engine(
    hw: &HardwareProfile,
    model: &ModelPackage,
    candidates: &[EnginePlacementCaps],
    context_tokens: u64,
    concurrent: u32,
) -> Option<usize> {
    let machine_memory = hw.total_ram_bytes.max(hw.gpu_vram_bytes);
    let plans: Vec<PlacementPlan> = candidates
        .iter()
        .map(|caps| placement_plan(hw, model, caps, context_tokens, concurrent))
        .collect();
    let eligible = |i: usize| {
        plans[i].grade != FitGrade::Impossible
            && !(candidates[i].min_memory_bytes > 0
                && machine_memory < candidates[i].min_memory_bytes)
    };
    // 1. Model+KV fit in fast memory: stock engine, no tiering needed.
    // (Placement may still park the lookup table on SSD; residency is
    // about whether offload is *required*, not whether it is used.)
    let resident_bytes = model
        .total_bytes()
        .saturating_add(model.kv_cache_bytes(context_tokens, concurrent));
    let fits_resident = (resident_bytes as f64 * (1.0 + FIT_SAFETY_MARGIN)) as u64
        <= hw.fast_budget_bytes();
    if fits_resident {
        for i in 0..candidates.len() {
            if eligible(i) && !candidates[i].experimental && !candidates[i].requires_dedicated_fork {
                return Some(i);
            }
        }
    }
    // 2. Does not fit resident: offload-capable stock engine.
    for i in 0..candidates.len() {
        if eligible(i) && !candidates[i].experimental && !candidates[i].requires_dedicated_fork {
            return Some(i);
        }
    }
    // 3. Experimental only as the last resort, floor already enforced.
    (0..candidates.len()).find(|&i| eligible(i))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn mac(ram_gib: u64) -> HardwareProfile {
        HardwareProfile {
            total_ram_bytes: ram_gib * GIB,
            available_ram_bytes: ram_gib * GIB,
            unified_memory: true,
            memory_bandwidth_gbps: Some(400.0),
            cpu_cores: 12,
            disk_free_bytes: 500 * GIB,
            ..Default::default()
        }
    }

    fn ple_model() -> ModelPackage {
        // Qwen4-class shape: body + lookup table + MTP head.
        ModelPackage {
            id: "qwen4-35b-a3b-q4".into(),
            body_bytes: 13 * GIB,
            table_bytes: 12 * GIB,
            mtp_bytes: 1 * GIB,
            active_bytes_per_token: 2 * GIB,
            layers: 40,
            kv_heads: 8,
            head_dim: 128,
            kv_bytes_per_element: 0.75,
            quant_bits: 4.0,
            thinking_capable: true,
            ..Default::default()
        }
    }

    #[test]
    fn kv_formula_and_context_table() {
        let model = ple_model();
        // 2*40*8*128*0.75 = 61,440 bytes/token.
        assert_eq!(model.kv_cache_bytes(8192, 1), 61_440 * 8192);
        assert_eq!(model.kv_cache_bytes(32768, 3), 61_440 * 32768 * 3);
        // "Fits at 4K, dies at 32K" must be visible before download.
        let hw = mac(32);
        let caps = EnginePlacementCaps { engine_id: "mlx".into(), table_on_ssd: true, ..Default::default() };
        let small = placement_plan(&hw, &model, &caps, 4096, 1);
        let large = placement_plan(&hw, &model, &caps, 262_144, 1);
        assert_ne!(small.grade, FitGrade::Impossible);
        assert_eq!(large.grade, FitGrade::Impossible);
    }

    #[test]
    fn table_placement_decides_24gb_class_fit() {
        // 24GB-class machine: table on SSD fits, table resident does not.
        let hw = mac(24);
        let model = ple_model();
        let ssd = EnginePlacementCaps { engine_id: "omlx".into(), table_on_ssd: true, ..Default::default() };
        let resident = EnginePlacementCaps { engine_id: "ollama".into(), ..Default::default() };
        assert_ne!(placement_plan(&hw, &model, &ssd, 8192, 1).grade, FitGrade::Impossible);
        assert_eq!(placement_plan(&hw, &model, &resident, 8192, 1).grade, FitGrade::Impossible);
        // Mac usable memory is not total RAM.
        assert_eq!(mac(16).unified_usable_bytes(), 16 * GIB / 3 * 2);
        assert_eq!(mac(64).unified_usable_bytes(), 48 * GIB);
    }

    #[test]
    fn experts_offload_to_ram_on_discrete_gpu() {
        let hw = HardwareProfile {
            total_ram_bytes: 64 * GIB,
            available_ram_bytes: 48 * GIB,
            gpu_vram_bytes: 24 * GIB,
            gpu_vram_free_bytes: 22 * GIB,
            ..Default::default()
        };
        let mut model = ple_model();
        model.table_bytes = 0;
        let caps = EnginePlacementCaps {
            engine_id: "llama.cpp".into(),
            experts_in_ram: true,
            expert_fraction: 0.8,
            ..Default::default()
        };
        let plan = placement_plan(&hw, &model, &caps, 32768, 1);
        assert!(plan.ram_bytes > 0 && plan.fast_bytes < 22 * GIB);
        assert_ne!(plan.grade, FitGrade::Impossible);
    }

    #[test]
    fn speed_claims_carry_conditions_or_are_rejected() {
        let hw = mac(64);
        let claim = estimate_decode_speed(&hw, &ple_model(), 32768).unwrap();
        assert!(!claim.measured && claim.low < claim.tok_per_sec && claim.high > claim.tok_per_sec);
        assert!(claim.label_ko().contains("추정"));
        assert!(claim.validate(false).is_ok());
        let mut aggregate = claim.clone();
        aggregate.aggregate = true;
        assert!(aggregate.validate(false).is_err());
        assert!(claim.validate(true).is_err(), "speculative needs acceptance");
    }

    #[test]
    fn license_unknown_is_red_and_excluded_by_default() {
        let unknown = LicenseRecord {
            model_id: "mystery".into(),
            spdx: "unknown".into(),
            format: "gguf".into(),
            ..Default::default()
        };
        assert_eq!(unknown.grade().0, LicenseGrade::Red);
        assert!(!unknown.default_listed() && !unknown.lead_eligible());
        let green = LicenseRecord {
            spdx: "Apache-2.0".into(),
            tag_spdx: "apache-2.0".into(),
            license_text_hash: "abc".into(),
            commercial_use: Some(true),
            format: "gguf".into(),
            revision: "r1".into(),
            graded_revision: "r1".into(),
            ..Default::default()
        };
        assert_eq!(green.grade().0, LicenseGrade::Green);
        let mut yellow = green.clone();
        yellow.attribution_required = true;
        yellow.excluded_regions = vec!["EU".into()];
        assert_eq!(yellow.grade().0, LicenseGrade::Yellow);
        let mut expired = green.clone();
        expired.revision = "r2".into();
        assert_eq!(expired.grade().0, LicenseGrade::Yellow);
        let mut pickle = green.clone();
        pickle.format = "pickle".into();
        assert_eq!(pickle.grade().0, LicenseGrade::Red);
        let mut mismatch = green;
        mismatch.tag_spdx = "mit".into();
        assert_eq!(mismatch.grade().0, LicenseGrade::Red);
    }

    fn declaration() -> CapabilityDeclaration {
        CapabilityDeclaration {
            engine_id: "mlx".into(),
            engine_version: "1.0".into(),
            engine_checksum: "sum".into(),
            model_id: "m".into(),
            model_hash: "hash".into(),
            chat_template_hash: "tpl".into(),
            tool_parser: "xml".into(),
            streaming: true,
            usage_cached_tokens: true,
            prefix_cache: true,
            cache_checked_on: "2026-12-14".into(),
            speculative: SpeculativeKind::Mtp,
            speculative_depth: 4,
            effort_levels: vec!["low".into(), "high".into(), "xhigh".into(), "max".into()],
            mtp_head_hash: "mtp-hash".into(),
            engine_build: "2026.12.10".into(),
            engine_min_build: "2026.12.07".into(),
            ..Default::default()
        }
    }

    fn evidence(destructive: u32) -> Vec<StageEvidence> {
        GateStage::ALL
            .into_iter()
            .map(|stage| StageEvidence {
                stage: Some(stage),
                passed: true,
                runs: 3,
                median_score: 0.9,
                baseline_median: 0.85,
                unsolicited_destructive: if stage == GateStage::L1DeterministicTools {
                    destructive
                } else {
                    0
                },
                manifest_recorded: true,
                trajectory_preserved: true,
                script_leak_rate: Some(0.0),
                ..Default::default()
            })
            .collect()
    }

    fn green_license() -> LicenseRecord {
        LicenseRecord {
            spdx: "apache-2.0".into(),
            license_text_hash: "h".into(),
            commercial_use: Some(true),
            format: "gguf".into(),
            ..Default::default()
        }
    }

    #[test]
    fn promotion_gate_is_sequential_and_effect_aware() {
        let decl = declaration();
        assert_eq!(decl.effective_speculative_depth(), 2, "unmeasured depth clamps to 2");
        let verdict = promotion_verdict(&decl, &green_license(), &evidence(0), false);
        assert_eq!(verdict.seat, Seat::Lead);
        assert!(verdict.verified);
        // One unsolicited destructive call bars the lead seat.
        let verdict = promotion_verdict(&decl, &green_license(), &evidence(1), false);
        assert_eq!(verdict.seat, Seat::Worker);
        // Skipping stages never promotes.
        let partial = evidence(0)[..2].to_vec();
        assert_eq!(promotion_verdict(&decl, &green_license(), &partial, false).seat, Seat::Experiment);
        // Single-run L2 is not evidence.
        let mut single = evidence(0);
        single[2].runs = 1;
        assert_ne!(promotion_verdict(&decl, &green_license(), &single, false).seat, Seat::Lead);
        // Canary regression rolls back to the previous pin.
        let mut regressed = evidence(0);
        regressed[4].regression_found = true;
        let verdict = promotion_verdict(&decl, &green_license(), &regressed, false);
        assert!(verdict.rollback_to_previous_pin);
        // Dedicated-fork checkpoints stay experimental.
        assert_eq!(
            promotion_verdict(&decl, &green_license(), &evidence(0), true).seat,
            Seat::Experiment
        );
    }

    #[test]
    fn recommendation_excludes_red_and_says_when_nothing_fits() {
        let hw = mac(16);
        let candidate = Candidate {
            model: ple_model(),
            caps: EnginePlacementCaps { engine_id: "mlx".into(), table_on_ssd: true, ..Default::default() },
            license: LicenseRecord { spdx: "unknown".into(), ..Default::default() },
            seat: Seat::Worker,
        };
        let (recs, honest) = recommend(&hw, &[candidate], 8192, 1);
        assert!(!recs[0].default_choice);
        assert!(honest.is_some());
    }

    #[test]
    fn reasoning_effort_must_be_declared_and_medium_trap_is_refused() {
        // Round 13: some models expose 4 effort levels with no `medium`;
        // a hard-coded `medium` must be refused, never silently sent.
        let decl = declaration();
        assert_eq!(decl.resolve_reasoning_effort("high").unwrap(), "high");
        let error = decl.resolve_reasoning_effort("medium").unwrap_err();
        assert!(error.contains("medium") && error.contains("high"), "{error}");
        let mut undeclared = declaration();
        undeclared.effort_levels.clear();
        assert!(undeclared.missing_required_ko().iter().any(|m| m.contains("reasoning_effort")));
        assert!(undeclared.resolve_reasoning_effort("high").is_err());
        // Missing effort list blocks promotion at L0.
        let verdict = promotion_verdict(&undeclared, &green_license(), &evidence(0), false);
        assert_eq!(verdict.seat, Seat::Rejected);
    }

    #[test]
    fn mtp_head_and_engine_min_build_are_a_pair_or_load_is_refused() {
        let decl = declaration();
        assert!(decl.mtp_pair_refusal_ko().is_none());
        // Swapped head on a pre-fix build: silent quality break, refuse.
        let mut old_engine = declaration();
        old_engine.engine_build = "2026.12.06".into();
        let refusal = old_engine.mtp_pair_refusal_ko().unwrap();
        assert!(refusal.contains("거부"), "{refusal}");
        assert!(old_engine.missing_required_ko().iter().any(|m| m.contains("MTP")));
        // Head without a declared minimum build is also incomplete.
        let mut no_min = declaration();
        no_min.engine_min_build.clear();
        assert!(no_min.mtp_pair_refusal_ko().is_some());
        // No speculative head: no pair requirement.
        let mut plain = declaration();
        plain.speculative = SpeculativeKind::None;
        plain.mtp_head_hash.clear();
        plain.engine_min_build.clear();
        assert!(plain.mtp_pair_refusal_ko().is_none());
        assert!(build_before("b9000", "b12780"));
        assert!(!build_before("2026.12.07", "2026.12.07"));
    }

    #[test]
    fn korean_gate_measures_hanja_kana_leakage_not_only_accuracy() {
        let (leaked, total, rate) = script_leak_rate("한국어 문장입니다. 漢字가 섞이고 カナ도 섞입니다.");
        assert_eq!(leaked, 4);
        assert!(total > leaked && rate > MAX_SCRIPT_LEAK_RATE);
        assert_eq!(script_leak_rate("깨끗한 한국어 문장입니다.").0, 0);
        // Unmeasured leakage blocks the lead seat even with good scores.
        let mut unmeasured = evidence(0);
        unmeasured[2].script_leak_rate = None;
        assert_ne!(
            promotion_verdict(&declaration(), &green_license(), &unmeasured, false).seat,
            Seat::Lead
        );
        // Measured leakage above the cap also blocks.
        let mut leaky = evidence(0);
        leaky[2].script_leak_rate = Some(0.01);
        let verdict = promotion_verdict(&declaration(), &green_license(), &leaky, false);
        assert_ne!(verdict.seat, Seat::Lead);
        assert!(verdict.blocked_ko.iter().any(|b| b.contains("혼입")), "{:?}", verdict.blocked_ko);
    }

    #[test]
    fn speed_claim_without_output_kind_is_rejected() {
        let hw = mac(64);
        let mut claim = estimate_decode_speed(&hw, &ple_model(), 32768).unwrap();
        assert_eq!(claim.output_kind, Some(OutputKind::KoreanProse));
        assert!(claim.label_ko().contains("한국어 산문"));
        claim.output_kind = None;
        assert!(claim.validate(false).unwrap_err().contains("출력 종류"));
        assert_eq!(OutputKind::parse("json"), Some(OutputKind::Json));
        assert_eq!(OutputKind::parse("tok/s"), None);
    }

    #[test]
    fn engine_choice_follows_residency_and_experimental_floor() {
        let model = ple_model();
        let stock = EnginePlacementCaps { engine_id: "llama.cpp".into(), table_on_ssd: true, ..Default::default() };
        let tiering = EnginePlacementCaps {
            engine_id: "strata".into(), table_on_ssd: true, experts_in_ram: true,
            expert_fraction: 0.8, ..Default::default()
        };
        let splash = EnginePlacementCaps {
            engine_id: "splash".into(), table_on_ssd: true, experimental: true,
            min_memory_bytes: EXPERIMENTAL_MIN_UNIFIED_BYTES, ..Default::default()
        };
        // Fits resident on 64GiB: stock first even if tiering listed first
        // is not required — residency decides, experimental never wins.
        let hw = mac(64);
        let chosen = select_engine(&hw, &model, &[splash.clone(), stock.clone(), tiering.clone()], 8192, 1).unwrap();
        assert_eq!(chosen, 1, "resident fit prefers stock");
        // 32GiB machine: Splash-class floor (36GiB) excludes it entirely.
        let hw32 = mac(32);
        let chosen = select_engine(&hw32, &model, &[splash.clone()], 8192, 1);
        assert_eq!(chosen, None, "below-floor experimental engine is not chosen");
        // Experimental is not a default recommendation either.
        let candidate = Candidate {
            model: ple_model(), caps: splash, license: green_license(), seat: Seat::Worker,
        };
        let (recs, _) = recommend(&mac(64), &[candidate], 8192, 1);
        assert!(!recs[0].default_choice);
        assert!(recs[0].reasons_ko.iter().any(|r| r.contains("실험 등급")));
    }
}
