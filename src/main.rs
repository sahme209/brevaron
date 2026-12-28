//! Brevaron — lossless, error-safe output compression for AI coding agents.

mod config;
mod engine;
mod filters;
mod gain;
mod hook;
mod init;
mod permissions;
mod pipe;
mod shell;
mod store;
mod tokens;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use config::Config;
use filters::Registry;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "brevaron", version, about = "Lossless, error-safe output compression for AI coding agents")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Shorten a command's output: `some-command 2>&1 | brevaron pipe <filter>`
    Pipe {
        /// Filter name (see `brevaron filters`); unknown names use `generic`
        filter: String,
    },
    /// Print a stored full output (the id is in every distilled footer)
    Show {
        id: String,
        /// Only lines A-B (1-based, inclusive), e.g. 120-180
        #[arg(long)]
        lines: Option<String>,
        /// Only lines matching this regex, with line numbers
        #[arg(long)]
        grep: Option<String>,
        #[arg(long)]
        head: Option<usize>,
        #[arg(long)]
        tail: Option<usize>,
    },
    /// Agent hook entry point (reads the hook event JSON on stdin)
    Hook {
        #[arg(value_parser = hook::AGENTS)]
        agent: String,
    },
    /// Show what the hook would turn a command into
    Rewrite {
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Shorten saved output from a file, as if a command had printed it
    Try {
        /// File with the raw output
        #[arg(long, short)]
        input: PathBuf,
        /// Exit code to simulate (left out: not known, as in the hook)
        #[arg(long)]
        exit: Option<i32>,
        #[arg(long)]
        filter: Option<String>,
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Measure every fixture in a directory (first line `$ <command>`)
    Bench {
        dir: PathBuf,
        /// Also score another tool's outputs: DIR/<fixture>.txt, same token
        /// estimator and the same error-line check
        #[arg(long)]
        compare: Option<PathBuf>,
        /// Label for the compared tool's columns
        #[arg(long, default_value = "other")]
        label: String,
    },
    /// Token savings in the terminal
    Gain {
        /// Only the last N days (0 = all time)
        #[arg(long, default_value_t = 30)]
        days: u64,
    },
    /// Write a self-contained HTML savings report
    Report {
        #[arg(long, default_value_t = 30)]
        days: u64,
        #[arg(long, short, default_value = "brevaron-report.html")]
        out: String,
    },
    /// List filters, or validate a filter file with --check
    Filters {
        #[arg(long)]
        check: Option<PathBuf>,
    },
    /// Install the hook for Claude Code. For other agents only --uninstall works in this version
    Init {
        #[arg(value_parser = hook::AGENTS)]
        agent: String,
        /// Remove the hook instead
        #[arg(long)]
        uninstall: bool,
        /// Install even if another command-rewriting hook is present
        #[arg(long)]
        force: bool,
        /// Only add the two permission rules (the Claude Code plugin brings the hook)
        #[arg(long, conflicts_with = "uninstall")]
        rules_only: bool,
        /// Only print the settings snippet
        #[arg(long)]
        print: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    let code = match dispatch(cli.cmd) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("brevaron: {e:#}");
            1
        }
    };
    std::process::exit(code);
}

fn dispatch(cmd: Cmd) -> Result<i32> {
    let cfg = Config::load();
    match cmd {
        Cmd::Pipe { filter } => {
            let reg = Registry::load(&cfg);
            Ok(pipe::pipe(&reg, &cfg, &filter))
        }
        Cmd::Hook { agent } => {
            let reg = Registry::load(&cfg);
            Ok(hook::run(&agent, &reg))
        }
        Cmd::Rewrite { command } => {
            let reg = Registry::load(&cfg);
            let cmd = command.join(" ");
            let Some(new) = hook::rewrite(&reg, &cmd) else {
                println!("{cmd}");
                eprintln!("(unchanged: no filter applies, or the command is piped/redirected/compound)");
                return Ok(1);
            };
            if permissions::sandbox_may_exclude(&cmd, &std::env::current_dir().unwrap_or_default()) {
                println!("{cmd}");
                eprintln!("(unchanged: your sandbox settings let this command run outside the sandbox)");
                return Ok(1);
            }
            println!("{new}");
            if !permissions::helper_rules_present() {
                eprintln!(
                    "(not active yet: Claude Code's settings miss the two rules Brevaron needs. Run: brevaron init claude, \
                     or with the plugin: brevaron init claude --rules-only)"
                );
                return Ok(1);
            }
            if !hook::on_path_as_called() {
                eprintln!("(not active: another `{0}`, or none, comes first on your PATH)", config::called_as());
                return Ok(1);
            }
            Ok(0)
        }
        Cmd::Show { id, lines, grep, head, tail } => show(&id, lines, grep, head, tail),
        Cmd::Try { input, exit, filter, command } => {
            let reg = Registry::load(&cfg);
            let cmd = command.join(" ");
            let raw = std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
            let spec = pick(&reg, &cmd, filter.as_deref())?;
            let d = pipe::distill(&cfg, spec, &raw, exit, false)?;
            print!("{}", d.text);
            eprintln!(
                "filter {} · ~{} → ~{} tokens · {} → {} lines",
                spec.name, d.raw_tokens, d.out_tokens, d.raw_lines, d.out_lines
            );
            Ok(0)
        }
        Cmd::Bench { dir, compare, label } => bench(&cfg, &dir, compare.as_deref(), &label),
        Cmd::Gain { days } => gain::gain(days).map(|_| 0),
        Cmd::Report { days, out } => gain::report(days, &out).map(|_| 0),
        Cmd::Filters { check } => {
            if let Some(path) = check {
                let names = filters::check_file(&path)?;
                println!("OK: {} filter(s): {}", names.len(), names.join(", "));
                return Ok(0);
            }
            let reg = Registry::load(&cfg);
            for f in &reg.filters {
                println!("{:<14} {:<20} {}", f.name, f.source, f.description);
                if !f.commands.is_empty() {
                    println!("{:<14} {:<20} ↳ {}", "", "", f.commands.join(", "));
                }
            }
            let problems = reg.validate();
            for p in &problems {
                eprintln!("warning: {p}");
            }
            Ok(if problems.is_empty() { 0 } else { 1 })
        }
        Cmd::Init { agent, uninstall, force, rules_only, print } => {
            if print {
                println!("{}", init::snippet(&agent)?);
                return Ok(0);
            }
            init::install(&agent, uninstall, force, rules_only).map(|_| 0)
        }
    }
}

fn pick<'a>(reg: &'a Registry, cmd: &str, filter: Option<&str>) -> Result<&'a filters::FilterSpec> {
    let spec = match filter {
        Some(n) => reg.get(n).with_context(|| format!("no filter named {n:?}"))?,
        None => shell::analyze(cmd)
            .and_then(|a| reg.find(&a))
            .or_else(|| reg.get("generic"))
            .context("no filter matches")?,
    };
    Ok(spec)
}

fn show(id: &str, lines: Option<String>, grep: Option<String>, head: Option<usize>, tail: Option<usize>) -> Result<i32> {
    let text = store::load(id)?;
    let clean = engine::normalize(&text);
    let n = clean.len();
    let numbered = lines.is_some() || grep.is_some();
    let (mut a, mut b) = (1usize, n);
    if let Some(spec) = lines {
        let (x, y) = spec.split_once('-').unwrap_or((spec.as_str(), spec.as_str()));
        a = x.trim().parse().context("--lines expects A-B")?;
        b = y.trim().parse().context("--lines expects A-B")?;
        if a == 0 || b < a {
            bail!("--lines expects A-B with 1 <= A <= B");
        }
    }
    if let Some(h) = head {
        b = b.min(a + h - 1);
    }
    if let Some(t) = tail {
        a = a.max(b.saturating_sub(t) + 1);
    }
    let re = grep.map(|g| regex::Regex::new(&g)).transpose().context("bad --grep regex")?;
    for (i, line) in clean.iter().enumerate().skip(a - 1).take(b.saturating_sub(a - 1).min(n)) {
        if i + 1 > b {
            break;
        }
        if re.as_ref().is_some_and(|r| !r.is_match(line)) {
            continue;
        }
        if numbered {
            println!("{:>6}  {line}", i + 1);
        } else {
            println!("{line}");
        }
    }
    Ok(0)
}

fn bench(cfg: &Config, dir: &PathBuf, compare: Option<&std::path::Path>, label: &str) -> Result<i32> {
    let reg = Registry::load(cfg);
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    paths.sort();
    let keeps = |out: &str, protected: &[String]| {
        protected
            .iter()
            .filter(|l| {
                let key: String = l.trim().chars().take(60).collect();
                out.contains(&key)
            })
            .count()
    };
    if compare.is_some() {
        println!("| Fixture | Command | Tokens before | Brevaron | {label} | Error lines kept: Brevaron | {label} |");
        println!("|---|---|---:|---:|---:|---:|---:|");
    } else {
        println!("| Fixture | Command | Filter | Tokens before | Tokens after | Saved | Error lines kept |");
        println!("|---|---|---|---:|---:|---:|---:|");
    }
    let (mut tr, mut to, mut lost) = (0usize, 0usize, 0usize);
    let (mut c_raw, mut c_ours, mut c_theirs, mut c_ours_kept, mut c_theirs_kept, mut prot_all) = (0, 0, 0, 0, 0, 0);
    for p in &paths {
        let text = std::fs::read_to_string(p)?;
        let mut body = text.as_str();
        let mut cmd = String::new();
        if let Some(rest) = body.strip_prefix("$ ") {
            let (c, r) = rest.split_once('\n').unwrap_or((rest, ""));
            cmd = c.trim().to_string();
            body = r;
        }
        if let Some(rest) = body.strip_prefix("# exit: ") {
            body = rest.split_once('\n').map_or("", |(_, r)| r);
        }
        let spec = pick(&reg, &cmd, None)?;
        // The exit code isn't used: the hook can't know it either.
        let d = pipe::distill(cfg, spec, body.as_bytes(), None, false)?;
        let compiled = engine::Compiled::new(spec)?;
        let protected = compiled.protected_lines(body);
        let kept = keeps(&d.text, &protected);
        lost += protected.len() - kept;
        tr += d.raw_tokens;
        to += d.out_tokens;
        let pct = |n: usize| 100.0 - n as f64 * 100.0 / d.raw_tokens.max(1) as f64;
        let stem = p.file_stem().unwrap().to_string_lossy();
        if let Some(cdir) = compare {
            let Ok(theirs) = std::fs::read_to_string(cdir.join(format!("{stem}.txt"))) else { continue };
            let t_tokens = tokens::estimate(&theirs);
            // Judge kept lines on the text the agent reads, without colour codes.
            let t_kept = keeps(&engine::normalize(&theirs).join("\n"), &protected);
            c_raw += d.raw_tokens;
            c_ours += d.out_tokens;
            c_theirs += t_tokens;
            c_ours_kept += kept;
            c_theirs_kept += t_kept;
            prot_all += protected.len();
            let errs = |k: usize| if protected.is_empty() { "–".to_string() } else { format!("{k}/{}", protected.len()) };
            println!(
                "| {stem} | `{cmd}` | {} | {} ({:.0}%) | {} ({:.0}%) | {} | {} |",
                d.raw_tokens,
                d.out_tokens,
                pct(d.out_tokens),
                t_tokens,
                pct(t_tokens),
                errs(kept),
                errs(t_kept)
            );
        } else {
            println!(
                "| {stem} | `{cmd}` | {} | {} | {} | {:.0}% | {}/{} |",
                spec.name,
                d.raw_tokens,
                d.out_tokens,
                pct(d.out_tokens),
                kept,
                protected.len()
            );
        }
    }
    if compare.is_some() {
        let pct = |n: usize| 100.0 - n as f64 * 100.0 / c_raw.max(1) as f64;
        println!(
            "| **Total** | | **{c_raw}** | **{c_ours} ({:.0}%)** | **{c_theirs} ({:.0}%)** | **{}/{prot_all}** | **{c_theirs_kept}/{prot_all}** |",
            pct(c_ours),
            pct(c_theirs),
            c_ours_kept
        );
    } else {
        println!(
            "| **Total** | | | **{tr}** | **{to}** | **{:.0}%** | |",
            100.0 - to as f64 * 100.0 / tr.max(1) as f64
        );
    }
    Ok(if lost == 0 { 0 } else { 2 })
}
