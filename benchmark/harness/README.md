# 한계5 측정 하네스 (§2.4, §8-5)

실측과 시뮬레이션은 섞지 않는다. 모든 출력에 `mode`가 붙는다.

## 캐시 적중률 `cache_harness.py`
- 측정법(2026-12 검색 확인): 제공자 usage의 캐시 토큰 필드가 ground truth.
  OpenAI `prompt_tokens_details.cached_tokens`(최소 1024토큰, 128 단위),
  DeepSeek `prompt_cache_hit_tokens`, Anthropic `cache_read_input_tokens`,
  vLLM APC 블록 16토큰. 적중률 = Σcached/Σprompt(토큰 가중), 턴1 콜드 제외,
  봇별 분리. 필드 미보고 시 null(0으로 지어내지 않음).
- 실측: `CACHE_BENCH_BASE=https://.../v1 CACHE_BENCH_MODEL=... CACHE_BENCH_KEY=... python3 cache_harness.py --mode live --turns 100`
  (9봇×100턴=900요청, 비용 발생. 로컬 엔드포인트면 키 생략)
- 시뮬레이션: `python3 cache_harness.py --mode sim` — 블록 해시 연쇄 모델.
  기준선 `results-sim-2026-12-14.json` (시뮬레이션, 실측 아님).

## 한국어 혼입률 `korean_mix.py`
`python3 korean_mix.py a.txt b.txt` — 코드·URL·허용 기술용어 제외,
외국어 어절 비율 + 한글 없는 문장 비율, 2파일 A/B 델타.

## 실작업 세트 `taskset.py`
`python3 taskset.py --dry --repeat 3` 틀 검증(성공률 null).
실측은 `--base/--model --price-in --price-cached --price-out`(USD/1M) 지정 시
pass@1, pass^k, 총비용, 중앙 지연. 케이스 `taskset.sample.jsonl` 10개.
