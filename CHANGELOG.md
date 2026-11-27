# Changelog

All notable changes to AuditCraft are documented in this file.

## [Unreleased]

### Changed
- Deepened `HELP.md` into a 10-section operator manual with full CLI reference, MCP probe guide, trade-dress guide, troubleshooting matrix, and FAQ.

## [0.1.0-alpha.1] - 2026-11-27

### Added
- Initial 3-crate Pure-Rust ArtCraft workspace (`auditcraft-core`, `auditcraft-mcp`, `auditcraft-app`).
- Embedded SQLite `WAL` + `FTS5` append-only causal telemetry ledger with SQL triggers preventing `UPDATE`/`DELETE` on `audit_events`.
- `UUIDv7` + `parent_event_id` $O(N)$ causal execution waterfall reconstruction.
- Real-time `BLAKE3` loop detector flagging >= 3 identical `(source_agent, tool_name, payload_json)` calls per trace.
- Strict separation of `local_gpu`, `cloud_api`, `mcp_stdio`, and `system` latency, token, and micro-dollar cost telemetry.
- Universal `Command::dispatch` bus shared across CLI (`--json`), MCP `2026-07-28` stdio server, opt-in Tailnet `axum` SSE companion (`web`), and `egui` desktop studio (`gui`).
- Deterministic synthetic `demo` seeder (`data_origin = "demo"`) with multi-agent handoffs, a 3-hit retry loop, and guardrail events.
- Embeddable `AuditCraftView` widget surface for host Craft apps (`devcraft`, `aicraft`).
- Comprehensive `docs/PRD.md`, `README.md` with honest feature matrix, dual `MIT OR Apache-2.0` licensing, `NOTICE`, and `ATTRIBUTION.md`.
