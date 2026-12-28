//! `brevaron init <agent>`: register the hook in an agent's config file.
//!
//! Only Claude Code can be set up in this version: there Brevaron's rewrite is
//! proven to leave the person's permission rules in charge. For every other
//! agent `init` only removes what an older version of Brevaron put there.
//!
//! Claude Code gets two things: the hook, and the two allow rules in
//! `permissions::HELPER_RULES`, which `init` names out loud.
//!
//! Every target is a JSON file with a list of hook entries under one event
//! key. Entries are either nested (`{matcher, hooks: [{type, command}]}`, as
//! in Claude Code, Codex and Gemini CLI) or flat (`{command, ...}`, as in
//! Cursor and Copilot). The installer only ever adds or removes its own
//! entry, keeps a backup, and writes atomically.

use crate::config::{home_dir, NAME, OLD_NAME};
use crate::permissions::{claude_settings, HELPER_RULES, OLD_PIPE_RULE};
use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};
use std::path::PathBuf;

struct Target {
    path: PathBuf,
    /// Key under `hooks` holding the entry list.
    event: &'static str,
    /// Top-level fields a new file starts with.
    root_defaults: Value,
    /// Droid's `hooks.json` keeps the event map at the root, not under `hooks`.
    events_at_root: bool,
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|d| !d.is_empty()).map(PathBuf::from)
}

fn target(agent: &str) -> Result<Target> {
    let home = || home_dir().context("HOME is unset");
    Ok(match agent {
        "claude" => Target {
            path: claude_settings().context("HOME is unset")?,
            event: "PreToolUse",
            root_defaults: json!({}),
            events_at_root: false,
        },
        "codex" => Target {
            path: env_dir("CODEX_HOME").map_or_else(|| home().map(|h| h.join(".codex")), Ok)?.join("hooks.json"),
            event: "PreToolUse",
            root_defaults: json!({}),
            events_at_root: false,
        },
        "gemini" => Target {
            path: home()?.join(".gemini").join("settings.json"),
            event: "BeforeTool",
            root_defaults: json!({}),
            events_at_root: false,
        },
        "cursor" => Target {
            path: home()?.join(".cursor").join("hooks.json"),
            event: "preToolUse",
            root_defaults: json!({ "version": 1 }),
            events_at_root: false,
        },
        "copilot" => Target {
            // Copilot reads hooks per repository.
            path: std::env::current_dir()?.join(".github").join("hooks").join("distill.json"),
            event: "PreToolUse",
            root_defaults: json!({ "version": 1 }),
            events_at_root: false,
        },
        "droid" => {
            let dir = env_dir("FACTORY_HOME_OVERRIDE").map_or_else(home, Ok)?.join(".factory");
            let (path, events_at_root) = droid_hook_file(&dir);
            Target {
                path,
                event: "PreToolUse",
                root_defaults: json!({}),
                events_at_root,
            }
        }
        "trae" => Target {
            path: home()?.join(".trae").join("hooks.json"),
            event: "PreToolUse",
            root_defaults: json!({ "version": 1 }),
            events_at_root: false,
        },
        other => bail!("unknown agent {other:?}"),
    })
}

/// The file whose `PreToolUse` hooks Droid actually runs. Droid merges root
/// `hooks.json` over the `hooks` key of `settings.json` per event, so adding
/// `PreToolUse` to `hooks.json` would shadow hooks already live in settings.
fn droid_hook_file(dir: &std::path::Path) -> (PathBuf, bool) {
    let read = |p: PathBuf| std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let has = |v: Option<Value>, ptr: &str| v.and_then(|v| v.pointer(ptr).and_then(Value::as_array).map(|a| !a.is_empty())).unwrap_or(false);
    let hooks_json = dir.join("hooks.json");
    if !has(read(hooks_json.clone()), "/PreToolUse") && has(read(dir.join("settings.json")), "/hooks/PreToolUse") {
        return (dir.join("settings.json"), false);
    }
    (hooks_json, true)
}

fn events_ptr(t: &Target) -> String {
    if t.events_at_root { format!("/{}", t.event) } else { format!("/hooks/{}", t.event) }
}

fn hook_cmd(agent: &str) -> String {
    format!("brevaron hook {agent}")
}

fn is_ours(cmd: &str, agent: &str) -> bool {
    names_us(cmd) && cmd.contains(&format!("hook {agent}"))
}

/// A hook from before the rename, which calls the program `distill`.
fn is_old(cmd: &str, agent: &str) -> bool {
    is_ours(cmd, agent) && !cmd.contains(NAME)
}

fn names_us(cmd: &str) -> bool {
    cmd.contains(NAME) || cmd.contains(OLD_NAME)
}

/// Someone else's command rewriter: `<tool> hook <agent>`, the shape these
/// tools share, or a script named after rewriting.
fn is_other_rewriter(cmd: &str, agent: &str) -> bool {
    !names_us(cmd) && (cmd.contains(&format!(" hook {agent}")) || cmd.contains("rewrite"))
}

/// Every hook command registered under the target's event.
fn hook_commands(root: &Value, t: &Target) -> Vec<String> {
    let list = root.pointer(&events_ptr(t)).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for e in list {
        if let Some(c) = e.get("command").and_then(Value::as_str) {
            out.push(c.to_string());
        }
        for h in e.get("hooks").and_then(Value::as_array).into_iter().flatten() {
            if let Some(c) = h.get("command").and_then(Value::as_str) {
                out.push(c.to_string());
            }
        }
    }
    out
}

fn claude_entry() -> Value {
    json!({ "matcher": "Bash", "hooks": [ { "type": "command", "command": hook_cmd("claude") } ] })
}

const CLAUDE_ONLY: &str = "In this version Brevaron only works with Claude Code. It is switched off for every other agent until \
    it is proven there that your own permission rules always decide. Nothing was changed.";

pub fn snippet(agent: &str) -> Result<String> {
    if agent != "claude" {
        bail!("{CLAUDE_ONLY}");
    }
    let t = target(agent)?;
    let root = json!({ "permissions": { "allow": HELPER_RULES }, "hooks": { t.event: [claude_entry()] } });
    Ok(format!("// {}\n{}", t.path.display(), serde_json::to_string_pretty(&root)?))
}

/// The hook, and every command it rewrites, call `brevaron` by name.
fn on_path() -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.is_absolute() && d.join("brevaron").is_file()))
}

pub fn install(agent: &str, uninstall: bool, force: bool, rules_only: bool) -> Result<()> {
    if agent != "claude" && !uninstall {
        bail!("{CLAUDE_ONLY}\nTo remove what an older version set up: brevaron init {agent} --uninstall");
    }
    if !uninstall && !force && !on_path() {
        let exe = std::env::current_exe().ok();
        let dir = exe.as_deref().and_then(|p| p.parent()).map_or_else(|| "the folder brevaron is in".into(), |d| d.display().to_string());
        bail!("your terminal can't find `brevaron` by name yet, and the hook needs that. Nothing was changed.\nAdd {dir} to your PATH, open a new terminal, and run this again.");
    }
    match agent {
        "vibe" => return uninstall_vibe(),
        "antigravity" => return uninstall_antigravity(),
        _ => {}
    }
    let t = target(agent)?;
    let path = &t.path;
    let mut root: Value = match std::fs::read_to_string(path) {
        Ok(text) if !text.trim().is_empty() => serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .with_context(|| format!("{} is not valid JSON; not touching it", path.display()))?,
        _ => t.root_defaults.clone(),
    };
    if !root.is_object() {
        bail!("{} is not a JSON object; not touching it", path.display());
    }

    let existing = hook_commands(&root, &t);
    let hooked = existing.iter().any(|c| is_ours(c, agent) && !is_old(c, agent));
    // Set up under the old name: swap that hook and its rule for the new ones.
    let old = existing.iter().any(|c| is_old(c, agent));
    let rules = allow_rules(&root);
    let has = |r: &str| rules.iter().any(|x| x == r);
    let missing: Vec<&str> = if agent == "claude" { HELPER_RULES.into_iter().filter(|r| !has(r)).collect() } else { Vec::new() };
    let installed = hooked || old || has(OLD_PIPE_RULE) || (agent == "claude" && missing.len() < HELPER_RULES.len());
    let add_hook = !hooked && !rules_only;
    let swap = old && !rules_only && !uninstall;
    if !uninstall {
        if !add_hook && !swap && missing.is_empty() {
            println!("Brevaron is already set up in {}", path.display());
            return Ok(());
        }
        let rewriters: Vec<&String> = existing.iter().filter(|c| is_other_rewriter(c, agent)).collect();
        if !rewriters.is_empty() && !force {
            bail!(
                "another command-rewriting hook is installed ({}). Two rewriters on the same \
                 command fight each other. Remove it first, or pass --force to install anyway.",
                rewriters.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            );
        }
    } else if !installed {
        println!("Brevaron hook is not installed in {}", path.display());
        return Ok(());
    }

    if path.exists() {
        let backup = path.with_extension("json.brevaron-backup");
        std::fs::copy(path, &backup).with_context(|| format!("backing up to {}", backup.display()))?;
        println!("Backup: {}", backup.display());
    }

    let obj = root.as_object_mut().unwrap();
    for (k, v) in t.root_defaults.as_object().unwrap() {
        obj.entry(k.clone()).or_insert(v.clone());
    }
    if hooked || old || add_hook {
        let hooks = if t.events_at_root { &mut root } else { obj.entry("hooks").or_insert_with(|| json!({})) };
        if !hooks.is_object() {
            bail!("`hooks` in {} is not an object; not touching it", path.display());
        }
        let list = hooks.as_object_mut().unwrap().entry(t.event).or_insert_with(|| json!([]));
        let Some(list) = list.as_array_mut() else {
            bail!("`hooks.{}` in {} is not an array; not touching it", t.event, path.display());
        };

        if uninstall || swap {
            let gone = |c: &str| if uninstall { is_ours(c, agent) } else { is_old(c, agent) };
            list.retain(|e| !e.get("command").and_then(Value::as_str).is_some_and(gone));
            for e in list.iter_mut() {
                if let Some(hs) = e.get_mut("hooks").and_then(Value::as_array_mut) {
                    hs.retain(|h| !h.get("command").and_then(Value::as_str).is_some_and(gone));
                }
            }
            list.retain(|e| e.get("hooks").and_then(Value::as_array).is_none_or(|h| !h.is_empty()));
        }
        if uninstall {
            if list.is_empty() {
                hooks.as_object_mut().unwrap().remove(t.event);
            }
            if !t.events_at_root && root.pointer("/hooks").and_then(Value::as_object).is_some_and(Map::is_empty) {
                root.as_object_mut().unwrap().remove("hooks");
            }
        } else if add_hook {
            list.push(claude_entry());
        }
    }
    if uninstall && agent == "claude" {
        remove_rules(&mut root, &[HELPER_RULES[0], HELPER_RULES[1], OLD_PIPE_RULE]);
    } else {
        if swap {
            remove_rules(&mut root, &[OLD_PIPE_RULE]);
        }
        add_rules(&mut root, &missing).with_context(|| format!("{}: not touching it", path.display()))?;
    }

    // A file Brevaron created and emptied again is removed entirely.
    let leftover = root.as_object().is_some_and(|o| o.keys().all(|k| t.root_defaults.get(k).is_some()));
    if uninstall && leftover && agent == "copilot" {
        std::fs::remove_file(path)?;
        println!("Removed {}", path.display());
        return Ok(());
    }

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(&root)? + "\n";
    let tmp = path.with_extension("json.brevaron-tmp");
    write_private(&tmp, path, &text)?;
    std::fs::rename(&tmp, path)?;
    if uninstall {
        println!("Removed the Brevaron hook from {}", path.display());
    } else {
        if swap {
            println!("Took out the hook and rule from when this was called Distill.");
        }
        if add_hook {
            println!("Installed the Brevaron hook in {}", path.display());
        }
        if !missing.is_empty() {
            println!("Added {} to your allow rules in {}:", if missing.len() == 1 { "one rule" } else { "two rules" }, path.display());
            for m in &missing {
                println!("  {m}");
            }
            println!("They cover only what Brevaron adds around a command: a shell option, and a program that shortens text.");
            println!("They allow no command by themselves. Your own rules still decide about every command.");
        }
        println!("New Claude Code sessions will shorten shell output. Check with: brevaron rewrite 'git status'");
    }
    Ok(())
}

fn allow_rules(root: &Value) -> Vec<String> {
    let list = root.pointer("/permissions/allow").and_then(Value::as_array);
    list.into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect()
}

fn add_rules(root: &mut Value, rules: &[&str]) -> Result<()> {
    if rules.is_empty() {
        return Ok(());
    }
    let perms = root.as_object_mut().unwrap().entry("permissions").or_insert_with(|| json!({}));
    let perms = perms.as_object_mut().context("`permissions` is not an object")?;
    let allow = perms.entry("allow").or_insert_with(|| json!([]));
    let allow = allow.as_array_mut().context("`permissions.allow` is not a list")?;
    allow.extend(rules.iter().map(|r| json!(r)));
    Ok(())
}

/// Taking an allow rule away can only lead to more questions, never fewer.
fn remove_rules(root: &mut Value, rules: &[&str]) {
    let Some(perms) = root.get_mut("permissions").and_then(Value::as_object_mut) else { return };
    if let Some(allow) = perms.get_mut("allow").and_then(Value::as_array_mut) {
        let before = allow.len();
        allow.retain(|v| !v.as_str().is_some_and(|r| rules.contains(&r)));
        if allow.is_empty() && before > 0 {
            perms.remove("allow");
        }
    }
    if perms.is_empty() {
        root.as_object_mut().unwrap().remove("permissions");
    }
}

// ---- Mistral Vibe: `[[hooks]]` tables in ~/.vibe/hooks.toml ----

const VIBE_NAME: &str = "distill-rewrite";

fn vibe_path() -> Result<PathBuf> {
    Ok(env_dir("VIBE_HOME").map_or_else(|| home_dir().context("HOME is unset").map(|h| h.join(".vibe")), Ok)?.join("hooks.toml"))
}

/// Split a TOML file into the text before the first `[[hooks]]` and one
/// chunk per `[[hooks]]` table (each chunk runs up to the next table header).
fn vibe_chunks(text: &str) -> (String, Vec<String>) {
    let mut head = String::new();
    let mut chunks: Vec<String> = Vec::new();
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if t == "[[hooks]]" {
            chunks.push(String::new());
        } else if t.starts_with('[') && !chunks.is_empty() {
            // Another table ends the hook list; keep it as its own chunk.
            chunks.push(String::new());
        }
        match chunks.last_mut() {
            Some(c) => c.push_str(line),
            None => head.push_str(line),
        }
    }
    (head, chunks)
}

fn vibe_is_ours(chunk: &str) -> bool {
    chunk.trim_start().starts_with("[[hooks]]") && chunk.contains(&format!("name = \"{VIBE_NAME}\""))
}

fn uninstall_vibe() -> Result<()> {
    let path = vibe_path()?;
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    toml::from_str::<toml::Value>(&text).with_context(|| format!("{} is not valid TOML; not touching it", path.display()))?;
    let (head, chunks) = vibe_chunks(&text);
    if !chunks.iter().any(|c| vibe_is_ours(c)) {
        println!("Brevaron hook is not installed in {}", path.display());
        return Ok(());
    }
    let kept: String = chunks.into_iter().filter(|c| !vibe_is_ours(c)).collect();
    let new = head + &kept;
    toml::from_str::<toml::Value>(&new).context("internal error: edited hooks.toml would not parse")?;
    write_with_backup(&path, &new, "toml")?;
    println!("Removed the Brevaron hook from {}", path.display());
    Ok(())
}

// ---- Google Antigravity: a plugin under ~/.gemini/config/plugins/distill ----

fn uninstall_antigravity() -> Result<()> {
    let dir = home_dir().context("HOME is unset")?.join(".gemini/config/plugins/distill");
    let (plugin, hooks) = (dir.join("plugin.json"), dir.join("hooks.json"));
    if !std::fs::read_to_string(&plugin).is_ok_and(|t| t.contains("\"name\": \"distill\"")) {
        println!("Brevaron plugin is not installed in {}", dir.display());
        return Ok(());
    }
    for f in [&plugin, &hooks] {
        if f.exists() {
            std::fs::remove_file(f)?;
        }
    }
    let _ = std::fs::remove_dir(&dir); // only if now empty
    println!("Removed the Brevaron plugin from {}", dir.display());
    Ok(())
}

/// Write `tmp`, which replaces `original` next, with the same permissions. A
/// settings file can hold keys, so one only its owner may read must stay so.
fn write_private(tmp: &std::path::Path, original: &std::path::Path, text: &str) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::remove_file(tmp); // one left behind would keep its own permissions
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(tmp)?;
    file.write_all(text.as_bytes())?;
    if let Ok(meta) = std::fs::metadata(original) {
        file.set_permissions(meta.permissions())?;
    }
    Ok(())
}

fn write_with_backup(path: &std::path::Path, text: &str, ext: &str) -> Result<()> {
    if path.exists() {
        let backup = path.with_extension(format!("{ext}.brevaron-backup"));
        std::fs::copy(path, &backup).with_context(|| format!("backing up to {}", backup.display()))?;
        println!("Backup: {}", backup.display());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("{ext}.brevaron-tmp"));
    write_private(&tmp, path, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
