//! The two Claude Code allow rules Brevaron's rewrite relies on.
//!
//! Brevaron turns `CMD` into `set -o pipefail; CMD 2>&1 | brevaron pipe X`.
//! Claude Code checks every part of such a line on its own, so the person's
//! rules (from any settings file, a flag, or an administrator) still decide
//! about `CMD` itself. The two small parts Brevaron adds need an allow rule
//! each, or a command that ran without a question would start to ask one.
//! Neither can run anything: one sets a shell option, the other only reads
//! text and prints it shorter.
//!
//! Brevaron never reads or judges anyone's other rules. It only looks for these
//! two, and leaves commands alone while they are missing.
//!
//! One setting isn't a rule about parts of a line: `sandbox.excludedCommands`
//! names commands that run outside Claude Code's sandbox, and it stops counting
//! once anything is added to the line. Those commands are left alone.

use crate::config::{called_as, home_dir, OLD_NAME};
use serde_json::Value;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const HELPER_RULES: [&str; 2] = ["Bash(set -o pipefail)", "Bash(brevaron pipe:*)"];

/// The second rule as versions up to 0.2.2 wrote it.
pub const OLD_PIPE_RULE: &str = "Bash(distill pipe:*)";

/// Claude Code's user settings file.
pub fn claude_settings() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|h| h.join(".claude")))
        .map(|d| d.join("settings.json"))
}

/// Are both rules in the user's settings? Unreadable counts as no.
pub fn helper_rules_present() -> bool {
    claude_settings()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
        .is_some_and(|v| has_helper_rules(&v, called_as()))
}

/// The rules have to name the program the way the rewritten line will.
pub fn has_helper_rules(settings: &Value, name: &str) -> bool {
    let pipe = if name == OLD_NAME { OLD_PIPE_RULE } else { HELPER_RULES[1] };
    let allow = settings.pointer("/permissions/allow").and_then(Value::as_array);
    [HELPER_RULES[0], pipe].iter().all(|r| allow.is_some_and(|a| a.iter().any(|x| x.as_str() == Some(r))))
}

/// Settings files that can name sandbox exceptions: the user's, an
/// administrator's, and those of every folder from `cwd` up.
fn sandbox_settings_files(cwd: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Some(user) = claude_settings() {
        // `remote-settings.json` is Claude Code's copy of rules an organization sends.
        files.push(user.with_file_name("remote-settings.json"));
        files.push(user);
    }
    for dir in ["/etc/claude-code", "/Library/Application Support/ClaudeCode", "C:\\Program Files\\ClaudeCode"] {
        let dir = Path::new(dir);
        files.push(dir.join("managed-settings.json"));
        if let Ok(entries) = std::fs::read_dir(dir.join("managed-settings.d")) {
            files.extend(entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")));
        }
    }
    let project = std::env::var_os("CLAUDE_PROJECT_DIR").map(PathBuf::from);
    for d in cwd.ancestors().chain(project.as_deref()) {
        files.extend(["settings.json", "settings.local.json"].map(|f| d.join(".claude").join(f)));
    }
    files
}

/// Could one of the sandbox exceptions mean this command? A file that is there
/// but can't be read counts as yes. A `--settings` flag can't be seen from a
/// hook; the command then stays inside the sandbox, never outside it.
pub fn sandbox_may_exclude(cmd: &str, cwd: &Path) -> bool {
    sandbox_settings_files(cwd).iter().any(|f| match std::fs::read_to_string(f) {
        Ok(t) => serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).is_ok_and(|v| excludes(&v, cmd)),
        Err(e) => !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory),
    })
}

/// Deliberately wide: the exception's program name anywhere in the line is
/// enough, because leaving a command alone is always safe.
fn excludes(settings: &Value, cmd: &str) -> bool {
    let Some(list) = settings.pointer("/sandbox/excludedCommands").and_then(Value::as_array) else { return false };
    let cmd: String = cmd.chars().filter(|c| !matches!(c, '"' | '\'' | '\\')).collect();
    list.iter().filter_map(Value::as_str).any(|e| {
        let first = e.split([' ', '\t', ':']).find(|w| !w.is_empty()).unwrap_or("");
        let name = first.rsplit('/').next().unwrap_or("");
        first.contains(['*', '=', '$', '"', '\'', '\\']) || cmd.contains(name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::NAME;
    use serde_json::json;

    #[test]
    fn sandbox_exceptions_are_matched_widely() {
        let ex = |list: &[&str], cmd: &str| excludes(&json!({"sandbox":{"excludedCommands":list}}), cmd);
        for e in ["docker", "docker *", "docker:*", "docker ps", "/usr/bin/docker *", "*", "dock*", "* ps", "A=1 docker *"] {
            assert!(ex(&["git *", e], "docker ps"), "{e}");
        }
        for c in ["/usr/bin/docker ps", "A=1 docker ps", "d\"ock\"er ps", "\\docker ps", "env docker ps"] {
            assert!(ex(&["docker *"], c), "{c}");
        }
        assert!(!ex(&["docker *", "git:*"], "cargo test"));
        assert!(!ex(&[], "cargo test"));
        assert!(!excludes(&json!({"sandbox":{"enabled":true}}), "cargo test"));
    }

    #[test]
    fn both_rules_are_needed() {
        assert!(has_helper_rules(&json!({"permissions":{"allow":["Read", HELPER_RULES[1], HELPER_RULES[0]]}}), NAME));
        assert!(!has_helper_rules(&json!({"permissions":{"allow":[HELPER_RULES[0]]}}), NAME));
        assert!(!has_helper_rules(&json!({"permissions":{"deny":HELPER_RULES}}), NAME));
        assert!(!has_helper_rules(&json!({}), NAME));
        // Each name needs its own rule.
        let old = json!({"permissions":{"allow":[HELPER_RULES[0], OLD_PIPE_RULE]}});
        assert!(has_helper_rules(&old, OLD_NAME) && !has_helper_rules(&old, NAME));
        assert!(!has_helper_rules(&json!({"permissions":{"allow":HELPER_RULES}}), OLD_NAME));
    }
}
