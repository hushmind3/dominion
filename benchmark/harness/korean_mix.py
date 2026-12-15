#!/usr/bin/env python3
"""한국어 혼입률 측정기 (§8 한계5). 총괄 응답에 외국어 문장이 섞이는 비율.

정의: 코드블록·인라인코드·URL·허용 기술용어를 제외한 자연어 어절 중,
한글을 전혀 포함하지 않은 라틴/가나/한자 어절의 비율(%).
문장 단위 혼입(한글 없는 문장 비율)도 함께 낸다. A/B: 파일 2개 비교.
"""
import json, re, sys
ALLOW = set("""api ui ux cpu gpu ram llm mcp sdk cli json http https url db sql
rust tauri react vite cargo git github openai anthropic claude codex token
cache prompt agent dominion ok id pc ai os ttl slo p95 pass fail true false
null readme agents md ts js rs py toml yaml port http2 oauth""".split())
WORD = re.compile(r"[A-Za-z][A-Za-z0-9_.\-]*|[぀-ヿ]+|[一-鿿]+|[가-힣]+")
SENT = re.compile(r"[^.!?\n]+[.!?]?")

def measure(text):
    text = re.sub(r"```.*?```|`[^`]*`|https?://\S+", " ", text, flags=re.S)
    words = WORD.findall(text)
    ko = [w for w in words if re.search(r"[가-힣]", w)]
    foreign = [w for w in words if not re.search(r"[가-힣]", w)
               and w.lower().strip(".-_") not in ALLOW]
    sents = [s for s in SENT.findall(text) if WORD.search(s)]
    fsents = [s for s in sents if not re.search(r"[가-힣]", s)
              and any(w.lower() not in ALLOW for w in WORD.findall(s))]
    n = len(ko) + len(foreign)
    return {"words_ko": len(ko), "words_foreign": len(foreign),
            "mix_rate_pct": round(len(foreign) * 100 / n, 2) if n else None,
            "sentences": len(sents), "foreign_sentences": len(fsents),
            "sentence_mix_pct": round(len(fsents) * 100 / len(sents), 2) if sents else None,
            "top_foreign": sorted({w.lower() for w in foreign})[:20]}

if __name__ == "__main__":
    out = {p: measure(open(p, encoding="utf-8").read()) for p in sys.argv[1:]}
    if len(out) == 2:
        a, b = out.values()
        out["_delta_pct"] = round(b["mix_rate_pct"] - a["mix_rate_pct"], 2)
    print(json.dumps(out, ensure_ascii=False, indent=1))
