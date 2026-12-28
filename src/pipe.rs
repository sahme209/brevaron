//! `brevaron pipe`: read a command's output, print the distilled version, keep
//! the original. Brevaron never runs a command itself: the agent's own shell
//! does, so the agent's permission rules always see the real command.

use crate::config::{called_as, Config};
use crate::engine::{render, Compiled};
use crate::filters::{FilterSpec, Registry};
use crate::store::{self, Record};
use crate::tokens::estimate;
use anyhow::Result;
use std::io::{Read, Write};
use std::time::Instant;

/// Outputs larger than this are stored and filtered only up to this size.
const MAX_CAPTURE: usize = 64 * 1024 * 1024;

pub struct Distilled {
    pub text: String,
    pub raw_tokens: usize,
    pub out_tokens: usize,
    pub raw_lines: usize,
    pub out_lines: usize,
    pub id: Option<String>,
    /// False when Brevaron decided to pass the raw output through.
    pub changed: bool,
}

/// Shorten `raw` with `spec`. When `save` is set and the result is worth it,
/// the raw output is stored so the agent can recall it.
pub fn distill(cfg: &Config, spec: &FilterSpec, raw_bytes: &[u8], exit: Option<i32>, save: bool) -> Result<Distilled> {
    let raw = String::from_utf8_lossy(raw_bytes);
    let raw_tokens = estimate(&raw);
    let raw_lines = raw.lines().count();
    let passthrough = |raw_tokens| Distilled {
        text: raw.to_string(),
        raw_tokens,
        out_tokens: raw_tokens,
        raw_lines,
        out_lines: raw_lines,
        id: None,
        changed: false,
    };
    if raw_tokens < cfg.min_tokens {
        return Ok(passthrough(raw_tokens));
    }
    let compiled = Compiled::new(spec)?;
    let lines = compiled.apply(cfg, &raw, exit);
    let preview = render(&lines, Some("000000"));
    let out_tokens = estimate(&preview);
    // Not worth a footer and a stored file for a small gain.
    if out_tokens * 10 >= raw_tokens * 9 {
        return Ok(passthrough(raw_tokens));
    }
    let id = if save && cfg.store { store::save(raw_bytes).ok() } else { None };
    let mut text = render(&lines, id.as_deref());
    let pct = 100 - (out_tokens * 100 / raw_tokens.max(1));
    match &id {
        Some(id) => text.push_str(&format!(
            "[brevaron: -{pct}% of ~{raw_tokens} tokens · full output: {} show {id}]\n",
            called_as()
        )),
        None => text.push_str(&format!("[brevaron: -{pct}% of ~{raw_tokens} tokens]\n")),
    }
    Ok(Distilled { out_lines: lines.len(), text, raw_tokens, out_tokens, raw_lines, id, changed: true })
}

/// Shorten whatever arrives on stdin with the named filter. Always reads to
/// the end, so the command before the pipe is never cut off, and always
/// returns 0: with `set -o pipefail` the command's own exit code is the one
/// the agent sees. Any problem means "print the output as it came".
pub fn pipe(reg: &Registry, cfg: &Config, filter: &str) -> i32 {
    let mut raw = Vec::new();
    let mut truncated = false;
    let mut stdin = std::io::stdin().lock();
    let mut buf = [0u8; 64 * 1024];
    let mut stdout = std::io::stdout().lock();
    loop {
        match stdin.read(&mut buf) {
            Ok(0) => break,
            Ok(n) if truncated => {
                let _ = stdout.write_all(&buf[..n]);
            }
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > MAX_CAPTURE {
                    // Too big to hold: stop filtering and pass everything on.
                    truncated = true;
                    let _ = stdout.write_all(&raw);
                    raw = Vec::new();
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if truncated {
        let _ = stdout.flush();
        return 0;
    }

    let t = Instant::now();
    let spec = reg.get(filter).or_else(|| reg.get("generic"));
    // A bug in a filter must never cost the user their output: catch panics
    // and fall back to the raw bytes.
    let result = spec.map(|s| {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| distill(cfg, s, &raw, None, true)))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("internal error")));
        (s, r)
    });
    match result {
        // Untouched output goes out byte for byte, also when it isn't UTF-8.
        Some((s, Ok(d))) => {
            let _ = stdout.write_all(if d.changed { d.text.as_bytes() } else { &raw });
            let _ = stdout.flush();
            if d.changed {
                store::maybe_prune(cfg);
            }
            if raw.is_empty() {
                return 0;
            }
            let _ = store::append(&Record {
                ts: store::now(),
                id: d.id,
                filter: s.name.clone(),
                project: store::project_name(),
                cmd: s.name.clone(),
                exit: None,
                raw_tokens: d.raw_tokens,
                out_tokens: d.out_tokens,
                raw_lines: d.raw_lines,
                out_lines: d.out_lines,
                overhead_us: t.elapsed().as_micros() as u64,
                cmd_ms: 0,
            });
        }
        other => {
            let _ = stdout.write_all(&raw);
            let _ = stdout.flush();
            if let Some((s, Err(e))) = other {
                eprintln!("brevaron: filter `{}` failed ({e:#}); showing raw output", s.name);
            }
        }
    }
    0
}
