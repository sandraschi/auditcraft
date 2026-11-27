# AGENTS.md - AuditCraft

This repository is part of the Sovereign Craft Suite (`D:\Dev\repos\mcp-central-docs`).

## Mandatory Invariants
1. **Rust Edition 2024, Zero Unsafe, Zero Panic:** `#![forbid(unsafe_code)]`, `clippy::unwrap_used = deny`, `expect_used = deny`, `panic = deny`, `todo = deny`, `unimplemented = deny`.
2. **3-Crate ArtCraft Seam:**
   - `crates/auditcraft-core` (L1): SQLite `WAL` + `FTS5`, `UUIDv7` causal DAG, `BLAKE3` loop detector, cost accountant, universal `Command::dispatch`. Zero UI/CLI/MCP dependencies.
   - `crates/auditcraft-mcp` (L2): `clap` CLI + MCP `2026-07-28` stdio server + opt-in Tailnet `axum` SSE companion. `stdout` in `mcp` mode is 100% pure JSON-RPC; logs go strictly to `stderr`.
   - `crates/auditcraft-app` (L3): Pure-Rust `eframe`/`egui` desktop studio + embeddable `AuditCraftView`. Calls L1 directly in-process; never spawns `auditcraft-mcp` or binds localhost ports.
3. **Append-Only Ledger:** Agents must never mutate or delete historical `audit_events` rows.
4. **No Sibling Path Dependencies:** Never add `path = "../<sibling>"` dependencies (Consolidation Plan S15). Keep `Cargo.lock` committed.
5. **egui Accessibility & Contrast:** High contrast in both Light and Dark themes; `Ctrl + mouse wheel` zoom in every window; `--smoke` headless exit-0 flag.
6. **Hygiene:** LF line endings (`.gitattributes`), single trunk (`main`), no em dashes anywhere in code, docs, commits, or UI strings.

## 6-Gate Definition of Done
1. `cargo clippy --workspace --all-targets --all-features -- -D warnings`
2. `cargo test --workspace` (T1 floor >= 20 tests)
3. `cargo fmt --all --check`
4. Byte-exact MCP stdio probe (`initialize` -> `tools/list` -> `tools/call`)
5. `auditcraft-app --smoke` exits 0
6. `Cargo.lock` committed, `CHANGELOG.md` updated, zero build artifacts in `git status`.
