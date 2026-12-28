//! Agent hooks. A hook only adds a filter behind a command:
//!
//! ```text
//! cargo test   ->   set -o pipefail; cargo test 2>&1 | brevaron pipe cargo-test
//! ```
//!
//! The command itself stays in the line word for word, unquoted and
//! unwrapped, and the agent's own shell runs it. So the agent checks the real
//! command against the person's rules, wherever those rules come from. The
//! hook never sends a decision: it can't approve, refuse or ask.
//!
//! Only Claude Code gets the rewrite. The other agents' ways of checking a
//! piped command haven't been proven yet, so for them the hook answers "no
//! change" (an older version of Brevaron may have installed it there).

use crate::config::{called_as, switched_on};
use crate::filters::Registry;
use crate::permissions::{helper_rules_present, sandbox_may_exclude};
use crate::shell::analyze;
use serde_json::{json, Value};
use std::io::Read;

pub const AGENTS: [&str; 9] = [
    "claude", "codex", "copilot", "cursor", "gemini", "droid", "trae", "vibe", "antigravity",
];

const PREFIX: &str = "set -o pipefail; ";

/// What Brevaron turns `cmd` into, if any filter applies.
pub fn rewrite(reg: &Registry, cmd: &str) -> Option<String> {
    if switched_on("DISABLE") {
        return None;
    }
    let a = analyze(cmd)?;
    // A rule can name a whole joined line, such as `Bash(cd app && git push*)`.
    // It stops matching once anything is added to that line, so leave it alone.
    if a.chained {
        return None;
    }
    let filter = &reg.find(&a)?.name;
    // The name becomes part of a shell line.
    if filter.is_empty() || !filter.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || filter.starts_with('-') {
        return None;
    }
    // A shell function (nvm, conda) may have to change the shell it runs in,
    // which a pipe would prevent. Only touch programs that exist on disk.
    if !is_executable_program(&a.words[0]) {
        return None;
    }
    Some(format!("{PREFIX}{} 2>&1 | {} pipe {filter}", cmd.trim(), called_as()))
}

fn is_executable_program(prog: &str) -> bool {
    use std::path::Path;
    let runnable = |p: &Path| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        {
            p.is_file()
        }
    };
    if prog.contains('/') {
        return runnable(Path::new(prog));
    }
    std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|d| runnable(&d.join(prog))))
}

/// Is `brevaron` (or `distill`, when called that) on PATH this very program? The rewritten line calls it by name.
pub fn on_path_as_called() -> bool {
    let Some(exe) = std::env::current_exe().ok().and_then(|e| std::fs::canonicalize(e).ok()) else { return false };
    std::env::var_os("PATH").is_some_and(|p| {
        // The first one on PATH is the one a shell would run.
        std::env::split_paths(&p)
            .map(|d| d.join(called_as()))
            .find(|c| c.is_file())
            .and_then(|c| std::fs::canonicalize(c).ok())
            .is_some_and(|c| c == exe)
    })
}

/// Hook entry point: event JSON on stdin, reply JSON (or nothing) on stdout.
/// Any problem means "do nothing": a hook must never break the agent.
pub fn run(agent: &str, reg: &Registry) -> i32 {
    let mut input = String::new();
    // Hook payloads are small; refuse to buffer anything absurd.
    if std::io::stdin().take(4 * 1024 * 1024).read_to_string(&mut input).is_err() {
        return 0;
    }
    let input = input.trim_start_matches('\u{feff}').trim();
    match agent {
        "claude" => {
            let reply = serde_json::from_str::<Value>(input).ok().and_then(|ev| {
                // In bypass mode nothing asks, so the helper rules aren't needed.
                let bypass = ev.get("permission_mode").and_then(Value::as_str) == Some("bypassPermissions");
                if !on_path_as_called() || !(bypass || helper_rules_present()) {
                    return None;
                }
                let cwd = ev.get("cwd").and_then(Value::as_str).unwrap_or(".");
                respond(&ev, &|c| rewrite(reg, c).filter(|_| !sandbox_may_exclude(c, std::path::Path::new(cwd))))
            });
            if let Some(v) = reply {
                println!("{v}");
            }
        }
        // Cursor expects a JSON object even when nothing changes.
        "cursor" => println!("{{}}"),
        // Everyone else gets no reply at all. Brevaron never sends a decision, not
        // even an "allow" that an agent might read as an approval.
        _ => {}
    }
    0
}

/// Claude Code's reply for one event, or `None` to pass.
pub fn respond(ev: &Value, rw: &dyn Fn(&str) -> Option<String>) -> Option<Value> {
    if ev.get("tool_name").and_then(Value::as_str) != Some("Bash") {
        return None;
    }
    let mut input = ev.get("tool_input")?.as_object()?.clone();
    // A background command's output is read while it runs; Brevaron would hold
    // it back until the end.
    if input.get("run_in_background").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let new = rw(input.get("command")?.as_str()?)?;
    input.insert("command".into(), Value::String(new));
    Some(json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "updatedInput": input } }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn claude_keeps_other_fields_and_never_decides() {
        let rw = |c: &str| (c == "git status").then(|| "NEW".to_string());
        let r = respond(&ev(r#"{"tool_name":"Bash","tool_input":{"command":"git status","timeout":5}}"#), &rw).unwrap();
        let out = &r["hookSpecificOutput"];
        assert_eq!(out["updatedInput"], serde_json::json!({"command":"NEW","timeout":5}));
        assert_eq!(out.as_object().unwrap().len(), 2, "only the event name and the input, never a decision: {out}");
        assert!(respond(&ev(r#"{"tool_name":"Bash","tool_input":{"command":"echo hi"}}"#), &rw).is_none());
        assert!(respond(&ev(r#"{"tool_name":"Read","tool_input":{"command":"git status"}}"#), &rw).is_none());
        assert!(respond(&ev(r#"{"tool_name":"Bash","tool_input":{"command":"git status","run_in_background":true}}"#), &rw).is_none());
    }

    /// The promise the whole design rests on: the original command is in the
    /// new line word for word, with nothing around it but a fixed start and end.
    #[test]
    fn the_original_command_is_always_there_word_for_word() {
        let reg = Registry::load(&crate::config::Config::default());
        let spellings = [
            "git status",
            "  git status  ",
            "git \"status\"",
            "g'i't status",
            "\\git status",
            "/usr/bin/git status",
            "A=1 git status",
            "A=\"x y\" git status",
            "git -C a status",
            "git log --oneline -300",
        ];
        let mut seen = 0;
        for cmd in spellings {
            let Some(new) = rewrite(&reg, cmd) else { continue };
            seen += 1;
            let rest = new.strip_prefix("set -o pipefail; ").unwrap_or_else(|| panic!("{new}"));
            let rest = rest.strip_prefix(cmd.trim()).unwrap_or_else(|| panic!("{new}"));
            let filter = rest.strip_prefix(" 2>&1 | brevaron pipe ").unwrap_or_else(|| panic!("{new}"));
            assert!(reg.get(filter).is_some(), "{new}");
        }
        assert!(seen >= 7, "only {seen} rewritten");
    }

    /// Lines that could carry a second command, or that already shape their
    /// output, are never touched, so there is nothing to get past a rule with.
    #[test]
    fn anything_but_a_plain_command_is_left_alone() {
        let reg = Registry::load(&crate::config::Config::default());
        for cmd in [
            "cd a && git status", "cd a && cd b && git status", "git status; git push", "git status && git push", "git status || git push", "git status | cat",
            "git status & git push", "git status\ngit push", "git status > /tmp/x", "git status $(git push)",
            "git status `git push`", "git log \"$(git push)\"", "(git status)", "{ git status; }", "git status # x",
            "git status \\", "sh -c 'git status'", "bash -c 'git push'", "env git status", "command git status",
            "exec git status", "eval git status", "sudo git status", "brevaron pipe git-status", "distill pipe git-status", "git status 'x",
            "", "   ",
        ] {
            assert_eq!(rewrite(&reg, cmd), None, "{cmd}");
        }
    }
}
