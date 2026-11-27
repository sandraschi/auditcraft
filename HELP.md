# AuditCraft Help and Operator Manual

## 1. Get Started

1. **Launch:** Run `.\start.ps1` (or `mcp-central-docs\starts\auditcraft-start.bat`) to open the native egui workstation. First run creates `%LOCALAPPDATA%\AuditCraft\auditcraft.db` in SQLite WAL mode.
2. **Seed Demo Data:** Click **Seed Demo** in the toolbar (or `File -> Seed Demo Traces`). This inserts two deterministic traces including `trace-goliath-refactor-01` with a 3-hit `muse-spark-4090` retry loop. Expect `Events: N`, `Flagged Loops: 1` in the cost strip.
3. **Inspect the Causal Waterfall:** Select `trace-goliath-refactor-01` in the left trace list. The center panel shows the indented parent-child tree built from `event_id` / `parent_event_id` (UUIDv7, time-sortable). Click any row to see its BLAKE3 fingerprint and JSON payload in the right Metadata sidebar.
4. **Verify Chain Integrity:** Click **Verify Chain** (or `Commands -> Verify Chain Integrity`). Expect `ok: true`. If any row was edited outside the app, verification reports the first mismatched `event_id`.
5. **Take an Atomic Backup:** Use `File -> Export Atomic Snapshot...` (or `auditcraft-mcp backup <dest>`). This runs SQLite `VACUUM INTO`, producing a single-file snapshot safe for LifeboatCraft. Never raw-copy the live `.db` file.

## 2. Functions

| Function | Where | Notes |
|---|---|---|
| Append-only SQLite WAL + FTS5 ledger | `auditcraft-core::store` | `BEFORE UPDATE` / `BEFORE DELETE` triggers reject mutation of `audit_events` |
| Causal execution waterfall O(N) | `AuditCraftView::show_waterfall` | Handles orphans and cycles safely; orphans listed as roots |
| Real-time BLAKE3 loop detector | ingestion path | Fingerprint over `(source_agent, tool_name, payload_json)`; `hit_count >= 3` in one trace flags `LOOP_DETECTED` |
| Local vs cloud cost accountant | `CostSummary` strip | `local_gpu` calls enforce 0 micro-USD; `cloud_api` tracked per provider and agent |
| Chain integrity verifier | `audit_verify_integrity` | Sequential BLAKE3 chain hash from genesis; reports first bad row |
| FTS5 full-text search | Events tab | Filters across agent names, tools, payloads, flag reasons |
| Trade-dress workstation | `auditcraft-app` | 9 skins, 7 backdrops, Sun/Moon toggle, skin cycler, hideable sidebars, AI Chat dock |

## 3. Usage

### GUI

- `.\start.ps1` for incremental build and run.
- `.\start.ps1 -Smoke` for headless CI check (opens in-memory DB, renders once, exits 0).
- Tabs: **Waterfall**, **Events**, **Loops**, **Costs**, **LLM Settings**.
- Left sidebar: trace list with search. Right sidebar: **AI Chat (Ctrl+J)** and **Metadata** tabs.
- Status bar shows `DB: <path>` and `Zoom: N%`.

### CLI (`--json` global flag for machine output)

Global flags: `--db <path>`, `--json`.

| Command | Example | What it does |
|---|---|---|
| `mcp` | `auditcraft-mcp mcp` | Starts MCP 2026-07-28 JSON-RPC stdio server. stdout is pure JSON-RPC; logs go to stderr |
| `demo` | `auditcraft-mcp demo --json` | Seeds deterministic demo traces labeled `demo` |
| `record` | `auditcraft-mcp record --trace-id T --source-agent A --tool-name Tl --json` | Appends one telemetry event; provider via `--provider-type local_gpu\|cloud_api\|mcp_stdio\|system` |
| `query` | `auditcraft-mcp query --trace-id T --flagged-only --limit 50 --json` | Queries events with trace, agent, provider, flagged, or `--fts-query` filters |
| `waterfall` | `auditcraft-mcp waterfall --trace-id T --json` | Reconstructs parent-child execution tree |
| `traces` | `auditcraft-mcp traces --limit 50 --json` | Lists recent traces |
| `loops` | `auditcraft-mcp loops --json` | Lists BLAKE3 loop alerts |
| `costs` | `auditcraft-mcp costs --json` | Prints local vs cloud token and spend summary |
| `verify` | `auditcraft-mcp verify --json` | Verifies fingerprints and chain hashes from genesis |
| `backup` | `auditcraft-mcp backup C:\Backups\audit-snap.db --json` | Atomic `VACUUM INTO` snapshot |
| `skills` | `auditcraft-mcp skills list --json` | Inspects bundled Agent Skills (`skill://auditcraft-workflow/SKILL.md`) |

### MCP 2026-07-28 stdio

- Launch: `auditcraft-mcp mcp` (10 tools + `skill://auditcraft-workflow/SKILL.md` resource).
- Probe: `initialize` then `tools/list` then `tools/call`. Use `tools/list` as source of truth for exact tool names.
- Verified tool areas: event record, event query, waterfall, traces, loops, costs, integrity verify, backup snapshot, skill read, identity.
- Opt-in Tailnet SSE web: `auditcraft-mcp web --bind 127.0.0.1:11265` (off by default; desktop GUI binds zero ports).

## 4. Trade Dress (standard across Sovereign Craft Suite)

9 studio skins (DJCraft presets): Battle Console, Club Dark, Midnight Booth, Carbon Deck, Shocking Pink Club, Synthwave Outrun, Star Trek LCARS, Baroque Velvet and Gold, Daylight Studio (high-contrast light).

7 procedural backdrops: Solid, Brushed Metal, Carbon Weave, Sparkle Club, Starfield Warp, Baroque Gold Damask, Robot Circuit and Gears. Each skin has a recommended backdrop; you can override in Settings.

Card borders: `decorated_card` frames with Clean, Ornate Double Border, LCARS Bracket, and Neon Glow styles. Selected or flagged rows use accent or danger borders.

Controls:

- Top tab bar: `Skin: <name>` button cycles through all 9 (`cycle_skin`). `Light` / `Dark` button toggles between Daylight Studio and your last dark skin.
- Settings tab lists all 9 skins and all 7 backdrops as clickable swatches.
- `Ctrl + Mouse Wheel` zooms every window. Zoom percent shows in the status bar.
- Hideable left navigation sidebar, hideable right AI Chat and Metadata sidebar, hideable tab bar (`Ctrl+B`).

## 5. Tips and Tricks

| Shortcut | Action |
|---|---|
| `Ctrl+K` | Command Palette |
| `Ctrl+J` | Toggle right AI Chat / Metadata dock |
| `Ctrl+B` | Toggle horizontal tab bar |
| `Ctrl + Wheel` | Zoom in / out |
| `F1` | Help Center |

- In the AI Chat dock, click **View Prompt** to inspect the exact bundled skill plus live status preprompt sent to your local Ollama model (`num_ctx: 16384`).
- LLM Settings supports local-first Ollama endpoints. If Ollama is stopped or no model is selected, the chat reports the real error and refuses to fabricate an answer.
- Use `--fts-query "retry loop"` in CLI or the Events tab search box for instant lexical filtering.
- Cost strip colors: local GPU badge vs cloud badge; flagged loops turn red when greater than 0.

## 6. Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| `open db failed` on launch | DB path missing or locked | Check `%LOCALAPPDATA%\AuditCraft\`; pass `--db` with a writable path; close other writers |
| `Verify` reports mismatched `event_id` | Row edited outside app or WAL split across raw copy | Restore from last `VACUUM INTO` snapshot; never raw-copy live `.db` + `-wal` separately |
| Empty trace list after seed | Queried wrong `--db` path | Confirm status bar `DB:` path matches the `--db` you seeded |
| MCP client sees no tools | Called `mcp` subcommand with extra stdout noise | stdout must stay pure JSON-RPC; check logs on stderr; re-run `initialize` then `tools/list` |
| AI Chat says endpoint unreachable | Ollama stopped | Start Ollama, select a model in LLM Settings, retry |
| `--smoke` exits non-zero | Missing fonts/GPU in headless CI | Run with software rendering; check `target\debug` build logs |

## 7. Safety and Backup

- Append-only means immutable. Agents cannot delete or edit historical rows. Use a fresh `--db` path for throwaway experiments.
- Never raw-copy `auditcraft.db` while active. SQLite WAL keeps recent commits in `auditcraft.db-wal`. Always use `auditcraft-mcp backup <dest>` (`VACUUM INTO`) or VSS-quiesced LifeboatCraft snapshots so the BLAKE3 chain is never split mid-checkpoint.
- Demo rows are labeled `data_origin: demo`. Filter them out of production cost reports with the live-only query flag.
- No fake LLM fallbacks. The chat dock surfaces transport errors instead of inventing answers.

## 8. Planned Extensions

- v0.2: Direct `AuditCraftView` embedding inside `devcraft` and `aicraft`.
- v0.2: `egui_kittest` golden PNG regression suite and OpenTelemetry OTLP ingestion.
- v0.2: Active circuit-breaker webhook into `SpringboardCraft` global master kill switch on `LOOP_DETECTED`.

## 9. Other Crafts

| Craft App | Relationship |
|---|---|
| `SanctuaryCraft` | Emits every memory mutation, egress gate decision, and handoff envelope verification into AuditCraft |
| `SpringboardCraft` | Emits a root UUIDv7 `trace_id` on every fired scheduled trigger |
| `SleepCraft` | Logs every sleep stage as a causal waterfall for overnight loop guarding |
| `AgTravelCraft` | Logs passport minting, transit stamps, council adjournments, and Customs decisions |
| `DevCraft` | Links git checkpoints and repo claims to `trace_id`s and embeds `AuditCraftView` |
| `AICraft` | Streams `local_gpu` vs `cloud_api` routing and token cost events into AuditCraft |
| `LifeboatCraft` | Backs up the append-only WAL ledger via `VACUUM INTO` / VSS-consistent snapshots |

## 10. FAQ

**Q: How do I prove a loop happened?**
A: Open the Loops tab or run `loops --json`. Each alert carries `trace_id`, the repeated `(source_agent, tool_name, payload)` fingerprint, and `hit_count`.

**Q: Can agents delete history to hide a loop?**
A: No. SQL triggers block `UPDATE` and `DELETE` on `audit_events`, and `verify` detects out-of-band edits.

**Q: Where do I set the database path?**
A: Global `--db <path>` flag on every CLI verb, or the status bar `DB:` label in the GUI.

**Q: Does the GUI open network ports?**
A: No. The desktop studio calls core in-process. Only the opt-in `web` companion binds `127.0.0.1:11265`.
