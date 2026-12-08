# Local experience retrieval

Dominion primes private-chat experience retrieval before the immutable prompt
manifest is compiled. It scores up to 256 scope-authorized cases with local
EmbeddingGemma 2 (270M text-only) embeddings and calibrated dense/lexical relevance. If the top two scores
are ambiguous, it can rerank at most 32 candidates through a loopback-only
`llama.cpp` cross-encoder configured by `DOMINION_RERANK_URL`. Group context
selection already uses the same asynchronous scorer.

The embedding request uses local Ollama at `127.0.0.1:11434` with
`embeddinggemma-2:270m-q8_0-text` by default, while `DOMINION_EMBEDDING_MODEL`
can select another installed model (including `qwen3-embedding:0.6b`). Both local requests have a three-second timeout. When a
local service is unavailable, ranking falls back to normalized Korean lexical
and character-trigram matching. No query or stored conversation is sent to a
remote embedding or reranking service.

The former RRF memory kernel is removed. Existing active memory-retrieval
algorithm records are retired on algorithm seeding; new runs use
`local-semantic-hybrid-2026`. The `2026` suffix identifies Dominion's kernel
revision, not a claim that the underlying Qwen model was released in 2026.

Evidence limits: recent retrieval benchmarks support hybrid candidate
retrieval followed by neural reranking on some corpora, while other query types
still favor sparse retrieval. That does not validate this kernel on Dominion's
owner-memory corpus. The local score-gap gate is a lightweight heuristic, not
a learned selective-reranking classifier. A labeled Dominion-specific Recall@k
and nDCG benchmark is still required before claiming it improves answer quality.

- 2026 retrieval comparison: <https://arxiv.org/abs/2604.01733>
- Qwen3 Reranker model card: <https://huggingface.co/Qwen/Qwen3-Reranker-0.6B>
- GGUF conversion and llama.cpp setup: <https://huggingface.co/gorse-io/Qwen3-Reranker-0.6B-GGUF>
