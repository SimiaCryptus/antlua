use antlua_antlr::{
    ast::CompiledGrammar, builtin_examples, compile_grammar, describe_grammar, parse_input,
};
use antlua_core::ExecutionBudget;
use antlua_lua::run_lua_script;
use antlua_query::query_tree;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::alloc::{alloc, dealloc, Layout};
use std::cell::RefCell;

const MAX_GRAMMAR_CACHE: usize = 16;

#[cfg(target_arch = "wasm32")]
fn fill_deterministic_random(buf: &mut [u8]) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STATE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    for chunk in buf.chunks_mut(8) {
        let mut z = STATE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let bytes = z.to_le_bytes();
        chunk.copy_from_slice(&bytes[..chunk.len()]);
    }
}

#[cfg(target_arch = "wasm32")]
fn antlua_custom_getrandom(buf: &mut [u8]) -> Result<(), getrandom::Error> {
    fill_deterministic_random(buf);
    Ok(())
}

#[cfg(target_arch = "wasm32")]
getrandom::register_custom_getrandom!(antlua_custom_getrandom);

#[cfg(target_arch = "wasm32")]
#[no_mangle]
unsafe extern "Rust" fn __getrandom_v03_custom(
    dest: *mut u8,
    len: usize,
) -> Result<(), getrandom_04::Error> {
    let slice = std::slice::from_raw_parts_mut(dest, len);
    fill_deterministic_random(slice);
    Ok(())
}

thread_local! {
    static RESULT_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ERROR_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static GRAMMAR_CACHE: RefCell<Vec<(String, CompiledGrammar)>> = const { RefCell::new(Vec::new()) };
}

fn set_result(bytes: Vec<u8>) {
    RESULT_BUF.with(|b| *b.borrow_mut() = bytes);
    ERROR_BUF.with(|b| b.borrow_mut().clear());
}

fn set_error(msg: impl Into<String>) -> i32 {
    RESULT_BUF.with(|b| b.borrow_mut().clear());
    ERROR_BUF.with(|b| *b.borrow_mut() = msg.into().into_bytes());
    1
}

fn read_input_str(ptr: *const u8, len: usize) -> Result<String, String> {
    if len == 0 {
        return Ok(String::new());
    }
    if ptr.is_null() {
        return Err("null input pointer".to_string());
    }
    // SAFETY: caller allocated `len` valid bytes via `antlua_wasm_alloc`.
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(slice)
        .map(ToString::to_string)
        .map_err(|e| format!("invalid UTF-8 input: {e}"))
}

fn get_or_compile(grammar: &str, lexer_grammar: Option<&str>) -> Result<CompiledGrammar, String> {
    let mut hasher = Sha256::new();
    hasher.update(grammar.as_bytes());
    hasher.update(b"\0");
    if let Some(lex) = lexer_grammar {
        hasher.update(lex.as_bytes());
    }
    let key = hex::encode(hasher.finalize());

    let cached = GRAMMAR_CACHE.with(|cache| {
        let c = cache.borrow();
        c.iter().find(|(k, _)| k == &key).map(|(_, g)| g.clone())
    });
    if let Some(g) = cached {
        return Ok(g);
    }

    let compiled = compile_grammar(grammar, lexer_grammar).map_err(|e| e.to_string())?;
    GRAMMAR_CACHE.with(|cache| {
        let mut c = cache.borrow_mut();
        if c.len() >= MAX_GRAMMAR_CACHE {
            c.remove(0);
        }
        c.push((key, compiled.clone()));
    });
    Ok(compiled)
}

#[no_mangle]
pub extern "C" fn antlua_wasm_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return std::ptr::dangling_mut();
    }
    let Ok(layout) = Layout::from_size_align(len, 1) else {
        return std::ptr::null_mut();
    };
    // SAFETY: len > 0 and alignment is 1.
    unsafe { alloc(layout) }
}

/// # Safety
/// `ptr` must have been returned by `antlua_wasm_alloc(len)` and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn antlua_wasm_dealloc(ptr: *mut u8, len: usize) {
    if len == 0 || ptr.is_null() {
        return;
    }
    let layout = Layout::from_size_align_unchecked(len, 1);
    dealloc(ptr, layout);
}

#[no_mangle]
pub extern "C" fn antlua_wasm_result_ptr() -> *const u8 {
    RESULT_BUF.with(|b| b.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn antlua_wasm_result_len() -> usize {
    RESULT_BUF.with(|b| b.borrow().len())
}

#[no_mangle]
pub extern "C" fn antlua_wasm_error_ptr() -> *const u8 {
    ERROR_BUF.with(|b| b.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn antlua_wasm_error_len() -> usize {
    ERROR_BUF.with(|b| b.borrow().len())
}

#[derive(Deserialize)]
struct DescribeRequest {
    grammar: String,
    #[serde(default)]
    lexer_grammar: Option<String>,
}

#[no_mangle]
pub extern "C" fn antlua_describe_grammar(ptr: *const u8, len: usize) -> i32 {
    let raw = match read_input_str(ptr, len) {
        Ok(s) => s,
        Err(e) => return set_error(e),
    };
    let req: DescribeRequest = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => return set_error(format!("invalid describe request JSON: {e}")),
    };
    let compiled = match get_or_compile(&req.grammar, req.lexer_grammar.as_deref()) {
        Ok(g) => g,
        Err(e) => return set_error(e),
    };
    let spec = describe_grammar(&compiled);
    match serde_json::to_vec(&spec) {
        Ok(bytes) => {
            set_result(bytes);
            0
        }
        Err(e) => set_error(e.to_string()),
    }
}

#[derive(Deserialize)]
struct ParseRequest {
    grammar: String,
    #[serde(default)]
    lexer_grammar: Option<String>,
    input: String,
    #[serde(default)]
    start_rule: Option<String>,
}

#[no_mangle]
pub extern "C" fn antlua_parse(ptr: *const u8, len: usize) -> i32 {
    let raw = match read_input_str(ptr, len) {
        Ok(s) => s,
        Err(e) => return set_error(e),
    };
    let req: ParseRequest = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => return set_error(format!("invalid parse request JSON: {e}")),
    };
    let compiled = match get_or_compile(&req.grammar, req.lexer_grammar.as_deref()) {
        Ok(g) => g,
        Err(e) => return set_error(e),
    };
    let tree = parse_input(&compiled, &req.input, req.start_rule.as_deref());
    match serde_json::to_vec(&tree) {
        Ok(bytes) => {
            set_result(bytes);
            0
        }
        Err(e) => set_error(e.to_string()),
    }
}

#[derive(Deserialize)]
struct QueryRequest {
    grammar: String,
    #[serde(default)]
    lexer_grammar: Option<String>,
    input: String,
    query: String,
    #[serde(default)]
    start_rule: Option<String>,
}

#[no_mangle]
pub extern "C" fn antlua_query(ptr: *const u8, len: usize) -> i32 {
    let raw = match read_input_str(ptr, len) {
        Ok(s) => s,
        Err(e) => return set_error(e),
    };
    let req: QueryRequest = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => return set_error(format!("invalid query request JSON: {e}")),
    };
    let compiled = match get_or_compile(&req.grammar, req.lexer_grammar.as_deref()) {
        Ok(g) => g,
        Err(e) => return set_error(e),
    };
    let tree = parse_input(&compiled, &req.input, req.start_rule.as_deref());
    let matches = match query_tree(&tree, &req.query) {
        Ok(m) => m,
        Err(e) => return set_error(e.to_string()),
    };
    let payload = serde_json::json!({
        "matches": matches,
        "diagnostics": tree.diagnostics,
    });
    match serde_json::to_vec(&payload) {
        Ok(bytes) => {
            set_result(bytes);
            0
        }
        Err(e) => set_error(e.to_string()),
    }
}

#[derive(Deserialize)]
struct RunRequest {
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

#[no_mangle]
pub extern "C" fn antlua_run(ptr: *const u8, len: usize) -> i32 {
    let raw = match read_input_str(ptr, len) {
        Ok(s) => s,
        Err(e) => return set_error(e),
    };
    let req: RunRequest = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => return set_error(format!("invalid run request JSON: {e}")),
    };
    let compiled = match get_or_compile(&req.grammar, req.lexer_grammar.as_deref()) {
        Ok(g) => g,
        Err(e) => return set_error(e),
    };
    let tree = parse_input(&compiled, &req.input, req.start_rule.as_deref());
    let budget = req.budget.unwrap_or_default();
    let label = req.file_label.as_deref().unwrap_or("input");
    let report = run_lua_script(
        &compiled,
        tree,
        &req.lua,
        budget,
        req.validate_reparse,
        label,
    );
    match serde_json::to_vec(&report) {
        Ok(bytes) => {
            set_result(bytes);
            0
        }
        Err(e) => set_error(e.to_string()),
    }
}

#[no_mangle]
pub extern "C" fn antlua_list_builtins() -> i32 {
    let items = builtin_examples();
    match serde_json::to_vec(&items) {
        Ok(bytes) => {
            set_result(bytes);
            0
        }
        Err(e) => set_error(e.to_string()),
    }
}
