mod mcp;
mod server;

use antlua_antlr::{builtin_examples, compile_grammar, describe_grammar, get_builtin, parse_input};
use antlua_core::ExecutionBudget;
use antlua_lua::run_lua_script;
use antlua_query::query_tree;
use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "antlua",
    version,
    about = "ANTLR4 (.g4) -> Parse Tree -> Sandboxed Lua 5.4 structural analysis & rewriting engine"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Inspect an ANTLR4 .g4 grammar (rules, fields, tokens, compact BNF)
    Describe {
        /// Path to a .g4 file or a built-in grammar name (minijs, expr, json, sql, graphql)
        #[arg(short, long)]
        grammar: String,
        /// Optional separate lexer .g4 file
        #[arg(long)]
        lexer: Option<PathBuf>,
        /// Output format: json or bnf
        #[arg(long, default_value = "bnf")]
        format: String,
        /// Shorthand for --format json
        #[arg(long)]
        json: bool,
    },
    /// Parse an input file (or stdin via '-') into a lossless CST
    Parse {
        #[arg(short, long)]
        grammar: String,
        #[arg(long)]
        lexer: Option<PathBuf>,
        #[arg(short, long)]
        rule: Option<String>,
        /// Input file path (omit or '-' for stdin)
        input: Option<PathBuf>,
        /// Output format: tree, sexpr, or json
        #[arg(long, default_value = "tree")]
        format: String,
        /// Exit with code 1 if syntax errors are present
        #[arg(long)]
        strict: bool,
    },
    /// Run a Rust-side S-expression structural query over an input file
    Query {
        #[arg(short, long)]
        grammar: String,
        #[arg(short, long)]
        query: String,
        #[arg(short, long)]
        rule: Option<String>,
        input: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Execute a sandboxed Lua 5.4 script over an input file or stdin
    Run {
        #[arg(short, long)]
        grammar: String,
        #[arg(long)]
        lexer: Option<PathBuf>,
        /// Path to a .lua script file
        #[arg(short, long)]
        script: Option<PathBuf>,
        /// Inline Lua 5.4 code
        #[arg(short = 'e', long)]
        eval: Option<String>,
        #[arg(short, long)]
        rule: Option<String>,
        /// Input file path (omit or '-' for stdin)
        input: Option<PathBuf>,
        /// Apply generated edits in-place to the input file
        #[arg(long)]
        in_place: bool,
        /// Print unified diff of edits instead of JSON report
        #[arg(long)]
        diff: bool,
        /// Exit 1 if edits would change the file (CI check mode)
        #[arg(long)]
        check: bool,
        /// Re-parse patched output against the grammar to verify syntactic validity
        #[arg(long, default_value_t = true)]
        validate_reparse: bool,
        /// Max Lua instruction fuel
        #[arg(long, default_value_t = 20_000_000)]
        max_fuel: u64,
        /// Emit full JSON RunReport
        #[arg(long)]
        json: bool,
    },
    /// List built-in grammars and starter recipes
    Builtins {
        #[arg(long)]
        json: bool,
    },
    /// Launch local Axum HTTP studio server with embedded web UI
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 7895)]
        port: u16,
        #[arg(long, default_value = ".")]
        workspace: PathBuf,
    },
    /// Start stdio Model Context Protocol (MCP) server for coding agents
    Mcp {
        #[arg(long, default_value = ".")]
        workspace: PathBuf,
        #[arg(long, default_value_t = 20_000_000)]
        max_fuel: u64,
    },
}

fn load_grammar_source(spec: &str) -> Result<String> {
    if let Some(b) = get_builtin(spec) {
        return Ok(b.grammar);
    }
    let path = Path::new(spec);
    fs::read_to_string(path).with_context(|| format!("failed to read grammar '{}'", spec))
}

fn read_input(path: Option<&Path>) -> Result<(String, String)> {
    match path {
        None => {
            let mut s = String::new();
            io::stdin().read_to_string(&mut s)?;
            Ok((s, "stdin".to_string()))
        }
        Some(p) if p == Path::new("-") => {
            let mut s = String::new();
            io::stdin().read_to_string(&mut s)?;
            Ok((s, "stdin".to_string()))
        }
        Some(p) => {
            let s = fs::read_to_string(p)
                .with_context(|| format!("failed to read input '{}'", p.display()))?;
            Ok((s, p.display().to_string()))
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_writer(io::stderr)
        .init();

    let cli = Cli::parse();
    match run(cli).await {
        Ok(code) => code,
        Err(err) => {
            eprintln!("antlua error: {err:#}");
            ExitCode::from(2)
        }
    }
}

async fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Commands::Builtins { json } => {
            let items = builtin_examples();
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                for b in items {
                    println!("{:<10} {} ({})", b.id, b.title, b.grammar_name);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Describe {
            grammar,
            lexer,
            format,
            json,
        } => {
            let g_src = load_grammar_source(&grammar)?;
            let lex_src = match lexer {
                Some(p) => Some(fs::read_to_string(&p)?),
                None => None,
            };
            let compiled = compile_grammar(&g_src, lex_src.as_deref())?;
            let spec = describe_grammar(&compiled);
            if json || format == "json" {
                println!("{}", serde_json::to_string_pretty(&spec)?);
            } else {
                print!("{}", spec.compact_bnf);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Parse {
            grammar,
            lexer,
            rule,
            input,
            format,
            strict,
        } => {
            let g_src = load_grammar_source(&grammar)?;
            let lex_src = match lexer {
                Some(p) => Some(fs::read_to_string(&p)?),
                None => None,
            };
            let compiled = compile_grammar(&g_src, lex_src.as_deref())?;
            let (src, _) = read_input(input.as_deref())?;
            let tree = parse_input(&compiled, &src, rule.as_deref());
            match format.as_str() {
                "json" => println!("{}", serde_json::to_string_pretty(&tree)?),
                "sexpr" => println!("{}", tree.to_sexpr()),
                _ => print!("{}", tree.to_indented_tree(None)),
            }
            if strict && !tree.is_valid() {
                return Ok(ExitCode::from(1));
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Query {
            grammar,
            query,
            rule,
            input,
            json,
        } => {
            let g_src = load_grammar_source(&grammar)?;
            let compiled = compile_grammar(&g_src, None)?;
            let (src, _) = read_input(input.as_deref())?;
            let tree = parse_input(&compiled, &src, rule.as_deref());
            let matches = query_tree(&tree, &query)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&matches)?);
            } else {
                for m in &matches {
                    let span = tree.node(m.root).map(|n| n.span).unwrap_or_default();
                    println!(
                        "{}:{}: {}",
                        span.start_line,
                        span.start_col,
                        tree.text(m.root)
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Run {
            grammar,
            lexer,
            script,
            eval,
            rule,
            input,
            in_place,
            diff,
            check,
            validate_reparse,
            max_fuel,
            json,
        } => {
            let g_src = load_grammar_source(&grammar)?;
            let lex_src = match lexer {
                Some(p) => Some(fs::read_to_string(&p)?),
                None => None,
            };
            let lua_src = match (script, eval) {
                (Some(p), _) => fs::read_to_string(&p)
                    .with_context(|| format!("failed to read script '{}'", p.display()))?,
                (None, Some(code)) => code,
                (None, None) => bail!("provide either --script <file> or --eval <lua>"),
            };
            let compiled = compile_grammar(&g_src, lex_src.as_deref())?;
            let (src, label) = read_input(input.as_deref())?;
            let tree = parse_input(&compiled, &src, rule.as_deref());
            let budget = ExecutionBudget {
                max_fuel,
                ..ExecutionBudget::default()
            };
            let report =
                run_lua_script(&compiled, tree, &lua_src, budget, validate_reparse, &label);

            for line in &report.logs {
                eprintln!("[lua] {line}");
            }

            if let Some(err) = &report.error {
                if json {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    eprintln!("antlua script error: {err}");
                }
                return Ok(ExitCode::from(1));
            }

            if let Some(er) = &report.edit_result {
                if er.reparse_ok == Some(false) {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&report)?);
                    } else {
                        eprintln!("re-parse validation failed: {:?}", er.reparse_diagnostics);
                    }
                    return Ok(ExitCode::from(1));
                }
                if in_place && er.changed {
                    if let Some(p) = input.as_deref() {
                        if p != Path::new("-") {
                            fs::write(p, &er.patched)?;
                        }
                    }
                }
            }

            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if diff {
                if let Some(er) = &report.edit_result {
                    print!("{}", er.diff);
                }
            } else {
                for item in &report.emitted {
                    println!("{}", serde_json::to_string(item)?);
                }
            }

            if check && report.edit_result.as_ref().is_some_and(|e| e.changed) {
                return Ok(ExitCode::from(1));
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Serve {
            host,
            port,
            workspace,
        } => {
            server::run_server(host, port, workspace).await?;
            Ok(ExitCode::SUCCESS)
        }
        Commands::Mcp {
            workspace,
            max_fuel,
        } => {
            mcp::run_mcp_stdio(&workspace, max_fuel)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
