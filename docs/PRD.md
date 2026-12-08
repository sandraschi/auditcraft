---
title: "PRD: AuditCraft"
category: project
status: building
audience: internal
last_updated: 2026-11-27
---

# PRD: AuditCraft

## Part 1: What AuditCraft Is (For Founders & Friends)

Before a tax advisor, bank, investor, or compliance reviewer looks at your small business records, you want to know whether your own house is in order — without waiting for a painful surprise letter six months later.

**AuditCraft** is a local-first internal review and compliance checkup desk for small businesses. It inspects your records, flags missing receipts, broken sequences, overdue deadlines, or policy gaps, and produces clear, plain-language audit trails and findings checklists you can work through calmly on your own computer.

**What AuditCraft deliberately does not do:** It does not act as a certified external auditor (Wirtschaftspruefer) and never transmits findings to third parties automatically. It is your private pre-flight check so nothing catches you off guard.

---

## Part 2: Engineering & Acceptance Specification

## 0. One Paragraph

AuditCraft is a pure-Rust, local-first causal telemetry ledger, real-time `BLAKE3` loop detector, and multi-mode inspector (`gui`, `mcp`, `web`, `demo`) for multi-agent engineering fleets. Built on embedded SQLite `WAL` + `FTS5` with zero cloud dependencies, it gives a single human architect (Sandra on Goliath) tamper-evident causal visibility into every tool call, sub-agent handoff, retry loop, and local-vs-cloud token spend across Claude, Gemini, local RTX 4090 models, `devcraft`, `aicraft`, `rsicraft`, `sanctuarycraft`, `springboardcraft`, and Storytold Craft apps.

## 1. Problem and Users

- **Operator problem today:** Multi-agent runs across Goliath (cloud frontier models + local Ollama RTX 4090 + MCP servers + autonomous harnesses) suffer from unobserved inter-agent state drift ("gossip"): a local worker enters a silent retry loop burning 300W of GPU power, a router dispatches a task on a stale heuristic, or context bleeds between sessions with no unified causal trail. Existing logs are scattered across terminal scrollbacks, per-repo markdown files, and incompatible JSONL dumps.
- **Agent users:**
  - Local and cloud agents (Claude Code, Antigravity, OpenCode, Cursor, Fritz `fleet-agent-mcp`, `jev-mcp`) calling `audit_log_event` and `audit_list_loops` over MCP `2026-07-28` stdio (or via the `craft-ai-mcp` gateway).
  - Companion Control Plane apps (`SanctuaryCraft`, `SpringboardCraft`) writing every memory mutation, egress decision, trigger firing, and cross-node handoff as an immutable causal event.
- **Human users:** Primary operator Sandra Schipal on Windows 11 desktop (`egui` studio) and optionally over Tailscale mobile/iPad via the opt-in `web` SSE companion. Secondary: Storytold ArtCraft Beta community users evaluating a local-first MCP observability tool.

## 2. Premise Check (Six Questions)

1. **Why must this exist as its own repo rather than a tab inside `devcraft` or `aicraft`?** Separation of duties: an append-only audit ledger must remain independent of the tools it audits. Co-locating it inside `devcraft` or `aicraft` couples telemetry ingestion to git/routing code and breaks tamper-evidence. Instead, `auditcraft-app` exports an embeddable `AuditCraftView` so `devcraft` and `aicraft` can render the real ledger without duplicating it.
2. **Status quo alternative:** Reading raw terminal logs, `observability-mcp` (legacy Python), or paid cloud APMs (Langfuse/LangSmith/Datadog). Cloud APMs violate local-first sovereignty and add recurring subscriptions; raw logs lack causal trees, FTS5 search, and automatic loop detection.
3. **Why now (2026-11-27)?** Multi-agent swarms on Goliath now outpace linear human diff reading. Furthermore, `AuditCraft` is the foundational layer required by `SanctuaryCraft` (memory provenance/egress audit) and `SpringboardCraft` (scheduled trigger tracing).
4. **What is the smallest concrete proof of value?** Seeding a multi-agent trace with a 3-hit silent retry loop, reconstructing the $O(N)$ causal waterfall in < 4 ms, flagging `LOOP_DETECTED` automatically on the 3rd identical `BLAKE3` fingerprint, and querying it identically from CLI, MCP stdio, and `egui`.
5. **What fails if we skip it?** Silent retry loops keep burning RTX 4090 watts and cloud API tokens; `SanctuaryCraft` and `SpringboardCraft` have no shared tamper-evident ledger.
6. **Reversibility:** Pure local SQLite file (`auditcraft.db`) with open schema and JSON export; zero vendor lock-in.

## 3. Prior Art and Upstream

| Thing | Relationship | Version / License | Notes |
|---|---|---|---|
| `storytold/craft-libs` | Adopt Tier A leaf crates (post-v0.1 or pinned) | MIT OR Apache-2.0 | `craft-atomic`, `craft-mcp-server`, `craft-sqlite`, `craft-testkit` |
| `devcraft` | Embed `AuditCraftView` | MIT | Links git checkpoints and repo claims to `trace_id`s |
| `aicraft` | Stream routing & cost events | MIT | Emits `local_gpu` vs `cloud_api` completion telemetry |
| `rsicraft` | Stream evolution traces | MIT OR Apache-2.0 | Logs search generations and amplification gates |
| `observability-mcp` | Supersede for agent telemetry | Legacy Python | Replaced by zero-dependency native Rust binary |
| Langfuse / LangSmith | Ignore (cloud SaaS) | Proprietary / MIT | Cloud-centric, heavy Postgres/ClickHouse stack |

## 4. Goals (Testable)

1. **Zero-panic, zero-unsafe core:** `cargo clippy --workspace --all-targets --all-features -- -D warnings` with `#![forbid(unsafe_code)]` and `deny(unwrap_used, expect_used, panic, todo, unimplemented)`.
2. **Deterministic $O(N)$ causal waterfall:** Reconstruct depth-indented parent-child trees for 10,000 events in under 50 ms on Goliath, handling orphan/out-of-order parent IDs gracefully without panicking.
3. **Real-time `BLAKE3` loop detection:** Automatically flag `is_flagged = true` with `flag_reason = "LOOP_DETECTED"` on the 3rd identical `(source_agent, tool_name, payload_json)` within a trace, verified by unit and hostile-input tests.
4. **Tamper-evident append-only SQLite `WAL`:** SQLite `BEFORE UPDATE` and `BEFORE DELETE` triggers reject mutation of `audit_events`; `audit_verify_integrity` verifies stored `blake3_fp` and chain digests across all rows.
5. **Instantaneous `FTS5` search:** Full-text search across `source_agent`, `tool_name`, `payload_json`, and `flag_reason` backed by automatic SQLite insert triggers.
6. **Strict local vs. cloud cost accounting:** Separate `local_gpu` (0 USD API cost), `cloud_api` (`cost_micro_usd`), `mcp_stdio`, and `system` telemetry in `audit_cost_summary`.
7. **Parity across all surfaces:** CLI (`--json`), MCP `2026-07-28` stdio, opt-in `web` SSE, and `egui` desktop studio execute the exact same `auditcraft_core::dispatch` command bus.
8. **Desktop ergonomics & CI smoke:** High-contrast Light and Dark themes, `Ctrl + mouse wheel` zoom, `--smoke` headless exit-0 check, and >= 25 passing workspace tests in v0.1.0-alpha.1.

## 5. Non-Goals

- Cloud telemetry sync, multi-tenant auth, or SaaS billing (permanently out of scope).
- Agent scheduling or model routing (`springboardcraft` and `aicraft` own those).
- OpenTelemetry OTLP gRPC collector ingestion (deferred to v0.2).
- `egui_kittest` golden PNG diff suite and `craft-ui` Tier B migration (deferred to v0.2).
- Automatic process termination when a loop is detected (v0.1 flags and alerts; active circuit-breaking integrates with `SpringboardCraft` kill switch in v0.2).

## 6. Surfaces

- [x] Core library (`crates/auditcraft-core`) -- L1 domain, SQLite `WAL` + `FTS5`, causal DAG, `BLAKE3` loop detector, cost accountant, `Command::dispatch`
- [x] Storage (`auditcraft.db`, SQLite `WAL` in `%LOCALAPPDATA%\AuditCraft\` or `--db <PATH>`)
- [x] MCP server (`crates/auditcraft-mcp`, MCP `2026-07-28` stdio JSON-RPC)
- [x] CLI verbs (`auditcraft-mcp log|query|trace|loops|costs|verify|demo|mcp|web`)
- [x] `egui` desktop app (`crates/auditcraft-app`, `auditcraft` binary + embeddable `AuditCraftView`, high-contrast Light/Dark, `Ctrl+Wheel` zoom, `--smoke`)
- [x] Opt-in Tailnet `axum` HTTP/SSE companion (`auditcraft-mcp web --bind 127.0.0.1:<PORT>`, off by default)

## 7. Interfaces

### 7.1 SQLite Schema (`auditcraft-core`)
- `audit_events`: `seq` (INTEGER PRIMARY KEY AUTOINCREMENT), `event_id` (UUIDv7 UNIQUE), `trace_id`, `parent_event_id`, `timestamp_ms`, `source_agent`, `provider_type`, `tool_name`, `payload_json`, `blake3_fp`, `chain_hash`, `latency_ms`, `tokens_in`, `tokens_out`, `cost_micro_usd`, `is_flagged`, `flag_reason`, `data_origin`.
- `audit_events_fts`: `FTS5` virtual table synced via `AFTER INSERT` trigger.
- `audit_events_no_update` & `audit_events_no_delete`: `BEFORE UPDATE` / `BEFORE DELETE` triggers calling `RAISE(ABORT, 'audit_events is append-only')`.
- `loop_counters`: `(trace_id, blake3_fp)` primary key tracking `hit_count`, `first_seen_ms`, `last_seen_ms`, `alerted`.

### 7.2 Universal Command Bus & MCP Tools (`2026-07-28`)
All tools accept underscore names (`audit_log_event`) and dotted aliases (`audit.log_event`):
1. `audit_log_event` -- append event, compute `BLAKE3` fingerprint + chain hash, run 3-hit loop detector.
2. `audit_query_events` -- filter by `trace_id`, `source_agent`, `provider_type`, `flagged_only`, `fts_query`, `limit`.
3. `audit_get_trace_tree` -- $O(N)$ causal execution waterfall with `depth` and parent links.
4. `audit_list_loops` -- return all flagged loop alerts (`hit_count >= 3`) and offending fingerprints.
5. `audit_cost_summary` -- aggregate event counts, latency, tokens, and `cost_micro_usd` grouped by `provider_type` and `source_agent`.
6. `audit_verify_integrity` -- re-verify every row's `blake3_fp` and sequential `chain_hash` from genesis.
7. `audit_seed_demo` -- idempotently seed realistic multi-agent demo traces (`data_origin = "demo"`).

### 7.3 Opt-in Web SSE Endpoints (`auditcraft-mcp web`)
- `GET /api/health` -- JSON status (`{"status":"ok","service":"auditcraft"}`).
- `GET /api/traces` -- recent trace summaries.
- `GET /api/loops` -- active loop alerts.
- `GET /api/costs` -- cost summary.
- `POST /api/events` -- ingest event over HTTP (pushes immediately to SSE subscribers).
- `GET /api/stream` -- live Server-Sent Events (`text/event-stream`) for remote Tailscale monitoring.
- `GET /` -- lightweight self-contained HTML live dashboard for iPad/mobile over Tailscale.

## 8. Security & Hostile-Input Boundary

- All payload sizes bounded (`<= 1 MiB` per event `payload_json`), identifier lengths bounded (`<= 256` chars), query limits clamped (`1..=5000`).
- FTS5 user queries are safely quoted/sanitized so malformed operator syntax (`"unclosed`, `NOT OR`) never crashes or errors silently.
- Append-only SQL triggers enforce immutability even if an agent has SQLite access.
- `web` mode defaults to `127.0.0.1` loopback and is strictly opt-in; never auto-started by `gui` or `mcp`.

## 9. Verification & Ship Plan

1. **Day 1 (2026-11-27) -- v0.1.0-alpha.1:** Complete 3-crate workspace, >= 25 unit + integration + hostile-input + chain-integrity + MCP-dispatch tests, `clippy -D warnings`, `fmt --check`, `--smoke` pass, live MCP stdio probe verified.
2. **Next (v0.2.0):** Wire `AuditCraftView` into `devcraft` and `aicraft`, register in `craft-ai-mcp` `apps.json`, add `egui_kittest` golden snapshots, and connect `SanctuaryCraft` + `SpringboardCraft` emitters.
