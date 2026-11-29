# DOMINION persistent memory: audit and staged design

## Existing branch1 structure audited

- `src/db.rs` owns a schemaless JSON `records` table and a SQLite `messages` table. SQLite runs in WAL mode, enables foreign keys and a 5-second busy timeout, and `Store::backup_to` uses `VACUUM INTO` for a consistent database snapshot.
- `src/addons/knowledge/memory.rs` already enforces scoped visibility, exact source quotes, superseded facts, source-message evidence, historical recall, a local semantic candidate cache, and bounded prompt context. The lexical/Korean bigram scorer is still a fallback, while a custom weighted score and `evidence-lineage-2026` label still govern parts of ranking; the label does not prove a published algorithm.
- `src/addons/knowledge/chat_context.rs` sends a bounded set of selected facts and source-light prompt text. Owner preferences are also projected through `room_state`; they are not a replacement for the underlying transcript.
- `src/addons/integrations/attachments.rs` stored original files outside SQLite. Before this change the encrypted database backup therefore did not include new attachments; PDF bytes were retained but not extracted for chat.
- `src/addons/strategies/algorithms.rs` and `crates/dominion-algorithms/src/kernels.rs` register memory retrieval, reranking, importance, and forgetting variants. Existing memory ranking executes the semantic/lexical path plus host-side evidence checks; it does not execute MemLoc or Graphiti.
- Encrypted backups are built in `src/addons/operations/maintenance.rs`; restore swaps the SQLite database and vault key. Keeping binary sources in SQLite puts them inside the existing atomic backup/restore boundary.

## Research screened for DOMINION

- **Memora / FAMA (ACL Findings 2026):** evaluate remembering, reasoning, and recommending while penalizing answers that rely on obsolete or invalidated memories. Adopt its evaluation principle for the next memory benchmark: old-value recall and current-value recall must be scored separately. [Paper](https://aclanthology.org/2026.findings-acl.1337/) · [released benchmark and evaluator](https://github.com/geniesinc/Memora).
- **MemLoc (EMNLP 2026):** uses Retrieve–Localize–Generate, routes across memory granularities, expands over a memory graph, then localizes evidence before generation. This is a useful later retrieval experiment, but its learned locator expects trained 4B/8B weights and additional inference; it is not copied into the online path or claimed as implemented. [Paper implementation](https://github.com/Nikol-coder/MemLoc).
- **Graphiti (open source):** retains source episodes and represents changing relationships with valid-time and observed-time fields; its contradiction path invalidates an old edge instead of erasing it. The temporal/provenance data model is applicable, but its graph database and LLM-heavy ingestion stack are not required for the first SQLite-backed step. [Repository](https://github.com/getzep/graphiti) · [MCP episode API](https://github.com/getzep/graphiti/blob/main/mcp_server/README.md).
- **EmbeddingGemma 2 (Hugging Face):** a local multimodal embedding family covering text, image, video, and audio in a shared vector space. The installed local configuration previously measured in this repo is the 270M text variant; that is not evidence that image/audio embeddings are wired into DOMINION. [Model card](https://huggingface.co/google/embeddinggemma-2).
- **Community reports:** 2026 LocalLLaMA discussions emphasize that memory benchmarks differ in what they call “memory” and that silent misses, temporal updates, and cross-agent consistency are under-tested. These are qualitative signals, not benchmark evidence. [Discussion](https://www.reddit.com/r/LocalLLaMA/comments/1qixw4q/is_there_a_standard_set_of_benchmarks_for_memory/).

## Implemented in this pass

- Added a SHA-256 checked `message_archive` source table. New messages enter it in the same SQLite transaction as the active transcript; opening an existing database idempotently backfills the current messages. Clearing the active transcript no longer destroys its source evidence.
- Memory lineage checks now resolve source messages through this archive. The memory context manifest carries original message IDs and local source URLs, and `/api/memory/sources/:id` returns only a digest-verified source.
- Added `attachment_blobs` to SQLite. New attachment bytes and metadata commit together, with a SHA-256 digest. Existing file-backed attachments migrate on read or before an encrypted backup. This makes attachment originals travel inside the established database backup/restore mechanism rather than alongside it.
- Added local `pdf-extract` 0.12.1. The immutable PDF bytes remain the source; extracted text is a separate derived record with source attachment ID, source digest, and extractor version. The chat receives extracted text as untrusted quoted data.
- PDF extraction also creates partition-scoped overlapping document chunks in the existing retrieval path. Candidate selection uses the registered local semantic scorer when available and the existing lexical fallback; source attachment bytes are verified before a chunk receives source-backed evidence tier. Memory context manifests link back to the original PDF.
- The Memory page now opens original message evidence on demand and links directly to the original attachment instead of showing only opaque source IDs.
- Focused tests cover source recovery after chat clear, evidence lineage after clear, attachment transaction/hash verification, encrypted backup recovery of attachment bytes, and local PDF extraction.

## Remaining work before the memory system is complete

- Add an append-only temporal event/relation ledger for current facts, revisions, decisions, and explicit change rationales. The existing `memory` record currently updates active/superseded status in place.
- Add image OCR/vision embeddings, audio transcripts, and automatic event/entity linking. PDF text is searchable across later conversations; handwritten/scanned PDF OCR is not included.
- Add export/import for originals and manifests, plus explicit user-controlled deletion/tombstones and backup restore validation for attachments.
- Replace uncalibrated ranking labels and quality proxies only after implementing registry-executed retrieval stages and measuring them on DOMINION fixtures. Do not call the current lexical overlap or custom score a validated 2026 algorithm.
- Build the requested fixtures (fact, temporal update, rationale, image, PDF, relation, contradiction, source trace), report recall/FAMA-style obsolete-memory penalties, latency, and prompt-token counts across all four branches.
