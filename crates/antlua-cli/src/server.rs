use antlua_antlr::{builtin_examples, compile_grammar, describe_grammar, parse_input};
use antlua_core::ExecutionBudget;
use antlua_lua::run_lua_script;
use antlua_query::query_tree;
use axum::extract::State;
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use walkdir::WalkDir;

include!(concat!(env!("OUT_DIR"), "/antlua_assets.rs"));

#[derive(Clone)]
pub struct AppState {
    pub workspace: PathBuf,
}

pub async fn run_server(host: String, port: u16, workspace: PathBuf) -> anyhow::Result<()> {
    let state = Arc::new(AppState { workspace });

    let app = Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/builtins", get(builtins))
        .route("/api/v1/describe", post(api_describe))
        .route("/api/v1/parse", post(api_parse))
        .route("/api/v1/query", post(api_query))
        .route("/api/v1/run", post(api_run))
        .route("/api/v1/repo/run", post(api_repo_run))
        .route("/api/v1/tools", get(api_list_tools).post(api_save_tool))
        .fallback(serve_embedded_ui)
        .layer(CorsLayer::permissive())
        .with_state(state);

    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(
        "antlua studio listening on http://{addr} (embedded_ui={EMBEDDED_UI_AVAILABLE})"
    );
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "mode": "local",
        "embedded_ui": EMBEDDED_UI_AVAILABLE,
        "workspace": state.workspace.to_string_lossy(),
        "capabilities": ["describe", "parse", "query", "run", "repo", "tools"],
    }))
}

async fn builtins() -> Json<serde_json::Value> {
    Json(serde_json::to_value(builtin_examples()).unwrap_or_default())
}

#[derive(Deserialize)]
struct DescribeReq {
    grammar: String,
    #[serde(default)]
    lexer_grammar: Option<String>,
}

async fn api_describe(Json(req): Json<DescribeReq>) -> Response {
    match compile_grammar(&req.grammar, req.lexer_grammar.as_deref()) {
        Ok(g) => Json(describe_grammar(&g)).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct ParseReq {
    grammar: String,
    #[serde(default)]
    lexer_grammar: Option<String>,
    input: String,
    #[serde(default)]
    start_rule: Option<String>,
}

async fn api_parse(Json(req): Json<ParseReq>) -> Response {
    match compile_grammar(&req.grammar, req.lexer_grammar.as_deref()) {
        Ok(g) => Json(parse_input(&g, &req.input, req.start_rule.as_deref())).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct QueryReq {
    grammar: String,
    #[serde(default)]
    lexer_grammar: Option<String>,
    input: String,
    query: String,
    #[serde(default)]
    start_rule: Option<String>,
}

async fn api_query(Json(req): Json<QueryReq>) -> Response {
    let compiled = match compile_grammar(&req.grammar, req.lexer_grammar.as_deref()) {
        Ok(g) => g,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let tree = parse_input(&compiled, &req.input, req.start_rule.as_deref());
    match query_tree(&tree, &req.query) {
        Ok(matches) => Json(serde_json::json!({
            "matches": matches,
            "diagnostics": tree.diagnostics,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct RunReq {
    grammar: String,
    #[serde(default)]
    lexer_grammar: Option<String>,
    input: String,
    lua: String,
    #[serde(default)]
    start_rule: Option<String>,
    #[serde(default)]
    budget: Option<ExecutionBudget>,
    #[serde(default = "default_true")]
    validate_reparse: bool,
    #[serde(default)]
    file_label: Option<String>,
}

fn default_true() -> bool {
    true
}

async fn api_run(Json(req): Json<RunReq>) -> Response {
    let compiled = match compile_grammar(&req.grammar, req.lexer_grammar.as_deref()) {
        Ok(g) => g,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let t0 = std::time::Instant::now();
    let tree = parse_input(&compiled, &req.input, req.start_rule.as_deref());
    let parse_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = std::time::Instant::now();
    let mut report = run_lua_script(
        &compiled,
        tree,
        &req.lua,
        req.budget.unwrap_or_default(),
        req.validate_reparse,
        req.file_label.as_deref().unwrap_or("input"),
    );
    report.telemetry.parse_ms = parse_ms;
    report.telemetry.lua_ms = t1.elapsed().as_secs_f64() * 1000.0;
    Json(report).into_response()
}

#[derive(Deserialize)]
struct RepoRunReq {
    grammar: String,
    lua: String,
    #[serde(default)]
    extension: Option<String>,
    #[serde(default)]
    start_rule: Option<String>,
    #[serde(default = "default_true")]
    validate_reparse: bool,
}

async fn api_repo_run(State(state): State<Arc<AppState>>, Json(req): Json<RepoRunReq>) -> Response {
    let compiled = match compile_grammar(&req.grammar, None) {
        Ok(g) => g,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };

    let files: Vec<PathBuf> = WalkDir::new(&state.workspace)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git" | "node_modules" | "target" | "dist" | "dist-server"
            )
        })
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter(|e| match &req.extension {
            Some(ext) => {
                e.path().extension().and_then(|s| s.to_str()) == Some(ext.trim_start_matches('.'))
            }
            None => true,
        })
        .take(500)
        .map(|e| e.into_path())
        .collect();

    let results: Vec<serde_json::Value> = files
        .par_iter()
        .filter_map(|path| {
            let content = fs::read_to_string(path).ok()?;
            let rel = path
                .strip_prefix(&state.workspace)
                .unwrap_or(path)
                .to_string_lossy()
                .to_string();
            let tree = parse_input(&compiled, &content, req.start_rule.as_deref());
            let report = run_lua_script(
                &compiled,
                tree,
                &req.lua,
                ExecutionBudget::default(),
                req.validate_reparse,
                &rel,
            );
            Some(serde_json::json!({
                "file": rel,
                "report": report,
            }))
        })
        .collect();

    Json(serde_json::json!({
        "files_scanned": results.len(),
        "results": results,
    }))
    .into_response()
}

#[derive(Serialize, Deserialize)]
struct SavedTool {
    name: String,
    grammar: String,
    lua: String,
    #[serde(default)]
    description: String,
}

async fn api_list_tools(State(state): State<Arc<AppState>>) -> Json<Vec<SavedTool>> {
    let dir = state.workspace.join(".antlua/tools");
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.path().extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(raw) = fs::read_to_string(entry.path()) {
                    if let Ok(tool) = serde_json::from_str::<SavedTool>(&raw) {
                        out.push(tool);
                    }
                }
            }
        }
    }
    Json(out)
}

async fn api_save_tool(
    State(state): State<Arc<AppState>>,
    Json(tool): Json<SavedTool>,
) -> Response {
    let dir = state.workspace.join(".antlua/tools");
    if let Err(e) = fs::create_dir_all(&dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response();
    }
    let safe_name: String = tool
        .name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let path = dir.join(format!("{safe_name}.json"));
    match serde_json::to_string_pretty(&tool)
        .map_err(|e| e.to_string())
        .and_then(|s| fs::write(&path, s).map_err(|e| e.to_string()))
    {
        Ok(()) => {
            Json(serde_json::json!({ "ok": true, "path": path.to_string_lossy() })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

async fn serve_embedded_ui(uri: Uri) -> Response {
    if !EMBEDDED_UI_AVAILABLE {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "AntLua embedded UI is not built. Run `npm run build:server` and rebuild `antlua-cli`.",
        )
            .into_response();
    }
    let raw_path = uri.path();
    let lookup_path = if raw_path == "/" {
        "/index.html"
    } else {
        raw_path
    };

    if let Some((mime, bytes)) = lookup_embedded_asset(lookup_path) {
        let cache = if lookup_path.starts_with("/assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        return (
            [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)],
            bytes,
        )
            .into_response();
    }

    // SPA fallback for client-side routes (never for /api/*).
    if !raw_path.starts_with("/api/") {
        if let Some((mime, bytes)) = lookup_embedded_asset("/index.html") {
            return (
                [
                    (header::CONTENT_TYPE, mime),
                    (header::CACHE_CONTROL, "no-cache"),
                ],
                bytes,
            )
                .into_response();
        }
    }

    (StatusCode::NOT_FOUND, "Not Found").into_response()
}
