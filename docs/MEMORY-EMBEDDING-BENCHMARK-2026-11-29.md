# Local memory embedding comparison — 2026-11-29

This is a small, reproducible implementation check, not a replacement for MTEB or a claim about general model quality. The fixture contains 12 Korean/English memory queries, 12 labeled memories, and 24 hard/nearby distractors. It evaluates the same production fusion rule (70% calibrated dense cosine, 30% Korean-aware lexical overlap) for both models. EmbeddingGemma 2 uses its documented retrieval query/document prefixes; Qwen uses raw inputs.

| Local model | Top-1 | Recall@5 | MRR@5 | First batch, 49 vectors | Warm batch |
|---|---:|---:|---:|---:|---:|
| `qwen3-embedding:0.6b` (1024 dimensions) | 6/12 | 10/12 | 0.6667 | 1472.1 ms | 643.5 ms |
| `embeddinggemma-2:270m-q8_0-text` (768 dimensions) | 7/12 | 12/12 | 0.7639 | 1381.6 ms | 527.9 ms |

One recorded run per model. The first request may include Ollama model-load time; warm-batch figures better reflect steady-state retrieval latency. These numbers support using EmbeddingGemma 2 as the local default, but the sample is too small to establish broad superiority. The model is from the 2026 family, Apache-2.0, has a smaller quantized text-only Ollama variant, and Ollama exposes the same local `/api/embed` interface. The implementation keeps `DOMINION_EMBEDDING_MODEL` as an override and lexical retrieval as the offline path.

## Repeat run after semantic memory clustering integration (2026-11-29)

The same 12-query fixture was rerun after connecting local pairwise embeddings to B2/B3 memory topic compression. Ranking metrics were identical for both models: Qwen3 embedding top-1 6/12, Recall@5 10/12, MRR@5 0.6667 (first/warm 1878.2/663.7 ms); EmbeddingGemma 2 top-1 7/12, Recall@5 12/12, MRR@5 0.7639 (568.0/518.1 ms). This is a repeated run on the same small fixture, not an independent dataset or a token-cost benchmark. The compression path batches at most 64 memory records locally, so it incurs no paid inference tokens; it records whether local embeddings or the offline lexical fallback supplied clustering scores.

Reproduce from a running Ollama daemon with both models pulled:

```sh
python3 scripts/benchmark-memory-embeddings.py
```
