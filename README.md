# AuditCraft

**Pure-Rust, local-first causal telemetry engine, real-time `BLAKE3` loop detector, and multi-mode inspector for multi-agent fleets.**

Part of the **Sovereign Craft Suite / Agent Control Plane Trio** (alongside `SanctuaryCraft` and `SpringboardCraft`).

---

## Why AuditCraft?

When multiple AI agents (cloud frontier models, local RTX 4090 weights, MCP tool servers, and autonomous harnesses) coordinate through shared files, blackboards, and tool calls, failures rarely announce themselves cleanly. A local worker enters a silent retry loop burning GPU watts; a router dispatches on a stale heuristic; context bleeds across sessions with no causal trail.

AuditCraft replaces opaque log files and cloud APM subscriptions with a single, zero-dependency Rust engine backed by an **append-only SQLite `WAL` + `FTS5` ledger**:

- **Causal Execution Waterfall ($O(N)$):** Every event carries a time-sortable `UUIDv7` (`event_id`), `trace_id`, and optional `parent_event_id`.
- **Real-Time `BLAKE3` Loop Detection:** Every ingested call is fingerprinted over `(source_agent, tool_name, payload_json)`. Repeating an identical call >= 3 times within a trace automatically flags `LOOP_DETECTED`.
- **Tamper-Evident Append-Only Chain:** SQLite triggers block `UPDATE` and `DELETE` on `audit_events`, and every row links a sequential `BLAKE3` chain hash verifiable via `audit_verify_integrity`.
- **FTS5 Full-Text Search:** Instant lexical filtering across agent names, tools, payloads, and flag reasons.
- **Local vs. Cloud Cost Separation:** Keeps zero-cost `local_gpu` inference cleanly separated from `cloud_api` micro-dollar spend.

---

## Architecture (3-Crate ArtCraft Standard)

```text
                       crates/auditcraft-core (L1)
        (SQLite WAL + FTS5 / UUIDv7 Causal DAG / BLAKE3 Loop Detector /
            Chain Integrity / Cost Accountant / Command::dispatch)
                                   ^
             +---------------------+---------------------+
             |                                           |
     crates/auditcraft-mcp (L2)                  crates/auditcraft-app (L3)
  (clap CLI + MCP 2026-07-28 stdio           (Native egui/eframe Desktop Studio
    + opt-in Tailnet axum SSE web)             + embeddable AuditCraftView)
```

---

## Feature Matrix (Implementation Honesty Standard)

| Feature | Status | Notes |
|---|---|---|
| Append-only SQLite `WAL` + `FTS5` ledger with mutation-blocking triggers | `Implemented` | `auditcraft-core::store` |
| `UUIDv7` + `parent_event_id` $O(N)$ causal execution waterfall | `Implemented` | `auditcraft-core::dag` |
| Real-time `BLAKE3` 3-hit loop detector | `Implemented` | Flags `LOOP_DETECTED` on ingestion |
| Sequential `BLAKE3` chain-hash integrity verifier | `Implemented` | `audit_verify_integrity` |
| Strict `local_gpu` / `cloud_api` / `mcp_stdio` / `system` cost accounting | `Implemented` | `audit_cost_summary` |
| CLI (`--json`) + MCP `2026-07-28` stdio server (`auditcraft-mcp`) | `Implemented` | Pure JSON-RPC on `stdout`, logs on `stderr` |
| Deterministic `demo` trace & loop seeder (`data_origin = "demo"`) | `Implemented` | `auditcraft-mcp demo` |
| Native `egui`/`eframe` desktop studio + embeddable `AuditCraftView` | `Implemented` | High-contrast Light/Dark, `Ctrl+Wheel` zoom, `--smoke` |
| Opt-in Tailnet `axum` HTTP/SSE live companion (`auditcraft-mcp web`) | `Implemented` | Off by default; loopback bind by default |
| `devcraft` / `aicraft` host embedding of `AuditCraftView` | `Planned` | v0.2.0 |
| OpenTelemetry OTLP ingestion & `egui_kittest` golden PNG suite | `Planned` | v0.2.0 |

---

## Quick Start

```powershell
# 1. Seed realistic multi-agent demo traces (including a 3-hit retry loop)
cargo run -p auditcraft-mcp -- demo

# 2. Launch the native egui desktop inspector
cargo run -p auditcraft-app

# 3. Headless CI smoke test (exits 0 without opening a window)
cargo run -p auditcraft-app -- --smoke

# 4. Run as an MCP 2026-07-28 stdio server
cargo run -p auditcraft-mcp -- mcp

# 5. Query loops or costs from the CLI (JSON on stdout)
cargo run -p auditcraft-mcp -- loops --json
cargo run -p auditcraft-mcp -- costs --json
cargo run -p auditcraft-mcp -- verify --json

# 6. Opt-in Tailnet HTTP/SSE live dashboard (off by default, claimed port 11265)
cargo run -p auditcraft-mcp -- web --bind 127.0.0.1:11265
```

---

## Documentation & Licensing

- **Product Requirements:** [docs/PRD.md](docs/PRD.md)
- **Agent Guidelines:** [AGENTS.md](AGENTS.md)
- **Changelog:** [CHANGELOG.md](CHANGELOG.md)
- **License:** Dual-licensed under **MIT OR Apache-2.0** ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). See [NOTICE](NOTICE) and [ATTRIBUTION.md](ATTRIBUTION.md).
