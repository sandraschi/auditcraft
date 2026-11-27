#![forbid(unsafe_code)]

mod mcp;
mod web;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use clap::{Parser, Subcommand};

use auditcraft_core::bus::{Command, dispatch};
use auditcraft_core::default_db_path;
use auditcraft_core::model::{DataOrigin, EventQuery, NewEventInput, ProviderType};
use auditcraft_core::store::AuditStore;

#[derive(Parser)]
#[command(
    name = "auditcraft-mcp",
    version,
    about = "AuditCraft CLI, MCP 2026-07-28 stdio server, and opt-in Tailnet SSE companion"
)]
struct Cli {
    /// Path to SQLite WAL ledger (defaults to %LOCALAPPDATA%/AuditCraft/auditcraft.db)
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    /// Emit machine-readable JSON on stdout
    #[arg(long, global = true, default_value_t = false)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Launch the MCP 2026-07-28 JSON-RPC stdio server
    Mcp,
    /// Seed deterministic demo traces (labeled demo) including a 3-hit retry loop
    Demo,
    /// Append a single telemetry event
    Log {
        #[arg(long)]
        trace_id: String,
        #[arg(long)]
        parent_event_id: Option<String>,
        #[arg(long)]
        agent: String,
        #[arg(long, default_value = "system")]
        provider: String,
        #[arg(long)]
        tool: String,
        #[arg(long, default_value = "{}")]
        payload: String,
        #[arg(long, default_value_t = 0)]
        latency_ms: u64,
        #[arg(long, default_value_t = 0)]
        tokens_in: u64,
        #[arg(long, default_value_t = 0)]
        tokens_out: u64,
        #[arg(long, default_value_t = 0)]
        cost_micro_usd: u64,
    },
    /// Query events with optional trace, agent, provider, flagged, or FTS5 filters
    Query {
        #[arg(long)]
        trace_id: Option<String>,
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        provider: Option<String>,
        #[arg(long, default_value_t = false)]
        flagged_only: bool,
        #[arg(long)]
        fts: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Reconstruct the O(N) causal execution waterfall for a trace_id
    Trace { trace_id: String },
    /// List recent traces
    Traces {
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// List active and historical BLAKE3 loop alerts
    Loops,
    /// Print local-vs-cloud token and micro-dollar cost summary
    Costs,
    /// Verify append-only BLAKE3 fingerprints and chain hashes from genesis
    Verify,
    /// Export an atomic single-file SQLite VACUUM INTO snapshot (safe for LifeboatCraft backup)
    Backup { dest: PathBuf },
    /// Inspect or export bundled Agent Skills
    Skills {
        #[command(subcommand)]
        action: SkillAction,
    },
    /// Launch opt-in Tailnet HTTP/SSE live companion (claimed port 11265)
    Web {
        #[arg(long, default_value = "127.0.0.1:11265")]
        bind: String,
    },
}

#[derive(Subcommand)]
enum SkillAction {
    List,
    Show {
        name: String,
    },
    Export {
        #[arg(long)]
        to: PathBuf,
        #[arg(long, default_value_t = false)]
        force: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let db_path = cli.db.unwrap_or_else(default_db_path);

    if let Commands::Web { bind } = cli.command {
        let addr: SocketAddr = match bind.parse() {
            Ok(a) => a,
            Err(e) => {
                eprintln!("[auditcraft-mcp] invalid bind address '{bind}': {e}");
                return ExitCode::FAILURE;
            }
        };
        let rt = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(r) => r,
            Err(e) => {
                eprintln!("[auditcraft-mcp] failed to start tokio runtime: {e}");
                return ExitCode::FAILURE;
            }
        };
        return match rt.block_on(web::run_web_server(db_path, addr)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("[auditcraft-mcp] {e}");
                ExitCode::FAILURE
            }
        };
    }

    let mut store = match AuditStore::open(&db_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "[auditcraft-mcp] failed to open ledger {}: {e}",
                db_path.display()
            );
            return ExitCode::FAILURE;
        }
    };

    if matches!(cli.command, Commands::Mcp) {
        return match mcp::run_mcp_stdio(&mut store) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("[auditcraft-mcp] stdio error: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let cmd = match cli.command {
        Commands::Demo => Command::SeedDemo,
        Commands::Log {
            trace_id,
            parent_event_id,
            agent,
            provider,
            tool,
            payload,
            latency_ms,
            tokens_in,
            tokens_out,
            cost_micro_usd,
        } => {
            let provider_type = match ProviderType::from_str(&provider) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("[auditcraft-mcp] {e}");
                    return ExitCode::FAILURE;
                }
            };
            Command::LogEvent(NewEventInput {
                trace_id,
                parent_event_id,
                source_agent: agent,
                provider_type,
                tool_name: tool,
                payload_json: payload,
                latency_ms,
                tokens_in,
                tokens_out,
                cost_micro_usd,
                timestamp_ms: None,
                data_origin: DataOrigin::Live,
            })
        }
        Commands::Query {
            trace_id,
            agent,
            provider,
            flagged_only,
            fts,
            limit,
        } => {
            let provider_type = match provider {
                Some(ref p) => match ProviderType::from_str(p) {
                    Ok(parsed) => Some(parsed),
                    Err(e) => {
                        eprintln!("[auditcraft-mcp] {e}");
                        return ExitCode::FAILURE;
                    }
                },
                None => None,
            };
            Command::QueryEvents(EventQuery {
                trace_id,
                source_agent: agent,
                provider_type,
                flagged_only,
                fts_query: fts,
                limit: Some(limit),
            })
        }
        Commands::Trace { trace_id } => Command::GetTraceTree { trace_id },
        Commands::Traces { limit } => Command::ListTraces { limit: Some(limit) },
        Commands::Loops => Command::ListLoops,
        Commands::Costs => Command::CostSummary,
        Commands::Verify => Command::VerifyIntegrity,
        Commands::Backup { dest } => Command::BackupSnapshot {
            dest_path: dest.to_string_lossy().to_string(),
        },
        Commands::Skills { action } => match action {
            SkillAction::List => Command::SkillRead { name: None },
            SkillAction::Show { name } => Command::SkillRead { name: Some(name) },
            SkillAction::Export { to, force } => {
                match auditcraft_core::skills::export_skills(&to, force) {
                    Ok(paths) => {
                        for p in paths {
                            println!("{p}");
                        }
                        return ExitCode::SUCCESS;
                    }
                    Err(e) => {
                        eprintln!("[auditcraft-mcp] skills export failed: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            }
        },
        Commands::Mcp | Commands::Web { .. } => return ExitCode::SUCCESS,
    };

    let result = dispatch(&mut store, cmd);
    let has_err = result.get("error").is_some();
    let rendered = if cli.json {
        serde_json::to_string(&result)
    } else {
        serde_json::to_string_pretty(&result)
    };
    match rendered {
        Ok(s) => println!("{s}"),
        Err(e) => {
            eprintln!("[auditcraft-mcp] failed to format output: {e}");
            return ExitCode::FAILURE;
        }
    }

    if has_err {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
