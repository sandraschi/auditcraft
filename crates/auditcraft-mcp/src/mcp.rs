use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

use auditcraft_core::bus::{
    CMD_BACKUP_SNAPSHOT, CMD_COST_SUMMARY, CMD_GET_TRACE_TREE, CMD_LIST_LOOPS, CMD_LIST_TRACES,
    CMD_LOG_EVENT, CMD_QUERY_EVENTS, CMD_SEED_DEMO, CMD_SKILL_READ, CMD_VERIFY_INTEGRITY, Command,
    dispatch,
};
use auditcraft_core::model::{EventQuery, NewEventInput};
use auditcraft_core::skills;
use auditcraft_core::store::AuditStore;

pub const MCP_PROTOCOL_VERSION: &str = "2026-07-28";

pub fn tools_list() -> Value {
    json!([
        {
            "name": CMD_LOG_EVENT,
            "description": "Append an agent telemetry event to the tamper-evident SQLite WAL ledger, compute its BLAKE3 fingerprint and chain hash, and run the 3-hit loop detector.",
            "inputSchema": {
                "type": "object",
                "required": ["trace_id", "source_agent", "provider_type", "tool_name"],
                "properties": {
                    "trace_id": { "type": "string" },
                    "parent_event_id": { "type": "string" },
                    "source_agent": { "type": "string" },
                    "provider_type": { "type": "string", "enum": ["local_gpu", "cloud_api", "mcp_stdio", "system"] },
                    "tool_name": { "type": "string" },
                    "payload_json": { "type": "string", "default": "{}" },
                    "latency_ms": { "type": "integer", "minimum": 0 },
                    "tokens_in": { "type": "integer", "minimum": 0 },
                    "tokens_out": { "type": "integer", "minimum": 0 },
                    "cost_micro_usd": { "type": "integer", "minimum": 0 },
                    "data_origin": { "type": "string", "enum": ["live", "demo"], "default": "live" }
                }
            }
        },
        {
            "name": CMD_QUERY_EVENTS,
            "description": "Query logged events by trace_id, source_agent, provider_type, flagged_only, or FTS5 full-text search.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "trace_id": { "type": "string" },
                    "source_agent": { "type": "string" },
                    "provider_type": { "type": "string", "enum": ["local_gpu", "cloud_api", "mcp_stdio", "system"] },
                    "flagged_only": { "type": "boolean", "default": false },
                    "fts_query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 5000 }
                }
            }
        },
        {
            "name": CMD_GET_TRACE_TREE,
            "description": "Reconstruct the O(N) depth-ordered causal execution waterfall for a trace_id.",
            "inputSchema": {
                "type": "object",
                "required": ["trace_id"],
                "properties": {
                    "trace_id": { "type": "string" }
                }
            }
        },
        {
            "name": CMD_LIST_TRACES,
            "description": "List recent trace summaries with event counts, flagged loop counts, and micro-dollar totals.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
                }
            }
        },
        {
            "name": CMD_LIST_LOOPS,
            "description": "Return all active and historical BLAKE3 loop alerts (3+ identical calls within a trace).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": CMD_COST_SUMMARY,
            "description": "Aggregate event counts, tokens, latency, and micro-dollar cost split by local_gpu vs cloud_api and agent.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": CMD_VERIFY_INTEGRITY,
            "description": "Verify every stored BLAKE3 fingerprint and sequential append-only chain hash from genesis.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": CMD_SEED_DEMO,
            "description": "Idempotently seed deterministic demo traces (data_origin = demo) including a 3-hit retry loop.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": CMD_BACKUP_SNAPSHOT,
            "description": "Export an atomic, single-file SQLite VACUUM INTO snapshot safe for LifeboatCraft backup of the append-only ledger.",
            "inputSchema": {
                "type": "object",
                "required": ["dest_path"],
                "properties": { "dest_path": { "type": "string" } }
            }
        },
        {
            "name": CMD_SKILL_READ,
            "description": "List bundled AuditCraft skills (when name is omitted) or read a skill's markdown body.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" } }
            }
        }
    ])
}

pub fn call_tool(store: &mut AuditStore, name: &str, args: Value) -> Value {
    match name {
        CMD_LOG_EVENT | "audit.log_event" => match serde_json::from_value::<NewEventInput>(args) {
            Ok(input) => dispatch(store, Command::LogEvent(input)),
            Err(e) => json!({ "error": format!("invalid audit_log_event args: {e}") }),
        },
        CMD_QUERY_EVENTS | "audit.query_events" => match serde_json::from_value::<EventQuery>(args)
        {
            Ok(q) => dispatch(store, Command::QueryEvents(q)),
            Err(e) => json!({ "error": format!("invalid audit_query_events args: {e}") }),
        },
        CMD_GET_TRACE_TREE | "audit.get_trace_tree" => {
            match args.get("trace_id").and_then(Value::as_str) {
                Some(tid) => dispatch(
                    store,
                    Command::GetTraceTree {
                        trace_id: tid.to_string(),
                    },
                ),
                None => json!({ "error": "missing required argument: trace_id" }),
            }
        }
        CMD_LIST_TRACES | "audit.list_traces" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok());
            dispatch(store, Command::ListTraces { limit })
        }
        CMD_LIST_LOOPS | "audit.list_loops" => dispatch(store, Command::ListLoops),
        CMD_COST_SUMMARY | "audit.cost_summary" => dispatch(store, Command::CostSummary),
        CMD_VERIFY_INTEGRITY | "audit.verify_integrity" => {
            dispatch(store, Command::VerifyIntegrity)
        }
        CMD_SEED_DEMO | "audit.seed_demo" => dispatch(store, Command::SeedDemo),
        CMD_BACKUP_SNAPSHOT | "audit.backup_snapshot" => {
            match args.get("dest_path").and_then(Value::as_str) {
                Some(p) => dispatch(
                    store,
                    Command::BackupSnapshot {
                        dest_path: p.to_string(),
                    },
                ),
                None => json!({ "error": "missing required argument: dest_path" }),
            }
        }
        CMD_SKILL_READ | "audit.skill_read" => {
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            dispatch(store, Command::SkillRead { name })
        }
        other => json!({ "error": format!("unknown tool: {other}") }),
    }
}

/// Revisions this server can answer in. On `initialize` the client's requested version is
/// echoed when listed, else [`MCP_PROTOCOL_VERSION`] (MCP version negotiation, as in devcraft).
/// Claude Code rejected a fixed 2026-07-28 reply ("protocol version is not supported"), BUG-098.
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    MCP_PROTOCOL_VERSION,
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

fn negotiate_protocol(params: Option<&serde_json::Value>) -> &'static str {
    let asked = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(serde_json::Value::as_str);
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|v| Some(*v) == asked)
        .unwrap_or(MCP_PROTOCOL_VERSION)
}

pub fn handle_jsonrpc_request(store: &mut AuditStore, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");

    // Notifications (no id) require no response per JSON-RPC 2.0
    if id.is_none() && method.starts_with("notifications/") {
        return None;
    }

    let id_val = id.unwrap_or(Value::Null);
    let response = match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "protocolVersion": negotiate_protocol(req.get("params")),
                "capabilities": {
                    "tools": {},
                    "resources": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "auditcraft-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        }),
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {}
        }),
        "resources/list" => {
            let list: Vec<Value> = skills::list_skills()
                .into_iter()
                .map(|s| {
                    json!({
                        "uri": s.uri,
                        "name": s.name,
                        "description": s.description,
                        "mimeType": s.mime_type
                    })
                })
                .collect();
            json!({
                "jsonrpc": "2.0",
                "id": id_val,
                "result": { "resources": list }
            })
        }
        "resources/read" => {
            let uri = req
                .pointer("/params/uri")
                .and_then(Value::as_str)
                .unwrap_or("");
            match skills::read_skill_by_uri(uri) {
                Some(body) => json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": {
                        "contents": [{
                            "uri": uri,
                            "mimeType": "text/markdown",
                            "text": body
                        }]
                    }
                }),
                None => json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "error": { "code": -32002, "message": format!("resource not found: {uri}") }
                }),
            }
        }
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": { "tools": tools_list() }
        }),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let payload = call_tool(store, tool_name, args);
            let is_err = payload.get("error").is_some();
            let text = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
            json!({
                "jsonrpc": "2.0",
                "id": id_val,
                "result": {
                    "content": [{ "type": "text", "text": text }],
                    "isError": is_err
                }
            })
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "error": {
                "code": -32601,
                "message": format!("method not found: {method}")
            }
        }),
    };

    Some(response)
}

pub fn run_mcp_stdio(store: &mut AuditStore) -> io::Result<()> {
    eprintln!(
        "[auditcraft-mcp] MCP {} stdio server ready",
        MCP_PROTOCOL_VERSION
    );
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {e}") }
                });
                writeln!(out, "{err_resp}")?;
                out.flush()?;
                continue;
            }
        };

        if let Some(resp) = handle_jsonrpc_request(store, &parsed) {
            writeln!(out, "{resp}")?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_initialize_and_tools_list_handshake() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let init = handle_jsonrpc_request(
            &mut store,
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        );
        assert!(init.as_ref().is_some_and(|r| {
            r.pointer("/result/protocolVersion").and_then(Value::as_str)
                == Some(MCP_PROTOCOL_VERSION)
        }));

        let list = handle_jsonrpc_request(
            &mut store,
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        );
        let count = list
            .as_ref()
            .and_then(|r| r.pointer("/result/tools"))
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        assert_eq!(count, 10);

        let res_list = handle_jsonrpc_request(
            &mut store,
            &json!({"jsonrpc":"2.0","id":21,"method":"resources/list"}),
        );
        assert!(res_list.as_ref().is_some_and(|r| {
            r.pointer("/result/resources/0/uri").and_then(Value::as_str)
                == Some("skill://auditcraft-workflow/SKILL.md")
        }));
        let missing = handle_jsonrpc_request(
            &mut store,
            &json!({"jsonrpc":"2.0","id":22,"method":"resources/read","params":{"uri":"skill://nope/SKILL.md"}}),
        );
        assert!(
            missing.as_ref().is_some_and(|r| {
                r.pointer("/error/code").and_then(Value::as_i64) == Some(-32002)
            })
        );
    }

    #[test]
    fn mcp_tools_call_supports_underscore_and_dotted_aliases() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let seed_resp = handle_jsonrpc_request(
            &mut store,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "audit.seed_demo", "arguments": {} }
            }),
        );
        assert!(seed_resp.as_ref().is_some_and(|r| {
            r.pointer("/result/isError").and_then(Value::as_bool) == Some(false)
        }));

        let loops_resp = handle_jsonrpc_request(
            &mut store,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": { "name": "audit_list_loops", "arguments": {} }
            }),
        );
        let txt = loops_resp
            .as_ref()
            .and_then(|r| r.pointer("/result/content/0/text"))
            .and_then(Value::as_str)
            .unwrap_or("");
        assert!(txt.contains("muse-spark-4090"));
    }

    #[test]
    fn mcp_notification_returns_none() {
        let mut store = AuditStore::open_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        let resp = handle_jsonrpc_request(
            &mut store,
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        );
        assert!(resp.is_none());
    }
}

#[cfg(test)]
mod bug098_negotiate_tests {
    use super::*;

    #[test]
    fn initialize_echoes_a_supported_client_version() {
        let p = |v: &str| serde_json::json!({ "protocolVersion": v });
        assert_eq!(negotiate_protocol(Some(&p("2024-11-05"))), "2024-11-05");
        assert_eq!(negotiate_protocol(Some(&p("2025-06-18"))), "2025-06-18");
        assert_eq!(negotiate_protocol(Some(&p("1999-01-01"))), MCP_PROTOCOL_VERSION);
        assert_eq!(negotiate_protocol(None), MCP_PROTOCOL_VERSION);
    }
}
