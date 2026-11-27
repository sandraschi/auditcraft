use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::dag::build_waterfall;
use crate::model::{
    AgentCostRow, AuditEvent, CostSummary, DataOrigin, EventQuery, IntegrityReport,
    LogEventOutcome, LoopAlert, NewEventInput, ProviderCostRow, ProviderType, TraceSummary,
    WaterfallNode, validate_ident,
};
use crate::{AuditResult, LOOP_THRESHOLD, MAX_QUERY_LIMIT};

const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS audit_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT NOT NULL UNIQUE,
    trace_id TEXT NOT NULL,
    parent_event_id TEXT,
    timestamp_ms INTEGER NOT NULL,
    source_agent TEXT NOT NULL,
    provider_type TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    blake3_fp TEXT NOT NULL,
    chain_hash TEXT NOT NULL,
    latency_ms INTEGER NOT NULL DEFAULT 0,
    tokens_in INTEGER NOT NULL DEFAULT 0,
    tokens_out INTEGER NOT NULL DEFAULT 0,
    cost_micro_usd INTEGER NOT NULL DEFAULT 0,
    is_flagged INTEGER NOT NULL DEFAULT 0,
    flag_reason TEXT,
    data_origin TEXT NOT NULL DEFAULT 'live'
);

CREATE INDEX IF NOT EXISTS idx_audit_events_trace ON audit_events(trace_id, seq);
CREATE INDEX IF NOT EXISTS idx_audit_events_agent ON audit_events(source_agent);
CREATE INDEX IF NOT EXISTS idx_audit_events_flagged ON audit_events(is_flagged);

CREATE VIRTUAL TABLE IF NOT EXISTS audit_events_fts USING fts5(
    source_agent,
    tool_name,
    payload_json,
    flag_reason,
    content='audit_events',
    content_rowid='seq'
);

CREATE TRIGGER IF NOT EXISTS audit_events_ai AFTER INSERT ON audit_events BEGIN
    INSERT INTO audit_events_fts(rowid, source_agent, tool_name, payload_json, flag_reason)
    VALUES (new.seq, new.source_agent, new.tool_name, new.payload_json, COALESCE(new.flag_reason, ''));
END;

CREATE TRIGGER IF NOT EXISTS audit_events_no_update BEFORE UPDATE ON audit_events BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only');
END;

CREATE TRIGGER IF NOT EXISTS audit_events_no_delete BEFORE DELETE ON audit_events BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only');
END;

CREATE TABLE IF NOT EXISTS loop_counters (
    trace_id TEXT NOT NULL,
    blake3_fp TEXT NOT NULL,
    source_agent TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    hit_count INTEGER NOT NULL,
    first_seen_ms INTEGER NOT NULL,
    last_seen_ms INTEGER NOT NULL,
    PRIMARY KEY (trace_id, blake3_fp)
);
"#;

pub struct AuditStore {
    conn: Connection,
}

impl AuditStore {
    pub fn open(path: &Path) -> AuditResult<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> AuditResult<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> AuditResult<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        conn.execute_batch(SCHEMA_SQL)?;
        Ok(Self { conn })
    }

    pub fn log_event(&mut self, input: NewEventInput) -> AuditResult<LogEventOutcome> {
        input.validate()?;

        let event_id = Uuid::now_v7().to_string();
        let timestamp_ms = input
            .timestamp_ms
            .unwrap_or_else(|| Utc::now().timestamp_millis());
        let blake3_fp =
            compute_fingerprint(&input.source_agent, &input.tool_name, &input.payload_json);

        let tx = self.conn.transaction()?;

        let prev_chain: String = tx
            .query_row(
                "SELECT chain_hash FROM audit_events ORDER BY seq DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| GENESIS_HASH.to_string());

        let chain_hash = compute_chain_hash(
            &prev_chain,
            &event_id,
            &input.trace_id,
            timestamp_ms,
            &blake3_fp,
        );

        let existing_hits: Option<u32> = tx
            .query_row(
                "SELECT hit_count FROM loop_counters WHERE trace_id = ?1 AND blake3_fp = ?2",
                params![&input.trace_id, &blake3_fp],
                |row| row.get(0),
            )
            .optional()?;

        let hit_count = existing_hits.unwrap_or(0).saturating_add(1);
        if existing_hits.is_some() {
            tx.execute(
                "UPDATE loop_counters SET hit_count = ?1, last_seen_ms = ?2
                 WHERE trace_id = ?3 AND blake3_fp = ?4",
                params![hit_count, timestamp_ms, &input.trace_id, &blake3_fp],
            )?;
        } else {
            tx.execute(
                "INSERT INTO loop_counters (trace_id, blake3_fp, source_agent, tool_name, hit_count, first_seen_ms, last_seen_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    &input.trace_id,
                    &blake3_fp,
                    &input.source_agent,
                    &input.tool_name,
                    hit_count,
                    timestamp_ms,
                    timestamp_ms
                ],
            )?;
        }

        let loop_triggered = hit_count >= LOOP_THRESHOLD;
        let is_flagged = loop_triggered;
        let flag_reason = if loop_triggered {
            Some(format!(
                "LOOP_DETECTED (hit {hit_count} >= {LOOP_THRESHOLD})"
            ))
        } else {
            None
        };

        let cost_micro_usd = match input.provider_type {
            ProviderType::LocalGpu => 0,
            _ => input.cost_micro_usd,
        };

        tx.execute(
            "INSERT INTO audit_events (
                event_id, trace_id, parent_event_id, timestamp_ms,
                source_agent, provider_type, tool_name, payload_json,
                blake3_fp, chain_hash, latency_ms, tokens_in, tokens_out,
                cost_micro_usd, is_flagged, flag_reason, data_origin
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                &event_id,
                &input.trace_id,
                &input.parent_event_id,
                timestamp_ms,
                &input.source_agent,
                input.provider_type.as_str(),
                &input.tool_name,
                &input.payload_json,
                &blake3_fp,
                &chain_hash,
                i64::try_from(input.latency_ms).unwrap_or(i64::MAX),
                i64::try_from(input.tokens_in).unwrap_or(i64::MAX),
                i64::try_from(input.tokens_out).unwrap_or(i64::MAX),
                i64::try_from(cost_micro_usd).unwrap_or(i64::MAX),
                i64::from(is_flagged),
                &flag_reason,
                input.data_origin.as_str(),
            ],
        )?;

        let seq = tx.last_insert_rowid();
        tx.commit()?;

        let event = AuditEvent {
            seq,
            event_id,
            trace_id: input.trace_id,
            parent_event_id: input.parent_event_id,
            timestamp_ms,
            source_agent: input.source_agent,
            provider_type: input.provider_type,
            tool_name: input.tool_name,
            payload_json: input.payload_json,
            blake3_fp,
            chain_hash,
            latency_ms: input.latency_ms,
            tokens_in: input.tokens_in,
            tokens_out: input.tokens_out,
            cost_micro_usd,
            is_flagged,
            flag_reason,
            data_origin: input.data_origin,
        };

        Ok(LogEventOutcome {
            event,
            loop_hit_count: hit_count,
            loop_triggered,
        })
    }

    pub fn query_events(&self, q: &EventQuery) -> AuditResult<Vec<AuditEvent>> {
        let limit = q.limit.unwrap_or(200).clamp(1, MAX_QUERY_LIMIT);

        let sanitized_fts = q.fts_query.as_deref().and_then(sanitize_fts_query);

        let mut sql = String::from(
            "SELECT e.seq, e.event_id, e.trace_id, e.parent_event_id, e.timestamp_ms,
                    e.source_agent, e.provider_type, e.tool_name, e.payload_json,
                    e.blake3_fp, e.chain_hash, e.latency_ms, e.tokens_in, e.tokens_out,
                    e.cost_micro_usd, e.is_flagged, e.flag_reason, e.data_origin
             FROM audit_events e",
        );

        let mut clauses: Vec<String> = Vec::new();
        let mut bound: Vec<String> = Vec::new();

        if let Some(fts) = sanitized_fts {
            sql.push_str(" JOIN audit_events_fts f ON f.rowid = e.seq");
            bound.push(fts);
            clauses.push(format!("audit_events_fts MATCH ?{}", bound.len()));
        }
        if let Some(ref tid) = q.trace_id {
            validate_ident("trace_id", tid)?;
            bound.push(tid.clone());
            clauses.push(format!("e.trace_id = ?{}", bound.len()));
        }
        if let Some(ref agent) = q.source_agent {
            validate_ident("source_agent", agent)?;
            bound.push(agent.clone());
            clauses.push(format!("e.source_agent = ?{}", bound.len()));
        }
        if let Some(prov) = q.provider_type {
            bound.push(prov.as_str().to_string());
            clauses.push(format!("e.provider_type = ?{}", bound.len()));
        }
        if q.flagged_only {
            clauses.push("e.is_flagged = 1".to_string());
        }

        if !clauses.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&clauses.join(" AND "));
        }
        sql.push_str(&format!(" ORDER BY e.seq DESC LIMIT {limit}"));

        let mut stmt = self.conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            bound.iter().map(|s| s as &dyn rusqlite::ToSql).collect();

        let rows = stmt.query_map(params_refs.as_slice(), row_to_event)?;
        let mut results = Vec::new();
        for r in rows {
            results.push(r?);
        }
        Ok(results)
    }

    pub fn get_trace_waterfall(&self, trace_id: &str) -> AuditResult<Vec<WaterfallNode>> {
        validate_ident("trace_id", trace_id)?;
        let mut stmt = self.conn.prepare(
            "SELECT seq, event_id, trace_id, parent_event_id, timestamp_ms,
                    source_agent, provider_type, tool_name, payload_json,
                    blake3_fp, chain_hash, latency_ms, tokens_in, tokens_out,
                    cost_micro_usd, is_flagged, flag_reason, data_origin
             FROM audit_events
             WHERE trace_id = ?1
             ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map(params![trace_id], row_to_event)?;
        let mut events = Vec::new();
        for r in rows {
            events.push(r?);
        }
        Ok(build_waterfall(&events))
    }

    pub fn list_traces(&self, limit: usize) -> AuditResult<Vec<TraceSummary>> {
        let clamped = limit.clamp(1, 500);
        let mut stmt = self.conn.prepare(&format!(
            "SELECT trace_id,
                    (SELECT source_agent FROM audit_events a2 WHERE a2.trace_id = a1.trace_id ORDER BY seq ASC LIMIT 1) AS root_agent,
                    MIN(timestamp_ms),
                    MAX(timestamp_ms),
                    COUNT(*),
                    SUM(CASE WHEN is_flagged = 1 THEN 1 ELSE 0 END),
                    SUM(cost_micro_usd),
                    (SELECT data_origin FROM audit_events a3 WHERE a3.trace_id = a1.trace_id ORDER BY seq ASC LIMIT 1) AS data_origin
             FROM audit_events a1
             GROUP BY trace_id
             ORDER BY MAX(seq) DESC
             LIMIT {clamped}"
        ))?;

        let rows = stmt.query_map([], |row| {
            let origin_str: String = row.get(7)?;
            let origin = DataOrigin::from_str(&origin_str).unwrap_or(DataOrigin::Live);
            Ok(TraceSummary {
                trace_id: row.get(0)?,
                root_agent: row.get(1)?,
                started_ms: row.get(2)?,
                ended_ms: row.get(3)?,
                event_count: u64::try_from(row.get::<_, i64>(4)?).unwrap_or(0),
                flagged_count: u64::try_from(row.get::<_, i64>(5)?).unwrap_or(0),
                total_cost_micro_usd: u64::try_from(row.get::<_, i64>(6)?).unwrap_or(0),
                data_origin: origin,
            })
        })?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn list_loops(&self) -> AuditResult<Vec<LoopAlert>> {
        let mut stmt = self.conn.prepare(
            "SELECT trace_id, blake3_fp, source_agent, tool_name, hit_count, first_seen_ms, last_seen_ms
             FROM loop_counters
             WHERE hit_count >= ?1
             ORDER BY last_seen_ms DESC",
        )?;
        let rows = stmt.query_map(params![LOOP_THRESHOLD], |row| {
            Ok(LoopAlert {
                trace_id: row.get(0)?,
                blake3_fp: row.get(1)?,
                source_agent: row.get(2)?,
                tool_name: row.get(3)?,
                hit_count: row.get(4)?,
                first_seen_ms: row.get(5)?,
                last_seen_ms: row.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn cost_summary(&self) -> AuditResult<CostSummary> {
        let mut stmt = self.conn.prepare(
            "SELECT provider_type, COUNT(*), SUM(latency_ms), SUM(tokens_in), SUM(tokens_out),
                    SUM(cost_micro_usd), SUM(CASE WHEN is_flagged = 1 THEN 1 ELSE 0 END)
             FROM audit_events
             GROUP BY provider_type",
        )?;

        let mut by_provider = Vec::new();
        let mut total_events = 0u64;
        let mut total_flagged = 0u64;
        let mut total_cost_micro_usd = 0u64;
        let mut local_gpu_events = 0u64;
        let mut cloud_api_events = 0u64;

        let rows = stmt.query_map([], |row| {
            let p_str: String = row.get(0)?;
            let count = u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0);
            let lat = u64::try_from(row.get::<_, i64>(2)?).unwrap_or(0);
            let tin = u64::try_from(row.get::<_, i64>(3)?).unwrap_or(0);
            let tout = u64::try_from(row.get::<_, i64>(4)?).unwrap_or(0);
            let cost = u64::try_from(row.get::<_, i64>(5)?).unwrap_or(0);
            let flagged = u64::try_from(row.get::<_, i64>(6)?).unwrap_or(0);
            Ok((p_str, count, lat, tin, tout, cost, flagged))
        })?;

        for r in rows {
            let (p_str, count, lat, tin, tout, cost, flagged) = r?;
            let provider_type = ProviderType::from_str(&p_str).unwrap_or(ProviderType::System);
            total_events = total_events.saturating_add(count);
            total_flagged = total_flagged.saturating_add(flagged);
            total_cost_micro_usd = total_cost_micro_usd.saturating_add(cost);
            match provider_type {
                ProviderType::LocalGpu => local_gpu_events = local_gpu_events.saturating_add(count),
                ProviderType::CloudApi => cloud_api_events = cloud_api_events.saturating_add(count),
                _ => {}
            }
            by_provider.push(ProviderCostRow {
                provider_type,
                event_count: count,
                total_latency_ms: lat,
                total_tokens_in: tin,
                total_tokens_out: tout,
                total_cost_micro_usd: cost,
                flagged_count: flagged,
            });
        }

        let mut agent_stmt = self.conn.prepare(
            "SELECT source_agent, COUNT(*), SUM(tokens_in), SUM(tokens_out),
                    SUM(cost_micro_usd), SUM(CASE WHEN is_flagged = 1 THEN 1 ELSE 0 END)
             FROM audit_events
             GROUP BY source_agent
             ORDER BY SUM(cost_micro_usd) DESC, COUNT(*) DESC",
        )?;
        let mut by_agent = Vec::new();
        let agent_rows = agent_stmt.query_map([], |row| {
            Ok(AgentCostRow {
                source_agent: row.get(0)?,
                event_count: u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
                total_tokens_in: u64::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
                total_tokens_out: u64::try_from(row.get::<_, i64>(3)?).unwrap_or(0),
                total_cost_micro_usd: u64::try_from(row.get::<_, i64>(4)?).unwrap_or(0),
                flagged_count: u64::try_from(row.get::<_, i64>(5)?).unwrap_or(0),
            })
        })?;
        for r in agent_rows {
            by_agent.push(r?);
        }

        Ok(CostSummary {
            total_events,
            total_flagged,
            total_cost_micro_usd,
            local_gpu_events,
            cloud_api_events,
            by_provider,
            by_agent,
        })
    }

    pub fn verify_integrity(&self) -> AuditResult<IntegrityReport> {
        let mut stmt = self.conn.prepare(
            "SELECT seq, event_id, trace_id, timestamp_ms, source_agent, tool_name,
                    payload_json, blake3_fp, chain_hash
             FROM audit_events
             ORDER BY seq ASC",
        )?;

        let mut prev_chain = GENESIS_HASH.to_string();
        let mut checked = 0u64;

        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let seq: i64 = row.get(0)?;
            let event_id: String = row.get(1)?;
            let trace_id: String = row.get(2)?;
            let timestamp_ms: i64 = row.get(3)?;
            let source_agent: String = row.get(4)?;
            let tool_name: String = row.get(5)?;
            let payload_json: String = row.get(6)?;
            let stored_fp: String = row.get(7)?;
            let stored_chain: String = row.get(8)?;

            let expected_fp = compute_fingerprint(&source_agent, &tool_name, &payload_json);
            if stored_fp != expected_fp {
                return Ok(IntegrityReport {
                    ok: false,
                    rows_checked: checked,
                    broken_seq: Some(seq),
                    detail: format!("fingerprint mismatch at seq {seq}"),
                });
            }

            let expected_chain = compute_chain_hash(
                &prev_chain,
                &event_id,
                &trace_id,
                timestamp_ms,
                &expected_fp,
            );
            if stored_chain != expected_chain {
                return Ok(IntegrityReport {
                    ok: false,
                    rows_checked: checked,
                    broken_seq: Some(seq),
                    detail: format!("chain hash mismatch at seq {seq}"),
                });
            }

            prev_chain = stored_chain;
            checked = checked.saturating_add(1);
        }

        Ok(IntegrityReport {
            ok: true,
            rows_checked: checked,
            broken_seq: None,
            detail: format!("verified {checked} append-only rows from genesis"),
        })
    }

    /// Idempotently seed deterministic demo traces labeled `data_origin = "demo"`.
    pub fn seed_demo(&mut self) -> AuditResult<usize> {
        let already_seeded: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM audit_events WHERE trace_id = 'trace-goliath-refactor-01'",
            [],
            |r| r.get(0),
        )?;
        if already_seeded > 0 {
            return Ok(0);
        }

        let base_ts = Utc::now().timestamp_millis().saturating_sub(60_000);
        let mut inserted = 0usize;

        let root1 = self.log_event(NewEventInput {
            trace_id: "trace-goliath-refactor-01".to_string(),
            parent_event_id: None,
            source_agent: "jev-mcp".to_string(),
            provider_type: ProviderType::System,
            tool_name: "route_task".to_string(),
            payload_json: r#"{"target":"auditcraft","tier":"heavy","host":"goliath"}"#.to_string(),
            latency_ms: 14,
            tokens_in: 120,
            tokens_out: 48,
            cost_micro_usd: 0,
            timestamp_ms: Some(base_ts),
            data_origin: DataOrigin::Demo,
        })?;
        inserted += 1;

        let plan1 = self.log_event(NewEventInput {
            trace_id: "trace-goliath-refactor-01".to_string(),
            parent_event_id: Some(root1.event.event_id.clone()),
            source_agent: "claude-opus".to_string(),
            provider_type: ProviderType::CloudApi,
            tool_name: "draft_architecture".to_string(),
            payload_json: r#"{"crates":["auditcraft-core","auditcraft-mcp","auditcraft-app"]}"#
                .to_string(),
            latency_ms: 1840,
            tokens_in: 6200,
            tokens_out: 1450,
            cost_micro_usd: 24_500,
            timestamp_ms: Some(base_ts + 2_000),
            data_origin: DataOrigin::Demo,
        })?;
        inserted += 1;

        // Simulate a 3-hit silent retry loop on local RTX 4090 worker
        let mut last_worker_id = plan1.event.event_id.clone();
        for attempt in 0..3i64 {
            let outcome = self.log_event(NewEventInput {
                trace_id: "trace-goliath-refactor-01".to_string(),
                parent_event_id: Some(plan1.event.event_id.clone()),
                source_agent: "muse-spark-4090".to_string(),
                provider_type: ProviderType::LocalGpu,
                tool_name: "cargo_check_borrow".to_string(),
                payload_json: r#"{"crate":"auditcraft-core","patch":"clone_arc_tx"}"#.to_string(),
                latency_ms: 920,
                tokens_in: 3100,
                tokens_out: 740,
                cost_micro_usd: 0,
                timestamp_ms: Some(base_ts + 5_000 + attempt * 1_500),
                data_origin: DataOrigin::Demo,
            })?;
            last_worker_id = outcome.event.event_id;
            inserted += 1;
        }

        let _fritz = self.log_event(NewEventInput {
            trace_id: "trace-goliath-refactor-01".to_string(),
            parent_event_id: Some(last_worker_id),
            source_agent: "fritz-bwrap".to_string(),
            provider_type: ProviderType::McpStdio,
            tool_name: "cargo_test_workspace".to_string(),
            payload_json: r#"{"sandbox":"bubblewrap","passed":28,"failed":0}"#.to_string(),
            latency_ms: 3420,
            tokens_in: 0,
            tokens_out: 0,
            cost_micro_usd: 0,
            timestamp_ms: Some(base_ts + 12_000),
            data_origin: DataOrigin::Demo,
        })?;
        inserted += 1;

        // Second trace: SanctuaryCraft + SpringboardCraft + Storytold pipeline
        let root2 = self.log_event(NewEventInput {
            trace_id: "trace-sanctuary-egress-02".to_string(),
            parent_event_id: None,
            source_agent: "springboardcraft".to_string(),
            provider_type: ProviderType::System,
            tool_name: "springboard_tick".to_string(),
            payload_json: r#"{"trigger":"weekly_storytold_digest","budget_cap_micro_usd":50000}"#
                .to_string(),
            latency_ms: 8,
            tokens_in: 0,
            tokens_out: 0,
            cost_micro_usd: 0,
            timestamp_ms: Some(base_ts + 20_000),
            data_origin: DataOrigin::Demo,
        })?;
        inserted += 1;

        let sanc = self.log_event(NewEventInput {
            trace_id: "trace-sanctuary-egress-02".to_string(),
            parent_event_id: Some(root2.event.event_id.clone()),
            source_agent: "sanctuarycraft".to_string(),
            provider_type: ProviderType::McpStdio,
            tool_name: "sanctuary_propose_export".to_string(),
            payload_json:
                r#"{"tier":"export_candidate","taint":"human_verified","status":"pending_review"}"#
                    .to_string(),
            latency_ms: 31,
            tokens_in: 0,
            tokens_out: 0,
            cost_micro_usd: 0,
            timestamp_ms: Some(base_ts + 21_000),
            data_origin: DataOrigin::Demo,
        })?;
        inserted += 1;

        let _cse = self.log_event(NewEventInput {
            trace_id: "trace-sanctuary-egress-02".to_string(),
            parent_event_id: Some(sanc.event.event_id),
            source_agent: "csecraft".to_string(),
            provider_type: ProviderType::McpStdio,
            tool_name: "scan_secret_egress".to_string(),
            payload_json: r#"{"secrets_found":0,"verdict":"clean"}"#.to_string(),
            latency_ms: 112,
            tokens_in: 0,
            tokens_out: 0,
            cost_micro_usd: 0,
            timestamp_ms: Some(base_ts + 22_000),
            data_origin: DataOrigin::Demo,
        })?;
        inserted += 1;

        Ok(inserted)
    }

    /// Export an atomic, single-file SQLite WAL-consistent snapshot using `VACUUM INTO`.
    /// Safe for LifeboatCraft backup of append-only hash chains without WAL split risk.
    pub fn backup_snapshot(&self, dest: &Path) -> AuditResult<String> {
        let dest_str = dest.to_string_lossy().to_string();
        if dest_str.trim().is_empty() {
            return Err(crate::AuditError::InvalidInput(
                "backup destination path cannot be empty".to_string(),
            ));
        }
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        if dest.exists() {
            std::fs::remove_file(dest)?;
        }
        self.conn.execute("VACUUM INTO ?1", params![&dest_str])?;
        Ok(dest_str)
    }

    /// Expose a summary map of event counts by trace for quick health checks.
    pub fn trace_event_counts(&self) -> AuditResult<HashMap<String, u64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT trace_id, COUNT(*) FROM audit_events GROUP BY trace_id")?;
        let mut map = HashMap::new();
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
            ))
        })?;
        for r in rows {
            let (k, v) = r?;
            map.insert(k, v);
        }
        Ok(map)
    }
}

pub fn compute_fingerprint(source_agent: &str, tool_name: &str, payload_json: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(source_agent.as_bytes());
    hasher.update(&[0x1f]);
    hasher.update(tool_name.as_bytes());
    hasher.update(&[0x1f]);
    hasher.update(payload_json.as_bytes());
    hasher.finalize().to_hex().to_string()
}

pub fn compute_chain_hash(
    prev_chain: &str,
    event_id: &str,
    trace_id: &str,
    timestamp_ms: i64,
    blake3_fp: &str,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(prev_chain.as_bytes());
    hasher.update(&[0x1e]);
    hasher.update(event_id.as_bytes());
    hasher.update(&[0x1e]);
    hasher.update(trace_id.as_bytes());
    hasher.update(&[0x1e]);
    hasher.update(&timestamp_ms.to_le_bytes());
    hasher.update(&[0x1e]);
    hasher.update(blake3_fp.as_bytes());
    hasher.finalize().to_hex().to_string()
}

/// Sanitize arbitrary user text into a safe FTS5 MATCH query so quotes or boolean
/// syntax errors never fail SQLite.
pub fn sanitize_fts_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .filter_map(|tok| {
            let cleaned: String = tok
                .chars()
                .filter(|c| !c.is_control() && *c != '"')
                .collect();
            if cleaned.is_empty() {
                None
            } else {
                Some(format!("\"{cleaned}\""))
            }
        })
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

fn row_to_event(row: &rusqlite::Row<'_>) -> rusqlite::Result<AuditEvent> {
    let provider_str: String = row.get(6)?;
    let origin_str: String = row.get(17)?;
    let provider_type = ProviderType::from_str(&provider_str).unwrap_or(ProviderType::System);
    let data_origin = DataOrigin::from_str(&origin_str).unwrap_or(DataOrigin::Live);
    let flagged_int: i64 = row.get(15)?;

    Ok(AuditEvent {
        seq: row.get(0)?,
        event_id: row.get(1)?,
        trace_id: row.get(2)?,
        parent_event_id: row.get(3)?,
        timestamp_ms: row.get(4)?,
        source_agent: row.get(5)?,
        provider_type,
        tool_name: row.get(7)?,
        payload_json: row.get(8)?,
        blake3_fp: row.get(9)?,
        chain_hash: row.get(10)?,
        latency_ms: u64::try_from(row.get::<_, i64>(11)?).unwrap_or(0),
        tokens_in: u64::try_from(row.get::<_, i64>(12)?).unwrap_or(0),
        tokens_out: u64::try_from(row.get::<_, i64>(13)?).unwrap_or(0),
        cost_micro_usd: u64::try_from(row.get::<_, i64>(14)?).unwrap_or(0),
        is_flagged: flagged_int != 0,
        flag_reason: row.get(16)?,
        data_origin,
    })
}

/// Expose raw SQL execution strictly inside `#[cfg(test)]` to prove append-only triggers work.
#[cfg(test)]
impl AuditStore {
    pub(crate) fn exec_raw_for_test(&self, sql: &str) -> Result<usize, crate::AuditError> {
        Ok(self.conn.execute(sql, [])?)
    }
}
