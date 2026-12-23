use antlua_antlr::{compile_grammar, describe_grammar, get_builtin, parse_input};
use antlua_core::ExecutionBudget;
use antlua_lua::run_lua_script;
use antlua_query::query_tree;
use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;

/// Minimal stdio JSON-RPC 2.0 Model Context Protocol (MCP) server for coding agents.
pub fn run_mcp_stdio(workspace: &Path, max_fuel: u64) -> anyhow::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {e}") }
                });
                writeln!(stdout, "{err}")?;
                stdout.flush()?;
                continue;
            }
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // Notifications have no id and require no response.
        if id.is_none() {
            continue;
        }

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "antlua", "version": env!("CARGO_PKG_VERSION") }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tool_definitions() }
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match dispatch_tool(tool_name, &args, workspace, max_fuel) {
                    Ok(payload) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&payload).unwrap_or_default() }]
                        }
                    }),
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "isError": true,
                            "content": [{ "type": "text", "text": e }]
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("unknown method: {method}") }
            }),
        };

        writeln!(stdout, "{response}")?;
        stdout.flush()?;
    }

    Ok(())
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "antlua_describe_grammar",
            "description": "Inspect an ANTLR4 .g4 grammar (or built-in name like 'minijs', 'expr', 'json', 'sql', 'graphql') and return rules, fields, tokens, and compact BNF.",
            "inputSchema": {
                "type": "object",
                "properties": { "grammar": { "type": "string" } },
                "required": ["grammar"]
            }
        },
        {
            "name": "antlua_parse_sample",
            "description": "Parse sample input using an ANTLR4 .g4 grammar and return the indented CST + syntax diagnostics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "grammar": { "type": "string" },
                    "input": { "type": "string" },
                    "start_rule": { "type": "string" },
                    "max_depth": { "type": "integer" }
                },
                "required": ["grammar", "input"]
            }
        },
        {
            "name": "antlua_query_repo",
            "description": "Run a fast Rust-side S-expression structural query over input text or a file path in the workspace.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "grammar": { "type": "string" },
                    "query": { "type": "string" },
                    "input": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["grammar", "query"]
            }
        },
        {
            "name": "antlua_run_lua",
            "description": "Execute a sandboxed Lua 5.4 script over an ANTLR4 parse tree and return emitted records, unified diff, and re-parse validation.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "grammar": { "type": "string" },
                    "lua": { "type": "string" },
                    "input": { "type": "string" },
                    "path": { "type": "string" },
                    "validate_reparse": { "type": "boolean" }
                },
                "required": ["grammar", "lua"]
            }
        },
        {
            "name": "antlua_save_tool",
            "description": "Save a verified Lua 5.4 structural analysis or rewrite script into .antlua/tools/ for reuse.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "grammar": { "type": "string" },
                    "lua": { "type": "string" },
                    "description": { "type": "string" }
                },
                "required": ["name", "grammar", "lua"]
            }
        }
    ])
}

fn resolve_grammar_text(raw: &str, workspace: &Path) -> Result<String, String> {
    if let Some(b) = get_builtin(raw) {
        return Ok(b.grammar);
    }
    let p = workspace.join(raw);
    if p.is_file() {
        return fs::read_to_string(p).map_err(|e| e.to_string());
    }
    Ok(raw.to_string())
}

fn dispatch_tool(
    name: &str,
    args: &Value,
    workspace: &Path,
    max_fuel: u64,
) -> Result<Value, String> {
    match name {
        "antlua_describe_grammar" => {
            let g_raw = args
                .get("grammar")
                .and_then(Value::as_str)
                .ok_or("missing grammar")?;
            let g_text = resolve_grammar_text(g_raw, workspace)?;
            let compiled = compile_grammar(&g_text, None).map_err(|e| e.to_string())?;
            Ok(serde_json::to_value(describe_grammar(&compiled)).unwrap_or_default())
        }
        "antlua_parse_sample" => {
            let g_raw = args
                .get("grammar")
                .and_then(Value::as_str)
                .ok_or("missing grammar")?;
            let input = args
                .get("input")
                .and_then(Value::as_str)
                .ok_or("missing input")?;
            let start_rule = args.get("start_rule").and_then(Value::as_str);
            let max_depth = args
                .get("max_depth")
                .and_then(Value::as_u64)
                .map(|d| d as usize);
            let g_text = resolve_grammar_text(g_raw, workspace)?;
            let compiled = compile_grammar(&g_text, None).map_err(|e| e.to_string())?;
            let tree = parse_input(&compiled, input, start_rule);
            Ok(json!({
                "valid": tree.is_valid(),
                "tree": tree.to_indented_tree(max_depth),
                "diagnostics": tree.diagnostics,
            }))
        }
        "antlua_query_repo" => {
            let g_raw = args
                .get("grammar")
                .and_then(Value::as_str)
                .ok_or("missing grammar")?;
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .ok_or("missing query")?;
            let input = if let Some(s) = args.get("input").and_then(Value::as_str) {
                s.to_string()
            } else if let Some(rel) = args.get("path").and_then(Value::as_str) {
                fs::read_to_string(workspace.join(rel)).map_err(|e| e.to_string())?
            } else {
                return Err("provide either 'input' or 'path'".to_string());
            };
            let g_text = resolve_grammar_text(g_raw, workspace)?;
            let compiled = compile_grammar(&g_text, None).map_err(|e| e.to_string())?;
            let tree = parse_input(&compiled, &input, None);
            let hits = query_tree(&tree, query).map_err(|e| e.to_string())?;
            let mapped: Vec<Value> = hits
                .iter()
                .map(|m| {
                    let caps: serde_json::Map<String, Value> = m
                        .captures
                        .iter()
                        .map(|(k, &id)| (k.clone(), Value::String(tree.text(id).to_string())))
                        .collect();
                    json!({
                        "root_span": tree.node(m.root).map(|n| n.span),
                        "captures": caps,
                    })
                })
                .collect();
            Ok(json!({ "matches": mapped, "count": mapped.len() }))
        }
        "antlua_run_lua" => {
            let g_raw = args
                .get("grammar")
                .and_then(Value::as_str)
                .ok_or("missing grammar")?;
            let lua = args
                .get("lua")
                .and_then(Value::as_str)
                .ok_or("missing lua")?;
            let (input, label) = if let Some(s) = args.get("input").and_then(Value::as_str) {
                (s.to_string(), "input".to_string())
            } else if let Some(rel) = args.get("path").and_then(Value::as_str) {
                let txt = fs::read_to_string(workspace.join(rel)).map_err(|e| e.to_string())?;
                (txt, rel.to_string())
            } else {
                return Err("provide either 'input' or 'path'".to_string());
            };
            let validate_reparse = args
                .get("validate_reparse")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let g_text = resolve_grammar_text(g_raw, workspace)?;
            let compiled = compile_grammar(&g_text, None).map_err(|e| e.to_string())?;
            let tree = parse_input(&compiled, &input, None);
            let budget = ExecutionBudget {
                max_fuel,
                ..ExecutionBudget::default()
            };
            let report = run_lua_script(&compiled, tree, lua, budget, validate_reparse, &label);
            Ok(serde_json::to_value(report).unwrap_or_default())
        }
        "antlua_save_tool" => {
            let tool_name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or("missing name")?;
            let grammar = args
                .get("grammar")
                .and_then(Value::as_str)
                .ok_or("missing grammar")?;
            let lua = args
                .get("lua")
                .and_then(Value::as_str)
                .ok_or("missing lua")?;
            let description = args
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("");
            let dir = workspace.join(".antlua/tools");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let safe: String = tool_name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .collect();
            let path = dir.join(format!("{safe}.json"));
            let payload = json!({
                "name": tool_name,
                "grammar": grammar,
                "lua": lua,
                "description": description,
            });
            fs::write(
                &path,
                serde_json::to_string_pretty(&payload).unwrap_or_default(),
            )
            .map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "path": path.to_string_lossy() }))
        }
        other => Err(format!("unknown tool: {other}")),
    }
}
