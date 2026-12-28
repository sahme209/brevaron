//! User configuration (`~/.config/brevaron/config.toml`) and data paths.

use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Keep full outputs so the agent can recall them (`brevaron show`).
    pub store: bool,
    /// Days to keep stored outputs.
    pub retention_days: u64,
    /// Outputs smaller than this (estimated tokens) pass through untouched.
    pub min_tokens: usize,
    /// Default line budget when a filter sets none.
    pub max_lines: usize,
    /// Filter names to switch off.
    pub disabled_filters: Vec<String>,
    /// Load `.brevaron/filters.toml` from the current repository. Off by
    /// default: a repository you clone should not decide what your agent sees.
    pub trust_project_filters: bool,
    /// No longer does anything; still read so that older config files load.
    /// Brevaron never sends an approval.
    pub relay_allow_rules: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            store: true,
            retention_days: 7,
            min_tokens: 80,
            max_lines: 120,
            disabled_filters: Vec::new(),
            trust_project_filters: false,
            relay_allow_rules: false,
        }
    }
}

impl Config {
    pub fn load() -> Config {
        let Some(path) = config_dir().map(|d| d.join("config.toml")) else {
            return Config::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                eprintln!("brevaron: ignoring {}: {e}", path.display());
                Config::default()
            }),
            Err(_) => Config::default(),
        }
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// This tool was called Distill until 0.2.2. Its folders, `DISTILL_*` settings
/// and command name keep working for everyone who has them.
pub const NAME: &str = "brevaron";
pub const OLD_NAME: &str = "distill";

/// The name this program was started by. An older setup calls it `distill`
/// (a link to `brevaron`), and its allow rule names `distill` too, so whatever
/// that setup gets back has to say `distill`.
pub fn called_as() -> &'static str {
    let old = std::env::args_os().next().is_some_and(|a| Path::new(&a).file_name().is_some_and(|n| n == OLD_NAME));
    if old { OLD_NAME } else { NAME }
}

/// Is `BREVARON_<key>`, or `DISTILL_<key>`, switched on?
pub fn switched_on(key: &str) -> bool {
    ["BREVARON", "DISTILL"].iter().any(|p| std::env::var_os(format!("{p}_{key}")).is_some_and(|v| v != "0"))
}

fn own_home() -> Option<PathBuf> {
    env_dir("BREVARON_HOME").or_else(|| env_dir("DISTILL_HOME"))
}

/// `<base>/brevaron`, or `<base>/distill` when an earlier version left its files
/// there. Another program uses that folder name too, so ours is only known by
/// what is in it.
fn named_dir(base: PathBuf, ours: &[&str]) -> PathBuf {
    let (new, old) = (base.join(NAME), base.join(OLD_NAME));
    if !new.exists() && ours.iter().any(|f| old.join(f).exists()) { old } else { new }
}

/// `$BREVARON_HOME/config`, `$XDG_CONFIG_HOME/brevaron`, or `~/.config/brevaron`.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(d) = own_home() {
        return Some(d.join("config"));
    }
    env_dir("XDG_CONFIG_HOME")
        .or_else(|| home().map(|h| h.join(".config")))
        .map(|d| named_dir(d, &["config.toml", "filters"]))
}

/// `$BREVARON_HOME/data`, `$XDG_DATA_HOME/brevaron`, or `~/.local/share/brevaron`.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(d) = own_home() {
        return Some(d.join("data"));
    }
    env_dir("XDG_DATA_HOME")
        .or_else(|| home().map(|h| h.join(".local").join("share")))
        .map(|d| named_dir(d, &["stats.jsonl", "store"]))
}

pub fn home_dir() -> Option<PathBuf> {
    home()
}
