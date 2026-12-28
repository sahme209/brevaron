//! The two Claude Code allow rules Distill's rewrite relies on.
//!
//! Distill turns `CMD` into `set -o pipefail; CMD 2>&1 | distill pipe X`.
//! Claude Code checks every part of such a line on its own, so the person's
//! rules (from any settings file, a flag, or an administrator) still decide
//! about `CMD` itself. The two small parts Distill adds need an allow rule
//! each, or a command that ran without a question would start to ask one.
//! Neither can run anything: one sets a shell option, the other only reads
//! text and prints it shorter.
//!
//! Distill never reads or judges anyone's other rules. It only looks for these
//! two, and leaves commands alone while they are missing.

use crate::config::home_dir;
use serde_json::Value;
use std::path::PathBuf;

pub const HELPER_RULES: [&str; 2] = ["Bash(set -o pipefail)", "Bash(distill pipe:*)"];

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
        .is_some_and(|v| has_helper_rules(&v))
}

pub fn has_helper_rules(settings: &Value) -> bool {
    let allow = settings.pointer("/permissions/allow").and_then(Value::as_array);
    HELPER_RULES.iter().all(|r| allow.is_some_and(|a| a.iter().any(|x| x.as_str() == Some(r))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn both_rules_are_needed() {
        assert!(has_helper_rules(&json!({"permissions":{"allow":["Read", HELPER_RULES[1], HELPER_RULES[0]]}})));
        assert!(!has_helper_rules(&json!({"permissions":{"allow":[HELPER_RULES[0]]}})));
        assert!(!has_helper_rules(&json!({"permissions":{"deny":HELPER_RULES}})));
        assert!(!has_helper_rules(&json!({})));
    }
}
