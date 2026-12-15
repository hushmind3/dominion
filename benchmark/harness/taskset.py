#!/usr/bin/env python3
"""실작업 세트 성공률·비용 측정 틀 (§8 한계5, 한계3 골든 러너의 최소형).

케이스 JSONL: {"id","prompt","check":{"type":"contains|regex|absent","value"},
               "max_tokens"}
실행: --base/--model 실엔드포인트, 또는 --dry (호출 없이 틀 검증, 성공률 null).
비용: --price-in/--price-cached/--price-out (USD/1M토큰) × usage 실측.
pass^k: --repeat k 회 전부 통과한 케이스 비율. 시뮬레이션 성공률은 만들지 않는다.
"""
import argparse, json, os, re, statistics, sys, time, urllib.request
from cache_harness import cached_from_usage

def check(text, c):
    v = c["value"]
    return {"contains": v in text, "absent": v not in text,
            "regex": bool(re.search(v, text))}[c["type"]]

def run(cases, a):
    rows = []
    for case in cases:
        for rep in range(a.repeat):
            if a.dry:
                rows.append({"id": case["id"], "rep": rep, "pass": None}); continue
            body = {"model": a.model, "temperature": 0,
                    "max_tokens": case.get("max_tokens", 512),
                    "messages": [{"role": "user", "content": case["prompt"]}]}
            req = urllib.request.Request(a.base.rstrip("/") + "/chat/completions",
                data=json.dumps(body).encode(),
                headers={"Content-Type": "application/json",
                         **({"Authorization": f"Bearer {a.key}"} if a.key else {})})
            t0 = time.time()
            try:
                with urllib.request.urlopen(req, timeout=180) as r: resp = json.load(r)
                text = resp["choices"][0]["message"]["content"]; u = resp.get("usage") or {}
                cached = cached_from_usage(u) or 0
                cost = ((u.get("prompt_tokens", 0) - cached) * a.price_in
                        + cached * a.price_cached
                        + u.get("completion_tokens", 0) * a.price_out) / 1e6
                rows.append({"id": case["id"], "rep": rep, "pass": check(text, case["check"]),
                             "prompt": u.get("prompt_tokens"), "cached": cached,
                             "completion": u.get("completion_tokens"),
                             "cost_usd": round(cost, 6),
                             "latency_ms": round((time.time() - t0) * 1000)})
            except Exception as e:  # 실패도 결과다
                rows.append({"id": case["id"], "rep": rep, "pass": False, "error": str(e)[:200]})
    done = [r for r in rows if r["pass"] is not None]
    by_case = {}
    for r in done: by_case.setdefault(r["id"], []).append(r["pass"])
    return {"mode": "dry" if a.dry else "live", "cases": len(cases), "repeat": a.repeat,
            "pass_at_1_pct": round(sum(r["pass"] for r in done) * 100 / len(done), 2) if done else None,
            f"pass_pow_{a.repeat}_pct": (round(sum(all(v) for v in by_case.values()) * 100
                                         / len(by_case), 2) if by_case else None),
            "total_cost_usd": round(sum(r.get("cost_usd", 0) for r in done), 6) if done else None,
            "median_latency_ms": statistics.median([r["latency_ms"] for r in done
                                                    if "latency_ms" in r]) if done else None,
            "rows": rows}

if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--cases", default=os.path.join(os.path.dirname(__file__), "taskset.sample.jsonl"))
    ap.add_argument("--dry", action="store_true"); ap.add_argument("--repeat", type=int, default=1)
    ap.add_argument("--base", default=os.environ.get("CACHE_BENCH_BASE", ""))
    ap.add_argument("--model", default=os.environ.get("CACHE_BENCH_MODEL", ""))
    ap.add_argument("--key", default=os.environ.get("CACHE_BENCH_KEY", ""))
    ap.add_argument("--price-in", type=float, default=0.0)
    ap.add_argument("--price-cached", type=float, default=0.0)
    ap.add_argument("--price-out", type=float, default=0.0)
    a = ap.parse_args()
    if not a.dry and not (a.base and a.model): sys.exit("live: --base/--model 필요 (또는 --dry)")
    cases = [json.loads(l) for l in open(a.cases, encoding="utf-8") if l.strip()]
    print(json.dumps(run(cases, a), ensure_ascii=False, indent=1))
