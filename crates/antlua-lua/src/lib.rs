use antlua_antlr::{ast::CompiledGrammar, describe_grammar, parse_input};
use antlua_core::{
    EditOp, ExecutionBudget, GrammarSpec, NodeId, ParseTree, RunReport, RunTelemetry,
};
use antlua_edit::apply_edits_with_validator;
use antlua_query::query_tree;
use piccolo::{
    Callback, CallbackReturn, Closure, Context, Error, Executor, Fuel, IntoValue, Lua,
    RuntimeError, Table, Value,
};
use regex::Regex;
use std::cell::RefCell;
use std::rc::Rc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LuaRunError {
    #[error("Lua execution exceeded instruction fuel budget ({0} ops)")]
    FuelExceeded(u64),
    #[error("Lua execution exceeded memory budget ({0} bytes)")]
    MemoryExceeded(usize),
    #[error("Lua error: {0}")]
    Runtime(String),
}

struct HostState {
    tree: ParseTree,
    spec: GrammarSpec,
    budget: ExecutionBudget,
    emitted: Vec<serde_json::Value>,
    logs: Vec<String>,
    edits: Vec<EditOp>,
    nodes_visited: u64,
    matches_found: u64,
}

const ANTLUA_PRELUDE: &str = r#"
local NodeMT = {}
NodeMT.__index = NodeMT

local function wrap_node(id)
  if id == nil then return nil end
  return setmetatable({ _id = id }, NodeMT)
end

function NodeMT:id() return self._id end
function NodeMT:type() return __antlua_node_type(self._id) end
function NodeMT:field_name() return __antlua_node_field_name(self._id) end
function NodeMT:text() return __antlua_node_text(self._id) end
function NodeMT:span() return __antlua_node_span(self._id) end
function NodeMT:parent() return wrap_node(__antlua_node_parent(self._id)) end
function NodeMT:trivia() return __antlua_node_trivia(self._id) end

function NodeMT:children()
  local ids = __antlua_node_children(self._id)
  local out = {}
  for i = 1, #ids do
    out[i] = wrap_node(ids[i])
  end
  return out
end

function NodeMT:child(idx)
  local ids = __antlua_node_children(self._id)
  return wrap_node(ids[idx])
end

function NodeMT:field(name)
  return wrap_node(__antlua_node_field(self._id, name))
end

function NodeMT:fields(name)
  local ids = __antlua_node_fields(self._id, name)
  local out = {}
  for i = 1, #ids do
    out[i] = wrap_node(ids[i])
  end
  return out
end

grammar = {}
function grammar:describe()
  return __antlua_grammar_describe()
end
function grammar:rule(name)
  local spec = __antlua_grammar_describe()
  for _, r in ipairs(spec.rules) do
    if r.name == name then return r end
  end
  return nil
end

tree = {}
function tree:root()
  return wrap_node(__antlua_tree_root())
end
function tree:source()
  return __antlua_tree_source()
end
function tree:diagnostics()
  return __antlua_tree_diagnostics()
end
function tree:query(pattern, cb)
  local raw = __antlua_query(pattern)
  local results = {}
  for i = 1, #raw do
    local entry = raw[i]
    local m = { root = wrap_node(entry.root) }
    for k, v in pairs(entry.captures) do
      m[k] = wrap_node(v)
    end
    if cb ~= nil then
      cb(m)
    else
      results[#results + 1] = m
    end
  end
  if cb == nil then return results end
end

local function walk_rec(node, visitor)
  if type(visitor) == "function" then
    if visitor(node) == false then return end
    for _, ch in ipairs(node:children()) do
      walk_rec(ch, visitor)
    end
  elseif type(visitor) == "table" then
    local enter_fn = visitor.enter
    if enter_fn ~= nil and enter_fn(node) == false then return end
    local by_type = visitor[node:type()]
    if by_type ~= nil and by_type(node) == false then return end
    for _, ch in ipairs(node:children()) do
      walk_rec(ch, visitor)
    end
    local leave_fn = visitor.leave
    if leave_fn ~= nil then leave_fn(node) end
  end
end

function tree:walk(visitor)
  walk_rec(self:root(), visitor)
end

edits = {}
function edits:replace(node, text)
  __antlua_edit_replace(node._id, tostring(text))
end
function edits:insert_before(node, text)
  __antlua_edit_insert_before(node._id, tostring(text))
end
function edits:insert_after(node, text)
  __antlua_edit_insert_after(node._id, tostring(text))
end
function edits:delete(node)
  __antlua_edit_delete(node._id)
end

function rewrite(cfg)
  assert(type(cfg) == "table" and type(cfg.query) == "string", "rewrite requires { query = '...' }")
  tree:query(cfg.query, function(m)
    if cfg.where == nil or cfg.where(m) then
      local target = (cfg.target ~= nil) and m[cfg.target] or m.root
      if target ~= nil then
        local replacement = type(cfg.replace) == "function" and cfg.replace(m) or tostring(cfg.replace)
        edits:replace(target, replacement)
      end
    end
  end)
end

function emit(val)
  __antlua_emit(val)
end

function log(msg)
  __antlua_log(tostring(msg))
end

re = {
  match = function(pat, s) return __antlua_re_match(pat, s) end,
  find_all = function(pat, s) return __antlua_re_find_all(pat, s) end,
}

json = {
  encode = function(v) return __antlua_json_encode(v) end,
  decode = function(s) return __antlua_json_decode(s) end,
}
"#;

/// Execute a Lua 5.4 script over a parsed tree with strict fuel & memory sandboxing.
pub fn run_lua_script(
    compiled: &CompiledGrammar,
    tree: ParseTree,
    lua_source: &str,
    budget: ExecutionBudget,
    validate_reparse: bool,
    file_label: &str,
) -> RunReport {
    let spec = describe_grammar(compiled);
    let grammar_name = tree.grammar_name.clone();
    let start_rule = tree.start_rule.clone();
    let parse_diagnostics = tree.diagnostics.clone();
    let portability_warnings = compiled.portability_warnings.clone();
    let original_source = tree.source.clone();

    let host = Rc::new(RefCell::new(HostState {
        tree,
        spec,
        budget,
        emitted: Vec::new(),
        logs: Vec::new(),
        edits: Vec::new(),
        nodes_visited: 0,
        matches_found: 0,
    }));

    let mut lua = Lua::core();

    // Register host primitives inside the sandboxed Lua VM.
    if let Err(err) = register_host_api(&mut lua, &host) {
        return error_report(
            grammar_name,
            start_rule,
            parse_diagnostics,
            portability_warnings,
            budget,
            format!("failed to initialize Lua runtime: {err}"),
        );
    }

    // Load and execute the pure-Lua AntLua prelude.
    let prelude_res = run_chunk(
        &mut lua,
        "antlua:prelude",
        ANTLUA_PRELUDE,
        500_000,
        budget.max_memory_bytes,
    );
    if let Err(err) = prelude_res {
        return error_report(
            grammar_name,
            start_rule,
            parse_diagnostics,
            portability_warnings,
            budget,
            format!("prelude error: {err}"),
        );
    }

    // Execute user/agent Lua script under strict fuel + memory limits.
    let run_res = run_chunk(
        &mut lua,
        "antlua:script",
        lua_source,
        budget.max_fuel,
        budget.max_memory_bytes,
    );

    let (fuel_used, run_err) = match run_res {
        Ok(used) => (used, None),
        Err(e) => (budget.max_fuel, Some(e.to_string())),
    };

    let state = host.borrow();
    let mut final_error = run_err;

    let edit_result = if !state.edits.is_empty() && final_error.is_none() {
        let validator = if validate_reparse {
            let sr = start_rule.clone();
            Some(move |patched: &str| parse_input(compiled, patched, Some(&sr)).diagnostics)
        } else {
            None
        };
        match apply_edits_with_validator(&original_source, &state.edits, file_label, validator) {
            Ok(res) => Some(res),
            Err(e) => {
                final_error = Some(format!("edit error: {e}"));
                None
            }
        }
    } else {
        None
    };

    let edits_applied = edit_result.as_ref().map_or(0, |r| r.applied_count);

    RunReport {
        grammar_name,
        start_rule,
        emitted: state.emitted.clone(),
        logs: state.logs.clone(),
        edits: state.edits.clone(),
        edit_result,
        parse_diagnostics,
        portability_warnings,
        telemetry: RunTelemetry {
            parse_ms: 0.0,
            lua_ms: 0.0,
            fuel_used,
            fuel_limit: budget.max_fuel,
            nodes_visited: state.nodes_visited,
            matches_found: state.matches_found,
            edits_applied,
        },
        error: final_error,
    }
}

fn error_report(
    grammar_name: String,
    start_rule: String,
    parse_diagnostics: Vec<antlua_core::ParseDiagnostic>,
    portability_warnings: Vec<antlua_core::PortabilityWarning>,
    budget: ExecutionBudget,
    error: String,
) -> RunReport {
    RunReport {
        grammar_name,
        start_rule,
        emitted: Vec::new(),
        logs: Vec::new(),
        edits: Vec::new(),
        edit_result: None,
        parse_diagnostics,
        portability_warnings,
        telemetry: RunTelemetry {
            fuel_limit: budget.max_fuel,
            ..RunTelemetry::default()
        },
        error: Some(error),
    }
}

fn run_chunk(
    lua: &mut Lua,
    chunk_name: &str,
    code: &str,
    max_fuel: u64,
    max_memory_bytes: usize,
) -> Result<u64, LuaRunError> {
    let executor = lua
        .try_enter(|ctx| {
            let closure = Closure::load(ctx, Some(chunk_name), code.as_bytes())?;
            Ok(ctx.stash(Executor::start(ctx, closure.into(), ())))
        })
        .map_err(|e| LuaRunError::Runtime(e.to_string()))?;

    let mut fuel_used: u64 = 0;
    loop {
        let remaining = max_fuel.saturating_sub(fuel_used);
        if remaining == 0 {
            return Err(LuaRunError::FuelExceeded(max_fuel));
        }
        let slice = remaining.min(8_192) as i32;
        let mut fuel = Fuel::with(slice);
        let finished = lua.enter(|ctx| ctx.fetch(&executor).step(ctx, &mut fuel));
        let step_consumed = (slice - fuel.remaining()).max(1) as u64;
        fuel_used = fuel_used.saturating_add(step_consumed);

        if lua.total_memory() > max_memory_bytes {
            return Err(LuaRunError::MemoryExceeded(max_memory_bytes));
        }
        if finished {
            break;
        }
    }

    lua.try_enter(|ctx| {
        let inner = ctx
            .fetch(&executor)
            .take_result::<()>(ctx)
            .map_err(|e| Error::from(RuntimeError::from(e)))?;
        inner
    })
    .map_err(|e| LuaRunError::Runtime(e.to_string()))?;

    Ok(fuel_used)
}

fn register_host_api(lua: &mut Lua, host: &Rc<RefCell<HostState>>) -> Result<(), String> {
    lua.try_enter(|ctx| {
        // tonumber(val [, base]) — polyfill for piccolo 0.3 base stdlib
        {
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let (val, base): (Value, Option<i64>) = stack.consume(ctx)?;
                let out = match val {
                    Value::Integer(i) => Value::Integer(i),
                    Value::Number(f) => Value::Number(f),
                    Value::String(s) => {
                        let txt = s.to_str().unwrap_or("").trim();
                        if let Some(b) = base {
                            if (2..=36).contains(&b) {
                                i64::from_str_radix(txt, b as u32)
                                    .map_or(Value::Nil, Value::Integer)
                            } else {
                                Value::Nil
                            }
                        } else if let Ok(i) = txt.parse::<i64>() {
                            Value::Integer(i)
                        } else if let Ok(f) = txt.parse::<f64>() {
                            Value::Number(f)
                        } else {
                            Value::Nil
                        }
                    }
                    _ => Value::Nil,
                };
                stack.replace(ctx, out);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("tonumber", cb)?;
        }

        // __antlua_tree_root()
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let root = h.borrow().tree.root as i64;
                stack.replace(ctx, root);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_tree_root", cb)?;
        }

        // __antlua_tree_source()
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let s = ctx.intern(h.borrow().tree.source.as_bytes());
                stack.replace(ctx, s);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_tree_source", cb)?;
        }

        // __antlua_tree_diagnostics()
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let val = serde_json::to_value(&h.borrow().tree.diagnostics)
                    .unwrap_or(serde_json::Value::Array(Vec::new()));
                let lv = json_to_lua(ctx, &val)?;
                stack.replace(ctx, lv);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_tree_diagnostics", cb)?;
        }

        // __antlua_grammar_describe()
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let val = serde_json::to_value(&h.borrow().spec).unwrap_or(serde_json::Value::Null);
                let lv = json_to_lua(ctx, &val)?;
                stack.replace(ctx, lv);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_grammar_describe", cb)?;
        }

        // __antlua_node_type(id)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let id: i64 = stack.consume(ctx)?;
                let mut st = h.borrow_mut();
                st.nodes_visited += 1;
                let t = st
                    .tree
                    .node(id as NodeId)
                    .map_or("", |n| n.type_name.as_str())
                    .to_string();
                stack.replace(ctx, ctx.intern(t.as_bytes()));
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_node_type", cb)?;
        }

        // __antlua_node_field_name(id)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let id: i64 = stack.consume(ctx)?;
                let st = h.borrow();
                let res = st
                    .tree
                    .node(id as NodeId)
                    .and_then(|n| n.field_name.as_deref())
                    .map(|f| ctx.intern(f.as_bytes()));
                stack.replace(ctx, res);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_node_field_name", cb)?;
        }

        // __antlua_node_text(id)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let id: i64 = stack.consume(ctx)?;
                let st = h.borrow();
                let txt = st.tree.text(id as NodeId).to_string();
                stack.replace(ctx, ctx.intern(txt.as_bytes()));
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_node_text", cb)?;
        }

        // __antlua_node_span(id)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let id: i64 = stack.consume(ctx)?;
                let st = h.borrow();
                let span = st
                    .tree
                    .node(id as NodeId)
                    .map(|n| n.span)
                    .unwrap_or_default();
                let tbl = Table::new(&ctx);
                tbl.set(ctx, "start_byte", span.start_byte as i64)?;
                tbl.set(ctx, "end_byte", span.end_byte as i64)?;
                tbl.set(ctx, "start_line", span.start_line as i64)?;
                tbl.set(ctx, "start_col", span.start_col as i64)?;
                tbl.set(ctx, "end_line", span.end_line as i64)?;
                tbl.set(ctx, "end_col", span.end_col as i64)?;
                stack.replace(ctx, tbl);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_node_span", cb)?;
        }

        // __antlua_node_parent(id)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let id: i64 = stack.consume(ctx)?;
                let st = h.borrow();
                let parent = st
                    .tree
                    .node(id as NodeId)
                    .and_then(|n| n.parent)
                    .map(i64::from);
                stack.replace(ctx, parent);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_node_parent", cb)?;
        }

        // __antlua_node_children(id)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let id: i64 = stack.consume(ctx)?;
                let st = h.borrow();
                let tbl = Table::new(&ctx);
                if let Some(node) = st.tree.node(id as NodeId) {
                    for (idx, &cid) in node.children.iter().enumerate() {
                        tbl.set(ctx, (idx + 1) as i64, i64::from(cid))?;
                    }
                }
                stack.replace(ctx, tbl);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_node_children", cb)?;
        }

        // __antlua_node_field(id, field_name)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let (id, name): (i64, piccolo::String) = stack.consume(ctx)?;
                let name_str = name.to_str().unwrap_or("");
                let st = h.borrow();
                let found = st.tree.node(id as NodeId).and_then(|n| {
                    n.children.iter().copied().find(|&cid| {
                        st.tree.node(cid).and_then(|c| c.field_name.as_deref()) == Some(name_str)
                    })
                });
                stack.replace(ctx, found.map(i64::from));
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_node_field", cb)?;
        }

        // __antlua_node_fields(id, field_name)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let (id, name): (i64, piccolo::String) = stack.consume(ctx)?;
                let name_str = name.to_str().unwrap_or("");
                let st = h.borrow();
                let tbl = Table::new(&ctx);
                if let Some(node) = st.tree.node(id as NodeId) {
                    let mut out_idx = 1i64;
                    for &cid in &node.children {
                        if st.tree.node(cid).and_then(|c| c.field_name.as_deref()) == Some(name_str)
                        {
                            tbl.set(ctx, out_idx, i64::from(cid))?;
                            out_idx += 1;
                        }
                    }
                }
                stack.replace(ctx, tbl);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_node_fields", cb)?;
        }

        // __antlua_node_trivia(id)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let id: i64 = stack.consume(ctx)?;
                let st = h.borrow();
                let val = if let Some(n) = st.tree.node(id as NodeId) {
                    serde_json::json!({
                        "leading": n.leading_trivia,
                        "trailing": n.trailing_trivia,
                    })
                } else {
                    serde_json::json!({ "leading": [], "trailing": [] })
                };
                let lv = json_to_lua(ctx, &val)?;
                stack.replace(ctx, lv);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_node_trivia", cb)?;
        }

        // __antlua_query(pattern)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, mut exec, mut stack| {
                let pattern: piccolo::String = stack.consume(ctx)?;
                let pat_str = pattern.to_str().map_err(|_| {
                    Error::from_value(
                        ctx.intern(b"query pattern must be valid UTF-8")
                            .into_value(ctx),
                    )
                })?;
                let mut st = h.borrow_mut();
                let hits = query_tree(&st.tree, pat_str).map_err(|e| {
                    Error::from_value(ctx.intern(e.to_string().as_bytes()).into_value(ctx))
                })?;
                // Charge cooperative fuel proportional to tree scan size.
                let scan_cost = (st.tree.nodes.len() as i32).clamp(1, 50_000);
                exec.fuel().consume(scan_cost);
                st.nodes_visited += st.tree.nodes.len() as u64;
                st.matches_found += hits.len() as u64;

                let out = Table::new(&ctx);
                for (i, m) in hits.iter().enumerate() {
                    let row = Table::new(&ctx);
                    row.set(ctx, "root", i64::from(m.root))?;
                    let caps = Table::new(&ctx);
                    for (k, &nid) in &m.captures {
                        caps.set(ctx, ctx.intern(k.as_bytes()), i64::from(nid))?;
                    }
                    row.set(ctx, "captures", caps)?;
                    out.set(ctx, (i + 1) as i64, row)?;
                }
                stack.replace(ctx, out);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_query", cb)?;
        }

        // __antlua_edit_replace(id, text)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let (id, text): (i64, piccolo::String) = stack.consume(ctx)?;
                let mut st = h.borrow_mut();
                if st.edits.len() >= st.budget.max_edits {
                    return Err(Error::from_value(
                        ctx.intern(b"edit budget exceeded").into_value(ctx),
                    ));
                }
                if let Some(n) = st.tree.node(id as NodeId) {
                    let span = n.span;
                    st.edits.push(EditOp::Replace {
                        start_byte: span.start_byte,
                        end_byte: span.end_byte,
                        text: text.to_str().unwrap_or("").to_string(),
                        label: None,
                    });
                }
                stack.clear();
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_edit_replace", cb)?;
        }

        // __antlua_edit_insert_before(id, text)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let (id, text): (i64, piccolo::String) = stack.consume(ctx)?;
                let mut st = h.borrow_mut();
                if st.edits.len() >= st.budget.max_edits {
                    return Err(Error::from_value(
                        ctx.intern(b"edit budget exceeded").into_value(ctx),
                    ));
                }
                if let Some(n) = st.tree.node(id as NodeId) {
                    let off = n.span.start_byte;
                    st.edits.push(EditOp::InsertBefore {
                        byte_offset: off,
                        text: text.to_str().unwrap_or("").to_string(),
                        label: None,
                    });
                }
                stack.clear();
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_edit_insert_before", cb)?;
        }

        // __antlua_edit_insert_after(id, text)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let (id, text): (i64, piccolo::String) = stack.consume(ctx)?;
                let mut st = h.borrow_mut();
                if st.edits.len() >= st.budget.max_edits {
                    return Err(Error::from_value(
                        ctx.intern(b"edit budget exceeded").into_value(ctx),
                    ));
                }
                if let Some(n) = st.tree.node(id as NodeId) {
                    let off = n.span.end_byte;
                    st.edits.push(EditOp::InsertAfter {
                        byte_offset: off,
                        text: text.to_str().unwrap_or("").to_string(),
                        label: None,
                    });
                }
                stack.clear();
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_edit_insert_after", cb)?;
        }

        // __antlua_edit_delete(id)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let id: i64 = stack.consume(ctx)?;
                let mut st = h.borrow_mut();
                if st.edits.len() >= st.budget.max_edits {
                    return Err(Error::from_value(
                        ctx.intern(b"edit budget exceeded").into_value(ctx),
                    ));
                }
                if let Some(n) = st.tree.node(id as NodeId) {
                    let span = n.span;
                    st.edits.push(EditOp::Delete {
                        start_byte: span.start_byte,
                        end_byte: span.end_byte,
                        label: None,
                    });
                }
                stack.clear();
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_edit_delete", cb)?;
        }

        // __antlua_emit(val)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let val: Value = stack.consume(ctx)?;
                let mut st = h.borrow_mut();
                if st.emitted.len() >= st.budget.max_emits {
                    return Err(Error::from_value(
                        ctx.intern(b"emit budget exceeded").into_value(ctx),
                    ));
                }
                st.emitted.push(lua_to_json(val, 0));
                stack.clear();
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_emit", cb)?;
        }

        // __antlua_log(msg)
        {
            let h = Rc::clone(host);
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let msg: piccolo::String = stack.consume(ctx)?;
                h.borrow_mut()
                    .logs
                    .push(msg.to_str().unwrap_or("").to_string());
                stack.clear();
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_log", cb)?;
        }

        // __antlua_re_match(pat, s)
        {
            let cb = Callback::from_fn(&ctx, move |ctx, mut exec, mut stack| {
                let (pat, s): (piccolo::String, piccolo::String) = stack.consume(ctx)?;
                let pat_s = pat.to_str().unwrap_or("");
                let txt = s.to_str().unwrap_or("");
                exec.fuel().consume((txt.len() as i32).clamp(1, 50_000));
                let re = Regex::new(pat_s).map_err(|e| {
                    Error::from_value(ctx.intern(e.to_string().as_bytes()).into_value(ctx))
                })?;
                if let Some(caps) = re.captures(txt) {
                    let tbl = Table::new(&ctx);
                    for i in 0..caps.len() {
                        if let Some(m) = caps.get(i) {
                            tbl.set(ctx, (i + 1) as i64, ctx.intern(m.as_str().as_bytes()))?;
                        }
                    }
                    stack.replace(ctx, tbl);
                } else {
                    stack.replace(ctx, Value::Nil);
                }
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_re_match", cb)?;
        }

        // __antlua_re_find_all(pat, s)
        {
            let cb = Callback::from_fn(&ctx, move |ctx, mut exec, mut stack| {
                let (pat, s): (piccolo::String, piccolo::String) = stack.consume(ctx)?;
                let pat_s = pat.to_str().unwrap_or("");
                let txt = s.to_str().unwrap_or("");
                exec.fuel().consume((txt.len() as i32).clamp(1, 50_000));
                let re = Regex::new(pat_s).map_err(|e| {
                    Error::from_value(ctx.intern(e.to_string().as_bytes()).into_value(ctx))
                })?;
                let tbl = Table::new(&ctx);
                for (i, m) in re.find_iter(txt).enumerate() {
                    tbl.set(ctx, (i + 1) as i64, ctx.intern(m.as_str().as_bytes()))?;
                }
                stack.replace(ctx, tbl);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_re_find_all", cb)?;
        }

        // __antlua_json_encode(val)
        {
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let val: Value = stack.consume(ctx)?;
                let jv = lua_to_json(val, 0);
                let s = serde_json::to_string(&jv).unwrap_or_else(|_| "null".to_string());
                stack.replace(ctx, ctx.intern(s.as_bytes()));
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_json_encode", cb)?;
        }

        // __antlua_json_decode(s)
        {
            let cb = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let s: piccolo::String = stack.consume(ctx)?;
                let jv: serde_json::Value = serde_json::from_str(s.to_str().unwrap_or("null"))
                    .map_err(|e| {
                        Error::from_value(ctx.intern(e.to_string().as_bytes()).into_value(ctx))
                    })?;
                let lv = json_to_lua(ctx, &jv)?;
                stack.replace(ctx, lv);
                Ok(CallbackReturn::Return)
            });
            ctx.set_global("__antlua_json_decode", cb)?;
        }

        Ok(())
    })
    .map_err(|e| e.to_string())
}

fn json_to_lua<'gc>(ctx: Context<'gc>, val: &serde_json::Value) -> Result<Value<'gc>, Error<'gc>> {
    match val {
        serde_json::Value::Null => Ok(Value::Nil),
        serde_json::Value::Bool(b) => Ok(Value::Boolean(*b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(Value::Integer(i))
            } else {
                Ok(Value::Number(n.as_f64().unwrap_or(0.0)))
            }
        }
        serde_json::Value::String(s) => Ok(Value::String(ctx.intern(s.as_bytes()))),
        serde_json::Value::Array(arr) => {
            let tbl = Table::new(&ctx);
            for (i, item) in arr.iter().enumerate() {
                tbl.set(ctx, (i + 1) as i64, json_to_lua(ctx, item)?)?;
            }
            Ok(Value::Table(tbl))
        }
        serde_json::Value::Object(map) => {
            let tbl = Table::new(&ctx);
            for (k, v) in map {
                tbl.set(ctx, ctx.intern(k.as_bytes()), json_to_lua(ctx, v)?)?;
            }
            Ok(Value::Table(tbl))
        }
    }
}

fn lua_to_json(val: Value<'_>, depth: usize) -> serde_json::Value {
    if depth > 32 {
        return serde_json::Value::String("<max-depth>".to_string());
    }
    match val {
        Value::Nil => serde_json::Value::Null,
        Value::Boolean(b) => serde_json::Value::Bool(b),
        Value::Integer(i) => serde_json::Value::Number(i.into()),
        Value::Number(f) => serde_json::Number::from_f64(f)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Value::String(s) => {
            serde_json::Value::String(String::from_utf8_lossy(s.as_bytes()).into_owned())
        }
        Value::Table(t) => {
            // Detect dense 1..=N array vs string-keyed map.
            let mut int_entries: Vec<(i64, Value)> = Vec::new();
            let mut str_entries: Vec<(String, Value)> = Vec::new();
            for (k, v) in t.iter() {
                match k {
                    Value::Integer(i) if i >= 1 => int_entries.push((i, v)),
                    Value::String(s) => {
                        str_entries.push((String::from_utf8_lossy(s.as_bytes()).into_owned(), v));
                    }
                    other => {
                        str_entries.push((format!("{other:?}"), v));
                    }
                }
            }
            if str_entries.is_empty() && !int_entries.is_empty() {
                int_entries.sort_by_key(|(i, _)| *i);
                let is_dense = int_entries
                    .iter()
                    .enumerate()
                    .all(|(idx, (k, _))| *k == (idx as i64) + 1);
                if is_dense {
                    return serde_json::Value::Array(
                        int_entries
                            .into_iter()
                            .map(|(_, v)| lua_to_json(v, depth + 1))
                            .collect(),
                    );
                }
            }
            let mut map = serde_json::Map::new();
            for (i, v) in int_entries {
                map.insert(i.to_string(), lua_to_json(v, depth + 1));
            }
            for (k, v) in str_entries {
                map.insert(k, lua_to_json(v, depth + 1));
            }
            serde_json::Value::Object(map)
        }
        _ => serde_json::Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use antlua_antlr::{builtin_examples, compile_grammar, get_builtin, parse_input};

    #[test]
    fn runs_all_builtin_lua_recipes_and_validates_reparse() {
        for ex in builtin_examples() {
            let compiled = compile_grammar(&ex.grammar, None).unwrap();
            let tree = parse_input(&compiled, &ex.sample_input, Some(&ex.start_rule));
            let report = run_lua_script(
                &compiled,
                tree,
                &ex.sample_lua,
                ExecutionBudget::default(),
                true,
                &ex.id,
            );
            assert!(
                report.error.is_none(),
                "builtin {} failed: {:?}",
                ex.id,
                report.error
            );
            assert!(
                !report.emitted.is_empty(),
                "builtin {} emitted nothing",
                ex.id
            );
            if let Some(er) = &report.edit_result {
                assert_eq!(
                    er.reparse_ok,
                    Some(true),
                    "builtin {} reparse failed: {:?}",
                    ex.id,
                    er.reparse_diagnostics
                );
            }
        }
    }

    #[test]
    fn enforces_fuel_budget_on_infinite_loop() {
        let ex = get_builtin("json").unwrap();
        let compiled = compile_grammar(&ex.grammar, None).unwrap();
        let tree = parse_input(&compiled, &ex.sample_input, Some(&ex.start_rule));
        let budget = ExecutionBudget {
            max_fuel: 20_000,
            ..ExecutionBudget::default()
        };
        let report = run_lua_script(&compiled, tree, "while true do end", budget, false, "loop");
        assert!(report
            .error
            .as_deref()
            .unwrap_or("")
            .contains("fuel budget"));
    }

    #[test]
    fn blocks_os_and_io_globals() {
        let ex = get_builtin("json").unwrap();
        let compiled = compile_grammar(&ex.grammar, None).unwrap();
        let tree = parse_input(&compiled, &ex.sample_input, Some(&ex.start_rule));
        let report = run_lua_script(
            &compiled,
            tree,
            "emit({ has_os = (os ~= nil), has_io = (io ~= nil) })",
            ExecutionBudget::default(),
            false,
            "sandbox",
        );
        assert!(report.error.is_none(), "{:?}", report.error);
        assert_eq!(
            report.emitted[0],
            serde_json::json!({ "has_os": false, "has_io": false })
        );
    }
}
