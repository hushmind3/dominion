#!/usr/bin/env python3
"""그룹방 프롬프트 캐시 적중률 측정 하네스 (설계도 §2.4, §8 한계5).

두 모드는 절대 섞지 않는다:
- live: 실제 엔드포인트에 그룹방 모양 요청을 보내고 제공자 usage의
  캐시 토큰 필드를 ground truth로 읽는다.
  필드: OpenAI prompt_tokens_details.cached_tokens /
        input_tokens_details.cached_tokens,
        DeepSeek prompt_cache_hit_tokens,
        Anthropic cache_read_input_tokens.
  필드가 없으면 적중률은 null (0으로 지어내지 않는다).
  적중률 = Σcached / Σprompt (요청 평균이 아닌 토큰 가중).
- sim: 결정론 접두사 캐시 시뮬레이션. 블록 해시(vLLM APC식) 모델로
  구 레이아웃(페르소나 먼저+동적 헤더+전체 히스토리 재전송)과
  신 레이아웃(공통 맥락 먼저, 페르소나 뒤, 공유 요약)을 같은 워크로드로 비교.
  시뮬레이션 숫자는 실측이 아니다.
"""
import argparse, hashlib, json, os, re, sys, time, urllib.request

SPEAKERS = [f"bot-{i}" for i in range(9)]
COMMON = ("당신은 DOMINION 그룹방의 에이전트다. 규칙: 한국어로 답한다. "
          "공유 상태 요약과 관련 발췌만 근거로 쓴다. ") * 30          # ~공통 접두사
PERSONA = {s: f"페르소나 {s}: 고유한 말투와 역할 설명. " * 8 for s in SPEAKERS}
TOOLS = json.dumps([{"name": f"tool_{i:02d}", "desc": "도구 설명 " * 12}
                    for i in range(24)], ensure_ascii=False, sort_keys=True)

def turn_text(t):  # 결정론적 대화 성장
    return f"[턴 {t}] 사용자 지시와 앞선 발언 요약 {t}번. " * 6

# ---------- sim ----------
TOK = re.compile(r"\S+")
def tokens(s): return TOK.findall(s)

class PrefixCache:
    """블록 단위 접두사 캐시. 블록이 앞 블록 해시에 연쇄되므로
    앞부분 한 토큰 변경이 뒤 전체를 무효화한다 (실제 원리)."""
    def __init__(self, block=128, min_prefix=1024):
        self.block, self.min_prefix, self.store = block, min_prefix, set()
    def request(self, toks):
        hit, parent = 0, ""
        nfull = len(toks) // self.block
        for i in range(nfull):
            h = hashlib.sha1((parent + "\x00".join(
                toks[i*self.block:(i+1)*self.block])).encode()).hexdigest()
            if hit == i * self.block and h in self.store:
                hit = (i + 1) * self.block
            self.store.add(h); parent = h
        return (hit if hit >= self.min_prefix else 0), len(toks)

def simulate(layout, turns=100, block=128, min_prefix=1024):
    cache, hist = PrefixCache(block, min_prefix), []
    tot_p = tot_c = 0; per_bot = {s: [0, 0] for s in SPEAKERS}
    for t in range(1, turns + 1):
        hist.append(turn_text(t))
        for s in SPEAKERS:
            if layout == "old":   # 동적 헤더가 맨 앞: 접두사 파괴 극단
                prompt = (f"시각 2026-12-14T{t:02d}:00 참여자 9명 라운드 {t} "
                          + PERSONA[s] + COMMON + TOOLS + "".join(hist))
            elif layout == "old-rebase":  # 안정 접두사+전체 히스토리, 잦은 리베이스(구 벤치 721회/884응답 근사: 12턴마다 캐시 소실)
                if t % 12 == 0: cache.store.clear()
                prompt = PERSONA[s] + COMMON + TOOLS + f"라운드 {t} " + "".join(hist)
            else:                 # 공통 먼저(바이트 고정), 페르소나 뒤, 공유 요약+최근 발췌
                summary = "공유 요약: " + " ".join(hist[::10])[-800:]
                prompt = COMMON + TOOLS + summary + PERSONA[s] + hist[-1]
            hit, n = cache.request(tokens(prompt))
            tot_p += n; tot_c += hit
            per_bot[s][0] += hit; per_bot[s][1] += n
    return {"mode": "simulation", "layout": layout, "turns": turns,
            "speakers": len(SPEAKERS), "block": block, "min_prefix": min_prefix,
            "prompt_tokens": tot_p, "cached_tokens": tot_c,
            "hit_rate_pct": round(tot_c * 100 / tot_p, 2),
            "per_bot_hit_rate_pct": {s: round(c * 100 / p, 2)
                                     for s, (c, p) in per_bot.items()}}

# ---------- live ----------
def cached_from_usage(u):
    if not u: return None
    for k in ("prompt_cache_hit_tokens", "cache_read_input_tokens"):
        if isinstance(u.get(k), int): return u[k]
    for k in ("prompt_tokens_details", "input_tokens_details"):
        d = u.get(k) or {}
        if isinstance(d.get("cached_tokens"), int): return d["cached_tokens"]
    return None

def live(base, model, key, turns, warmup_exclude=True):
    hist, rows = [], []
    for t in range(1, turns + 1):
        hist.append(turn_text(t))
        for s in SPEAKERS:
            summary = "공유 요약: " + " ".join(hist[::10])[-800:]
            body = {"model": model, "temperature": 0, "max_tokens": 32,
                    "messages": [{"role": "system", "content": COMMON + TOOLS + summary},
                                 {"role": "system", "content": PERSONA[s]},
                                 {"role": "user", "content": hist[-1]}]}
            req = urllib.request.Request(base.rstrip("/") + "/chat/completions",
                data=json.dumps(body).encode(),
                headers={"Content-Type": "application/json",
                         **({"Authorization": f"Bearer {key}"} if key else {})})
            t0 = time.time()
            with urllib.request.urlopen(req, timeout=120) as r:
                resp = json.load(r)
            u = resp.get("usage") or {}
            rows.append({"turn": t, "bot": s, "prompt": u.get("prompt_tokens"),
                         "cached": cached_from_usage(u),
                         "latency_ms": round((time.time() - t0) * 1000)})
    use = [r for r in rows if r["turn"] > 1] if warmup_exclude else rows
    known = [r for r in use if r["cached"] is not None and r["prompt"]]
    return {"mode": "live", "base": base, "model": model, "turns": turns,
            "requests": len(rows), "reported": len(known),
            "hit_rate_pct": (round(sum(r["cached"] for r in known) * 100 /
                             sum(r["prompt"] for r in known), 2) if known else None),
            "note": "cached 필드 미보고 시 null. 턴1(콜드) 제외." if warmup_exclude else "",
            "rows": rows}

if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--mode", choices=["sim", "live"], default="sim")
    ap.add_argument("--turns", type=int, default=100)
    ap.add_argument("--base", default=os.environ.get("CACHE_BENCH_BASE", ""))
    ap.add_argument("--model", default=os.environ.get("CACHE_BENCH_MODEL", ""))
    a = ap.parse_args()
    if a.mode == "sim":
        out = [simulate("old", a.turns), simulate("old-rebase", a.turns), simulate("new", a.turns),
               simulate("new", a.turns, block=16, min_prefix=16)]  # vLLM APC식
        out[3]["layout"] = "new-vllm-block16"
    else:
        if not a.base or not a.model:
            sys.exit("live 모드: --base/--model 또는 CACHE_BENCH_BASE/MODEL 필요")
        out = live(a.base, a.model, os.environ.get("CACHE_BENCH_KEY", ""), a.turns)
    print(json.dumps(out, ensure_ascii=False, indent=1))
