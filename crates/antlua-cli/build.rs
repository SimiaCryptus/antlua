use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=ANTLUA_DIST_DIR");
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist_dir = env::var("ANTLUA_DIST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest_dir.join("../../dist-server"));

    println!("cargo:rerun-if-changed={}", dist_dir.display());

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let out_file = out_dir.join("antlua_assets.rs");

    let mut files = Vec::new();
    if dist_dir.is_dir() {
        collect_files(&dist_dir, &dist_dir, &mut files);
        files.sort_by(|a, b| a.0.cmp(&b.0));
    }

    let available = files.iter().any(|(rel, _)| rel == "/index.html");
    let mut code = String::new();
    code.push_str(&format!(
        "pub const EMBEDDED_UI_AVAILABLE: bool = {available};\n\n"
    ));
    code.push_str(
        "pub fn lookup_embedded_asset(path: &str) -> Option<(&'static str, &'static [u8])> {\n",
    );
    if files.is_empty() {
        code.push_str("    let _ = path;\n    None\n}\n");
    } else {
        code.push_str("    match path {\n");
        for (rel, abs) in &files {
            println!("cargo:rerun-if-changed={}", abs.display());
            let mime = mime_for(abs);
            let abs_str = abs
                .to_string_lossy()
                .replace('\\', "\\\\")
                .replace('"', "\\\"");
            code.push_str(&format!(
                "        {rel:?} => Some(({mime:?}, include_bytes!(\"{abs_str}\"))),\n"
            ));
        }
        code.push_str("        _ => None,\n    }\n}\n");
    }
    fs::write(&out_file, code).expect("failed to write antlua_assets.rs");
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect_files(root, &path, out);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                let web_path = format!("/{}", rel.to_string_lossy().replace('\\', "/"));
                out.push((web_path, path));
            }
        }
    }
}

fn mime_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "sh" => "text/x-shellscript; charset=utf-8",
        _ => "application/octet-stream",
    }
}
