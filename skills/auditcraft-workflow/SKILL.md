---
name: auditcraft-workflow
description: Use when logging multi-agent tool calls, inspecting causal waterfalls, detecting BLAKE3 retry loops, auditing local-vs-cloud costs, or taking atomic WAL snapshots with AuditCraft.
---

# AuditCraft Workflow Skill

AuditCraft is a pure-Rust, local-first causal telemetry engine backed by an append-only SQLite WAL + FTS5 ledger.

## Core Tools
- `audit_log_event`: Append a structured event with `trace_id`, `parent_event_id`, `source_agent`, `provider_type` (`local_gpu`, `cloud_api`, `mcp_stdio`, `system`), `tool_name`, and `payload_json`. Automatically computes a `BLAKE3` fingerprint and flags `LOOP_DETECTED` on the 3rd identical call in a trace.
- `audit_query_events`: Filter events by `trace_id`, `source_agent`, `provider_type`, `flagged_only`, or safe `fts_query`.
- `audit_get_trace_tree`: Reconstruct the depth-ordered O(N) causal execution waterfall for a `trace_id`.
- `audit_list_traces`: Summarize recent traces with event counts, flagged loop counts, and cloud micro-dollar totals.
- `audit_list_loops`: Inspect active and historical `BLAKE3` loop alerts (`hit_count >= 3`).
- `audit_cost_summary`: Compare zero-cost `local_gpu` inference against `cloud_api` micro-dollar spend.
- `audit_verify_integrity`: Re-verify every stored `BLAKE3` fingerprint and sequential chain hash from genesis.
- `audit_backup_snapshot`: Export an atomic, single-file SQLite `VACUUM INTO` snapshot safe for LifeboatCraft backup.
- `audit_seed_demo`: Idempotently seed deterministic demo traces labeled `demo`.
- `audit_skill_read`: Read bundled skills from inside the binary.

## Everyday Flows
1. **Investigate a runaway worker:** Call `audit_list_loops`, then pass the offending `trace_id` to `audit_get_trace_tree` to find the parent decision that spawned the loop.
2. **Audit spend:** Call `audit_cost_summary` to verify `local_gpu` calls stay at 0 USD while `cloud_api` calls are tracked in micro-dollars.
3. **Backup before maintenance:** Call `audit_backup_snapshot` (or CLI `auditcraft-mcp backup <path>`) rather than raw-copying `.db` while `.db-wal` is active.
