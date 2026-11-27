use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::sync::broadcast;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;

use auditcraft_core::model::NewEventInput;
use auditcraft_core::store::AuditStore;

#[derive(Clone)]
struct WebState {
    store: Arc<Mutex<AuditStore>>,
    tx: broadcast::Sender<String>,
}

const INDEX_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>AuditCraft Live Telemetry</title>
<style>
  body { font-family: system-ui, sans-serif; margin: 1.5rem; background: #0f172a; color: #e2e8f0; }
  h1 { margin: 0 0 0.5rem 0; font-size: 1.35rem; }
  .meta { color: #94a3b8; font-size: 0.9rem; margin-bottom: 1rem; }
  .card { background: #1e293b; border: 1px solid #334155; border-radius: 8px; padding: 1rem; margin-bottom: 1rem; }
  pre { white-space: pre-wrap; word-break: break-word; font-size: 0.85rem; margin: 0; }
  .flag { color: #f87171; font-weight: 700; }
</style>
</head>
<body>
  <h1>AuditCraft Live Tailnet Companion</h1>
  <div class="meta">Connected to local SQLite WAL ledger via Server-Sent Events (/api/stream)</div>
  <div class="card"><strong>Loop Alerts</strong><pre id="loops">Loading...</pre></div>
  <div class="card"><strong>Live Stream</strong><pre id="stream">Waiting for events...</pre></div>
  <script>
    async function refresh() {
      const loops = await (await fetch('/api/loops')).json();
      document.getElementById('loops').textContent = JSON.stringify(loops, null, 2);
    }
    refresh();
    const es = new EventSource('/api/stream');
    es.onmessage = (e) => {
      const el = document.getElementById('stream');
      el.textContent = e.data + "\n" + el.textContent;
      refresh();
    };
  </script>
</body>
</html>
"#;

pub async fn run_web_server(db_path: PathBuf, bind_addr: SocketAddr) -> Result<(), String> {
    let store = AuditStore::open(&db_path).map_err(|e| format!("failed to open db: {e}"))?;
    let (tx, _rx) = broadcast::channel::<String>(256);
    let state = WebState {
        store: Arc::new(Mutex::new(store)),
        tx,
    };

    let app = Router::new()
        .route("/", get(index))
        .route("/api/health", get(health))
        .route("/api/traces", get(traces))
        .route("/api/loops", get(loops))
        .route("/api/costs", get(costs))
        .route("/api/events", post(ingest_event))
        .route("/api/stream", get(sse_stream))
        .with_state(state);

    eprintln!(
        "[auditcraft-web] listening on http://{bind_addr} (db: {})",
        db_path.display()
    );
    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .map_err(|e| format!("failed to bind {bind_addr}: {e}"))?;
    axum::serve(listener, app)
        .await
        .map_err(|e| format!("axum server error: {e}"))
}

async fn index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "auditcraft",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

async fn traces(State(state): State<WebState>) -> impl IntoResponse {
    let guard = state
        .store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match guard.list_traces(100) {
        Ok(list) => (StatusCode::OK, Json(json!(list))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn loops(State(state): State<WebState>) -> impl IntoResponse {
    let guard = state
        .store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match guard.list_loops() {
        Ok(list) => (StatusCode::OK, Json(json!(list))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn costs(State(state): State<WebState>) -> impl IntoResponse {
    let guard = state
        .store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match guard.cost_summary() {
        Ok(summary) => (StatusCode::OK, Json(json!(summary))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn ingest_event(
    State(state): State<WebState>,
    Json(input): Json<NewEventInput>,
) -> impl IntoResponse {
    let outcome = {
        let mut guard = state
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.log_event(input)
    };
    match outcome {
        Ok(out) => {
            if let Ok(serialized) = serde_json::to_string(&out) {
                let _ = state.tx.send(serialized);
            }
            (StatusCode::CREATED, Json(json!(out)))
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn sse_stream(
    State(state): State<WebState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(payload) => Some(Ok(Event::default().data(payload))),
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}
