use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::{AuditError, AuditResult, MAX_IDENTIFIER_LEN, MAX_PAYLOAD_BYTES};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderType {
    LocalGpu,
    CloudApi,
    McpStdio,
    System,
}

impl ProviderType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::LocalGpu => "local_gpu",
            Self::CloudApi => "cloud_api",
            Self::McpStdio => "mcp_stdio",
            Self::System => "system",
        }
    }
}

impl fmt::Display for ProviderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProviderType {
    type Err = AuditError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "local_gpu" | "local" | "gpu" | "ollama" => Ok(Self::LocalGpu),
            "cloud_api" | "cloud" | "api" => Ok(Self::CloudApi),
            "mcp_stdio" | "mcp" | "stdio" => Ok(Self::McpStdio),
            "system" | "sys" => Ok(Self::System),
            other => Err(AuditError::InvalidInput(format!(
                "unknown provider_type: '{other}' (expected local_gpu, cloud_api, mcp_stdio, or system)"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataOrigin {
    Live,
    Demo,
}

impl DataOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Demo => "demo",
        }
    }
}

impl FromStr for DataOrigin {
    type Err = AuditError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "live" => Ok(Self::Live),
            "demo" => Ok(Self::Demo),
            other => Err(AuditError::InvalidInput(format!(
                "unknown data_origin: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewEventInput {
    pub trace_id: String,
    #[serde(default)]
    pub parent_event_id: Option<String>,
    pub source_agent: String,
    pub provider_type: ProviderType,
    pub tool_name: String,
    #[serde(default = "default_payload")]
    pub payload_json: String,
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default)]
    pub tokens_in: u64,
    #[serde(default)]
    pub tokens_out: u64,
    #[serde(default)]
    pub cost_micro_usd: u64,
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default = "default_origin")]
    pub data_origin: DataOrigin,
}

fn default_payload() -> String {
    "{}".to_string()
}

fn default_origin() -> DataOrigin {
    DataOrigin::Live
}

impl NewEventInput {
    pub fn validate(&self) -> AuditResult<()> {
        validate_ident("trace_id", &self.trace_id)?;
        validate_ident("source_agent", &self.source_agent)?;
        validate_ident("tool_name", &self.tool_name)?;
        if let Some(parent) = &self.parent_event_id {
            validate_ident("parent_event_id", parent)?;
        }
        if self.payload_json.len() > MAX_PAYLOAD_BYTES {
            return Err(AuditError::InvalidInput(format!(
                "payload_json exceeds max size ({MAX_PAYLOAD_BYTES} bytes)"
            )));
        }
        Ok(())
    }
}

pub fn validate_ident(field: &str, value: &str) -> AuditResult<()> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AuditError::InvalidInput(format!("{field} cannot be empty")));
    }
    if trimmed.len() > MAX_IDENTIFIER_LEN {
        return Err(AuditError::InvalidInput(format!(
            "{field} exceeds max length ({MAX_IDENTIFIER_LEN} bytes)"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub seq: i64,
    pub event_id: String,
    pub trace_id: String,
    pub parent_event_id: Option<String>,
    pub timestamp_ms: i64,
    pub source_agent: String,
    pub provider_type: ProviderType,
    pub tool_name: String,
    pub payload_json: String,
    pub blake3_fp: String,
    pub chain_hash: String,
    pub latency_ms: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cost_micro_usd: u64,
    pub is_flagged: bool,
    pub flag_reason: Option<String>,
    pub data_origin: DataOrigin,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EventQuery {
    #[serde(default)]
    pub trace_id: Option<String>,
    #[serde(default)]
    pub source_agent: Option<String>,
    #[serde(default)]
    pub provider_type: Option<ProviderType>,
    #[serde(default)]
    pub flagged_only: bool,
    #[serde(default)]
    pub fts_query: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterfallNode {
    pub depth: usize,
    pub is_orphan: bool,
    pub event: AuditEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoopAlert {
    pub trace_id: String,
    pub blake3_fp: String,
    pub source_agent: String,
    pub tool_name: String,
    pub hit_count: u32,
    pub first_seen_ms: i64,
    pub last_seen_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderCostRow {
    pub provider_type: ProviderType,
    pub event_count: u64,
    pub total_latency_ms: u64,
    pub total_tokens_in: u64,
    pub total_tokens_out: u64,
    pub total_cost_micro_usd: u64,
    pub flagged_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentCostRow {
    pub source_agent: String,
    pub event_count: u64,
    pub total_tokens_in: u64,
    pub total_tokens_out: u64,
    pub total_cost_micro_usd: u64,
    pub flagged_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostSummary {
    pub total_events: u64,
    pub total_flagged: u64,
    pub total_cost_micro_usd: u64,
    pub local_gpu_events: u64,
    pub cloud_api_events: u64,
    pub by_provider: Vec<ProviderCostRow>,
    pub by_agent: Vec<AgentCostRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceSummary {
    pub trace_id: String,
    pub root_agent: String,
    pub started_ms: i64,
    pub ended_ms: i64,
    pub event_count: u64,
    pub flagged_count: u64,
    pub total_cost_micro_usd: u64,
    pub data_origin: DataOrigin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrityReport {
    pub ok: bool,
    pub rows_checked: u64,
    pub broken_seq: Option<i64>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEventOutcome {
    pub event: AuditEvent,
    pub loop_hit_count: u32,
    pub loop_triggered: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_type_aliases_parse_and_reject_unknown() {
        assert_eq!(
            ProviderType::from_str("local_gpu").ok(),
            Some(ProviderType::LocalGpu)
        );
        assert_eq!(
            ProviderType::from_str("ollama").ok(),
            Some(ProviderType::LocalGpu)
        );
        assert_eq!(
            ProviderType::from_str("cloud_api").ok(),
            Some(ProviderType::CloudApi)
        );
        assert_eq!(
            ProviderType::from_str("mcp_stdio").ok(),
            Some(ProviderType::McpStdio)
        );
        assert_eq!(
            ProviderType::from_str("system").ok(),
            Some(ProviderType::System)
        );
        assert!(ProviderType::from_str("unknown_backend").is_err());
    }

    #[test]
    fn data_origin_roundtrip() {
        assert_eq!(DataOrigin::from_str("live").ok(), Some(DataOrigin::Live));
        assert_eq!(DataOrigin::from_str("demo").ok(), Some(DataOrigin::Demo));
        assert!(DataOrigin::from_str("synthetic").is_err());
    }

    #[test]
    fn fingerprint_is_deterministic_and_sensitive_to_payload() {
        let f1 = crate::store::compute_fingerprint("agent", "tool", r#"{"x":1}"#);
        let f2 = crate::store::compute_fingerprint("agent", "tool", r#"{"x":1}"#);
        let f3 = crate::store::compute_fingerprint("agent", "tool", r#"{"x":2}"#);
        assert_eq!(f1, f2);
        assert_ne!(f1, f3);
        assert_eq!(f1.len(), 64);
    }

    #[test]
    fn chain_hash_changes_when_previous_hash_changes() {
        let h1 = crate::store::compute_chain_hash("prev1", "e1", "t1", 100, "fp");
        let h2 = crate::store::compute_chain_hash("prev2", "e1", "t1", 100, "fp");
        assert_ne!(h1, h2);
        assert_eq!(h1.len(), 64);
    }
}
