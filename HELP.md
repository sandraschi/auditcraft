# AuditCraft Help & Operator Manual

## 1. Get Started
1. **Launch:** Run `.\start.ps1` (or `mcp-central-docs\starts\auditcraft-start.bat`) to open the native `egui` workstation.
2. **Seed Demo Data:** Click **Seed Demo** in the toolbar (or `File -> Seed Demo Traces`) to populate two realistic multi-agent traces, including a 3-hit `muse-spark-4090` retry loop.
3. **Inspect the Causal Waterfall:** Select `trace-goliath-refactor-01` in the left trace list to inspect the indented parent-child execution tree and click any row to inspect its `BLAKE3` fingerprint and JSON payload in the right Metadata sidebar.
4. **Verify Chain Integrity:** Click **Verify Chain** (or `Commands -> Verify Chain Integrity`) to prove every row matches its `BLAKE3` fingerprint and sequential genesis chain hash.
5. **Take an Atomic Backup:** Use `File -> Export Atomic Snapshot...` (or `auditcraft-mcp backup <path>`) to write a self-contained SQLite `VACUUM INTO` snapshot safe for LifeboatCraft.

## 2. Functions
- **Append-Only SQLite WAL + FTS5 Ledger:** SQLite `BEFORE UPDATE` and `BEFORE DELETE` triggers reject mutation of `audit_events`.
- **Causal Execution Waterfall (O(N)):** Reconstructs parent-child trees using `UUIDv7` `event_id` and `parent_event_id`, handling orphans and cycles safely.
- **Real-Time BLAKE3 Loop Detector:** Fingerprints `(source_agent, tool_name, payload_json)` on ingestion and flags `LOOP_DETECTED` when `hit_count >= 3` within one trace.
- **Local vs. Cloud Cost Accountant:** Enforces 0 micro-USD for `local_gpu` calls and tracks `cloud_api` spend per provider and per agent.
- **Trade-Dress Skinning & Sidebars:** 9 curated studio palettes (including high-contrast Daylight Studio), hideable left navigation sidebar, hideable right AI Chat (`Ctrl+J`) & Metadata sidebar, and full LLM Settings.

## 3. Usage (GUI, CLI & MCP)
- **GUI:** `.\start.ps1` (incremental build + run) or `.\start.ps1 -Smoke` (headless check).
- **CLI (`--json`):**
  - `auditcraft-mcp demo --json`
  - `auditcraft-mcp loops --json`
  - `auditcraft-mcp costs --json`
  - `auditcraft-mcp verify --json`
  - `auditcraft-mcp backup C:\Backups\auditcraft-snap.db --json`
  - `auditcraft-mcp skills list --json`
- **MCP `2026-07-28` Stdio:** `auditcraft-mcp mcp` (10 tools + `skill://auditcraft-workflow/SKILL.md` resource).
- **Opt-in Tailnet SSE Web:** `auditcraft-mcp web --bind 127.0.0.1:11265` (off by default).

## 4. Tips & Tricks
- Press **`Ctrl+K`** for the Command Palette, **`Ctrl+J`** to toggle the right AI Chat / Metadata dock, **`Ctrl+B`** to toggle the horizontal tab bar, and **`Ctrl + Mouse Wheel`** to zoom.
- Cycle trade-dress skins from the top toolbar or `View -> Skin`; toggle Light/Dark instantly with the Sun/Moon button.
- In the AI Chat dock, click **View Prompt** to inspect the exact bundled skill + live status preprompt sent to your local Ollama model.

## 5. Common Pitfalls & Safety
- **Never raw-copy `auditcraft.db` while active:** SQLite `WAL` mode keeps recent commits in `auditcraft.db-wal`. Always use `auditcraft-mcp backup <dest>` (`VACUUM INTO`) or VSS-quiesced LifeboatCraft snapshots so the `BLAKE3` chain is never split mid-checkpoint.
- **Append-only means immutable:** Agents cannot delete or edit historical rows. Use a fresh `--db` path for throwaway experiments.
- **No fake LLM fallbacks:** If Ollama is stopped or no model is selected in **LLM & Settings**, the AI Chat dock reports the real error and refuses to fabricate an answer.

## 6. Planned Extensions
- v0.2: Direct `AuditCraftView` embedding inside `devcraft` and `aicraft`.
- v0.2: `egui_kittest` golden PNG regression suite and OpenTelemetry OTLP ingestion.
- v0.2: Active circuit-breaker webhook into `SpringboardCraft`'s global master kill switch on `LOOP_DETECTED`.

## 7. Other Crafts
| Craft App | Relationship |
|---|---|
| `SanctuaryCraft` | Emits every memory mutation, egress gate decision, and handoff envelope verification into AuditCraft. |
| `SpringboardCraft` | Emits a root `UUIDv7` `trace_id` on every fired scheduled trigger. |
| `DevCraft` | Links git checkpoints and repo claims to `trace_id`s and embeds `AuditCraftView`. |
| `AICraft` | Streams `local_gpu` vs `cloud_api` routing and token cost events into AuditCraft. |
| `LifeboatCraft` | Backs up AuditCraft's append-only WAL ledger via `VACUUM INTO` / VSS-consistent snapshots. |
| Storytold (`WordCraft`, `GridCraft`, `DeckCraft`) | Downstream report targets for cost summaries and post-mortem waterfalls. |
