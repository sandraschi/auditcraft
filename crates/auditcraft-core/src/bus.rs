use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::model::{EventQuery, NewEventInput};
use crate::store::AuditStore;

pub const CMD_LOG_EVENT: &str = "audit_log_event";
pub const CMD_QUERY_EVENTS: &str = "audit_query_events";
pub const CMD_GET_TRACE_TREE: &str = "audit_get_trace_tree";
pub const CMD_LIST_TRACES: &str = "audit_list_traces";
pub const CMD_LIST_LOOPS: &str = "audit_list_loops";
pub const CMD_COST_SUMMARY: &str = "audit_cost_summary";
pub const CMD_VERIFY_INTEGRITY: &str = "audit_verify_integrity";
pub const CMD_SEED_DEMO: &str = "audit_seed_demo";
pub const CMD_BACKUP_SNAPSHOT: &str = "audit_backup_snapshot";
pub const CMD_SKILL_READ: &str = "audit_skill_read";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "command", content = "args", rename_all = "snake_case")]
pub enum Command {
    LogEvent(NewEventInput),
    QueryEvents(EventQuery),
    GetTraceTree { trace_id: String },
    ListTraces { limit: Option<usize> },
    ListLoops,
    CostSummary,
    VerifyIntegrity,
    SeedDemo,
    BackupSnapshot { dest_path: String },
    SkillRead { name: Option<String> },
}

/// Universal Command Bus dispatcher. Never panics; domain errors encode cleanly as `{"error": ...}`.
pub fn dispatch(store: &mut AuditStore, cmd: Command) -> Value {
    let result: Result<Value, String> = match cmd {
        Command::LogEvent(input) => store
            .log_event(input)
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        Command::QueryEvents(query) => store
            .query_events(&query)
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        Command::GetTraceTree { trace_id } => store
            .get_trace_waterfall(&trace_id)
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        Command::ListTraces { limit } => store
            .list_traces(limit.unwrap_or(50))
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        Command::ListLoops => store
            .list_loops()
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        Command::CostSummary => store
            .cost_summary()
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        Command::VerifyIntegrity => store
            .verify_integrity()
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        Command::SeedDemo => store
            .seed_demo()
            .map_err(|e| e.to_string())
            .map(|inserted| json!({ "inserted": inserted, "data_origin": "demo" })),
        Command::BackupSnapshot { dest_path } => store
            .backup_snapshot(std::path::Path::new(&dest_path))
            .map_err(|e| e.to_string())
            .map(|path| json!({ "snapshot_path": path, "method": "VACUUM INTO" })),
        Command::SkillRead { name } => match name {
            None => serde_json::to_value(crate::skills::list_skills()).map_err(|e| e.to_string()),
            Some(ref n) => match crate::skills::read_skill_by_name(n) {
                Some(body) => Ok(json!({ "name": n, "content": body })),
                None => Err(format!("unknown skill: {n}")),
            },
        },
    };

    match result {
        Ok(val) => val,
        Err(msg) => json!({ "error": msg }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DataOrigin, ProviderType};
    use crate::store::sanitize_fts_query;

    fn sample_event(trace: &str, agent: &str, tool: &str, payload: &str) -> NewEventInput {
        NewEventInput {
            trace_id: trace.to_string(),
            parent_event_id: None,
            source_agent: agent.to_string(),
            provider_type: ProviderType::CloudApi,
            tool_name: tool.to_string(),
            payload_json: payload.to_string(),
            latency_ms: 100,
            tokens_in: 500,
            tokens_out: 150,
            cost_micro_usd: 1200,
            timestamp_ms: Some(1_700_000_000_000),
            data_origin: DataOrigin::Live,
        }
    }

    #[test]
    fn loop_detector_triggers_on_third_identical_call() {
        let mut store = AuditStore::open_in_memory().ok().unwrap_or_else(|| {
            // unreachable in test
            std::process::abort()
        });
        let r1 = store
            .log_event(sample_event("t1", "worker", "cargo_check", r#"{"a":1}"#))
            .ok();
        let r2 = store
            .log_event(sample_event("t1", "worker", "cargo_check", r#"{"a":1}"#))
            .ok();
        let r3 = store
            .log_event(sample_event("t1", "worker", "cargo_check", r#"{"a":1}"#))
            .ok();

        assert!(
            r1.as_ref()
                .is_some_and(|x| !x.loop_triggered && x.loop_hit_count == 1)
        );
        assert!(
            r2.as_ref()
                .is_some_and(|x| !x.loop_triggered && x.loop_hit_count == 2)
        );
        assert!(
            r3.as_ref()
                .is_some_and(|x| x.loop_triggered && x.loop_hit_count == 3 && x.event.is_flagged)
        );

        let loops = store.list_loops().unwrap_or_default();
        assert_eq!(loops.len(), 1);
        assert_eq!(loops[0].hit_count, 3);
    }

    #[test]
    fn different_traces_do_not_collide_in_loop_detector() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        for t in ["t1", "t2", "t3"] {
            let out = store
                .log_event(sample_event(t, "worker", "cargo_check", r#"{"a":1}"#))
                .ok();
            assert!(out.as_ref().is_some_and(|x| !x.loop_triggered));
        }
        assert!(store.list_loops().unwrap_or_default().is_empty());
    }

    #[test]
    fn local_gpu_cost_is_always_zero() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let mut ev = sample_event("t-gpu", "muse-spark-4090", "infer", "{}");
        ev.provider_type = ProviderType::LocalGpu;
        ev.cost_micro_usd = 999_999; // should be forced to 0 for local GPU
        let out = store.log_event(ev).ok();
        assert!(out.as_ref().is_some_and(|x| x.event.cost_micro_usd == 0));

        let costs = store.cost_summary().ok();
        assert!(
            costs
                .as_ref()
                .is_some_and(|c| c.local_gpu_events == 1 && c.total_cost_micro_usd == 0)
        );
    }

    #[test]
    fn append_only_triggers_block_update_and_delete() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let _ = store.log_event(sample_event("t-imm", "opus", "plan", "{}"));

        let upd = store.exec_raw_for_test("UPDATE audit_events SET payload_json = 'tampered'");
        assert!(upd.is_err());

        let del = store.exec_raw_for_test("DELETE FROM audit_events");
        assert!(del.is_err());
    }

    #[test]
    fn chain_integrity_verifies_clean_ledger() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let _ = store.seed_demo();
        let report = store.verify_integrity().ok();
        assert!(
            report
                .as_ref()
                .is_some_and(|r| r.ok && r.rows_checked == 9 && r.broken_seq.is_none())
        );
    }

    #[test]
    fn demo_seeder_is_idempotent_and_triggers_loop() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let n1 = store.seed_demo().unwrap_or(0);
        let n2 = store.seed_demo().unwrap_or(99);
        assert_eq!(n1, 9);
        assert_eq!(n2, 0);

        let loops = store.list_loops().unwrap_or_default();
        assert_eq!(loops.len(), 1);
        assert_eq!(loops[0].source_agent, "muse-spark-4090");
    }

    #[test]
    fn waterfall_reconstructs_parent_child_depths_and_orphans() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let root = store
            .log_event(sample_event("t-dag", "root", "start", "{}"))
            .ok();
        let root_id = root.as_ref().map(|r| r.event.event_id.clone());

        let mut child_in = sample_event("t-dag", "child", "step", "{}");
        child_in.parent_event_id = root_id;
        let child = store.log_event(child_in).ok();
        let child_id = child.as_ref().map(|c| c.event.event_id.clone());

        let mut grand_in = sample_event("t-dag", "grand", "leaf", "{}");
        grand_in.parent_event_id = child_id;
        let _ = store.log_event(grand_in);

        let mut orphan_in = sample_event("t-dag", "orphan", "lost", "{}");
        orphan_in.parent_event_id = Some("missing-parent-id".to_string());
        let _ = store.log_event(orphan_in);

        let wf = store.get_trace_waterfall("t-dag").unwrap_or_default();
        assert_eq!(wf.len(), 4);
        assert_eq!(wf[0].depth, 0);
        assert!(!wf[0].is_orphan);
        assert_eq!(wf[1].depth, 1);
        assert_eq!(wf[2].depth, 2);
        assert_eq!(wf[3].depth, 0);
        assert!(wf[3].is_orphan);
    }

    #[test]
    fn fts5_search_and_hostile_query_sanitization() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let _ = store.seed_demo();

        let hits = store
            .query_events(&EventQuery {
                fts_query: Some("bubblewrap".to_string()),
                ..EventQuery::default()
            })
            .unwrap_or_default();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source_agent, "fritz-bwrap");

        // Hostile FTS5 syntax must not error
        let hostile = store.query_events(&EventQuery {
            fts_query: Some("\"unclosed OR NOT ::::".to_string()),
            ..EventQuery::default()
        });
        assert!(hostile.is_ok());
        assert_eq!(sanitize_fts_query("   \"\"   "), None);
    }

    #[test]
    fn hostile_inputs_rejected_cleanly() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let empty_trace = sample_event("   ", "agent", "tool", "{}");
        assert!(store.log_event(empty_trace).is_err());

        let huge_payload = sample_event(
            "t1",
            "agent",
            "tool",
            &"x".repeat(crate::MAX_PAYLOAD_BYTES + 1),
        );
        assert!(store.log_event(huge_payload).is_err());

        let long_agent = sample_event("t1", &"a".repeat(300), "tool", "{}");
        assert!(store.log_event(long_agent).is_err());
    }

    #[test]
    fn dispatch_bus_never_panics_and_encodes_errors() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let bad = dispatch(
            &mut store,
            Command::GetTraceTree {
                trace_id: "".to_string(),
            },
        );
        assert!(bad.get("error").is_some());

        let seeded = dispatch(&mut store, Command::SeedDemo);
        assert_eq!(seeded.get("inserted").and_then(Value::as_u64), Some(9));

        let costs = dispatch(&mut store, Command::CostSummary);
        assert_eq!(costs.get("total_events").and_then(Value::as_u64), Some(9));
    }
}
