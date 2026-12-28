//! End-to-end tests against the built binary, with an isolated DISTILL_HOME.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn home(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("distill-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn distill(home: &PathBuf, args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_distill"))
        .args(args)
        .env("DISTILL_HOME", home)
        .env_remove("DISTILL_DISABLE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(s) = stdin {
        child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}

/// PATH with the built program on it: `init` refuses when the hook couldn't call `distill` by name.
fn path_with_distill() -> std::ffi::OsString {
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_distill")).parent().unwrap().to_path_buf();
    let rest = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&rest))).unwrap()
}

/// The hook as Claude Code runs it, with these user settings.
fn hook(name: &str, settings: &str, ev: &str) -> Output {
    let h = home(name);
    std::fs::write(h.join("settings.json"), settings).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_distill"))
        .args(["hook", "claude"])
        .env("DISTILL_HOME", &h)
        .env("CLAUDE_CONFIG_DIR", &h)
        .env("PATH", path_with_distill())
        .env_remove("DISTILL_DISABLE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(ev.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

const RULES: &str = r#"{"permissions":{"allow":["Bash(set -o pipefail)","Bash(distill pipe:*)"]}}"#;

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn hook_keeps_the_command_as_written_and_never_decides() {
    let ev = r#"{"tool_name":"Bash","tool_input":{"command":"git status","description":"Show status","timeout":5000}}"#;
    let o = hook("hook", RULES, ev);
    assert!(o.status.success());
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("hook prints JSON");
    let input = &v["hookSpecificOutput"]["updatedInput"];
    assert_eq!(input["command"], "set -o pipefail; git status 2>&1 | distill pipe git-status");
    assert_eq!(input["description"], "Show status");
    assert_eq!(input["timeout"], 5000);
    assert!(!text(&o).contains("ermissionDecision"), "hook must never approve commands");
}

#[test]
fn hook_is_silent_for_everything_else() {
    for ev in [
        r#"{"tool_name":"Bash","tool_input":{"command":"git status | head -5"}}"#,
        r#"{"tool_name":"Bash","tool_input":{"command":"git status && git push"}}"#,
        r#"{"tool_name":"Bash","tool_input":{"command":"echo hi"}}"#,
        r#"{"tool_name":"Bash","tool_input":{"command":"git status --porcelain"}}"#,
        r#"{"tool_name":"Bash","tool_input":{"command":"git status","run_in_background":true}}"#,
        r#"{"tool_name":"Read","tool_input":{"file_path":"/etc/hosts"}}"#,
        r#"not json"#,
    ] {
        let o = hook("hook-silent", RULES, ev);
        assert!(o.status.success());
        assert!(o.stdout.is_empty(), "expected no rewrite for {ev}: {}", text(&o));
    }
}

/// Without its two allow rules a rewrite would add a question the person
/// didn't have before, so the command is left alone.
#[test]
fn hook_waits_for_its_two_rules() {
    let ev = |mode: &str| format!(r#"{{"permission_mode":"{mode}","tool_name":"Bash","tool_input":{{"command":"git status"}}}}"#);
    for s in ["{}", "not json", r#"{"permissions":{"allow":["Bash(distill pipe:*)"]}}"#] {
        assert!(hook("hook-rules", s, &ev("default")).stdout.is_empty(), "{s}");
    }
    assert!(!hook("hook-rules", "{}", &ev("bypassPermissions")).stdout.is_empty());
}

/// A command that may run outside Claude Code's sandbox only does so while the
/// line is exactly that command.
#[test]
fn hook_leaves_sandbox_exceptions_alone() {
    let with = |list: &str| RULES.replacen('{', &format!(r#"{{"sandbox":{{"enabled":true,"excludedCommands":{list}}},"#), 1);
    for mode in ["default", "bypassPermissions"] {
        let ev = format!(r#"{{"permission_mode":"{mode}","tool_name":"Bash","tool_input":{{"command":"git status"}}}}"#);
        assert!(hook("sandbox", &with(r#"["git *"]"#), &ev).stdout.is_empty(), "{mode}");
        assert!(!hook("sandbox", &with(r#"["docker *"]"#), &ev).stdout.is_empty(), "{mode}");
        // The same list in the project's own settings, seen from a folder below.
        let below = home("sandbox-project").join("a/b");
        std::fs::create_dir_all(&below).unwrap();
        std::fs::create_dir_all(below.join("../../.claude")).unwrap();
        std::fs::write(below.join("../../.claude/settings.local.json"), r#"{"sandbox":{"excludedCommands":["git:*"]}}"#).unwrap();
        let ev = ev.replacen('{', &format!(r#"{{"cwd":{},"#, serde_json::json!(below)), 1);
        assert!(hook("sandbox", RULES, &ev).stdout.is_empty(), "project, {mode}");
    }
}

/// There is no way left to hand Distill a command.
#[test]
fn distill_runs_no_commands() {
    let h = home("no-run");
    let marker = h.join("ran");
    let touch = format!("touch {}", marker.display());
    for args in [
        vec!["run", "--", &touch],
        vec!["pipe", &touch],
        vec!["pipe", "generic", &touch],
        vec!["pipe", "generic", "--", &touch],
        vec!["rewrite", &touch],
    ] {
        let _ = distill(&h, &args, Some(""));
        assert!(!marker.exists(), "{args:?} ran a command");
    }
    assert!(!distill(&h, &["run", "--", "true"], None).status.success(), "`run` is gone");
}

/// Run a rewritten line in a real shell, as the agent would.
fn shell(sh: &str, home: &PathBuf, line: &str) -> Output {
    Command::new(sh).args(["-c", line]).env("DISTILL_HOME", home).env("PATH", path_with_distill()).output().unwrap()
}

#[test]
fn pipe_keeps_the_exit_code_and_recall_is_lossless() {
    let h = home("pipe");
    // 300 noisy lines with one error in the middle; the command fails with 3.
    let script = h.join("noisy.sh");
    std::fs::write(&script, "i=0; while [ $i -lt 300 ]; do i=$((i+1)); if [ $i = 150 ]; then echo 'error: disk full on /dev/sda1' >&2; else echo \"processing item $i of the batch\"; fi; done; exit 3\n").unwrap();
    let line = format!("set -o pipefail; sh {} 2>&1 | distill pipe generic", script.display());
    let o = shell("bash", &h, &line);
    assert_eq!(o.status.code(), Some(3), "the command's own exit code comes through");
    let out = text(&o);
    assert!(out.contains("error: disk full on /dev/sda1"), "error line kept (stderr merged): {out}");
    assert!(out.lines().count() < 150, "output was distilled");
    let id = out.rsplit("distill show ").next().and_then(|s| s.split(']').next()).expect("footer has an id").trim().to_string();

    let full = distill(&h, &["show", &id], None);
    assert_eq!(text(&full).lines().count(), 300, "show returns every line");

    let slice = distill(&h, &["show", &id, "--lines", "149-151"], None);
    let s = text(&slice);
    assert_eq!(s.lines().count(), 3);
    assert!(s.contains("   150  error: disk full"), "{s}");

    let gain = distill(&h, &["gain"], None);
    assert!(text(&gain).contains("tokens saved"), "{}", text(&gain));

    // `cd` still moves the agent's own shell, as without Distill.
    let o = shell("bash", &h, "set -o pipefail; cd / && true 2>&1 | distill pipe generic; pwd");
    assert_eq!(text(&o), "/\n");
}

#[test]
fn small_or_odd_output_passes_through_untouched() {
    let h = home("small");
    assert_eq!(text(&distill(&h, &["pipe", "generic"], Some("a\nb\n"))), "a\nb\n");
    assert_eq!(text(&distill(&h, &["pipe", "no-such-filter"], Some("a\nb\n"))), "a\nb\n");
    let o = shell("bash", &h, r"set -o pipefail; printf 'a\377b' 2>&1 | distill pipe generic");
    assert_eq!(o.stdout, b"a\xffb", "bytes that aren't text survive");
}

/// Distill can't see the exit code. A short "all good" summary may only
/// replace output without a single error line.
#[test]
fn a_success_line_never_hides_an_error() {
    let h = home("mixed");
    let mut s: String = (0..200).map(|i| format!("test mod{i}::works ... ok\n")).collect();
    s += "error[E0425]: cannot find value `x`\ntest result: ok. 200 passed; 0 failed\n";
    let out = text(&distill(&h, &["pipe", "cargo-test"], Some(&s)));
    assert!(out.contains("error[E0425]"), "{out}");
}

#[test]
fn benchmark_fixtures_keep_every_error_line() {
    let h = home("bench");
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures");
    let o = distill(&h, &["bench", fixtures], None);
    let table = text(&o);
    assert_eq!(o.status.code(), Some(0), "a protected line went missing:\n{table}");
    let total = table.lines().find(|l| l.contains("**Total**")).unwrap();
    let pct: f64 = total.rsplit("**").nth(3).unwrap().trim_end_matches('%').parse().unwrap();
    assert!(pct >= 50.0, "overall savings regressed to {pct}%:\n{table}");
}

#[test]
fn init_patches_and_unpatches_settings() {
    let h = home("init");
    let claude = h.join("claude");
    std::fs::create_dir_all(&claude).unwrap();
    let settings = claude.join("settings.json");
    std::fs::write(&settings, r#"{"theme":"dark","hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"othertool hook claude"}]}]}}"#).unwrap();

    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_distill"))
            .args(args)
            .env("DISTILL_HOME", &h)
            .env("PATH", path_with_distill())
            .env("CLAUDE_CONFIG_DIR", &claude)
            .output()
            .unwrap()
    };
    let o = run(&["init", "claude"]);
    assert!(!o.status.success(), "refuses to stack on top of another rewriter");

    std::fs::write(&settings, r#"{"theme":"dark"}"#).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&settings, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mode = || std::fs::metadata(&settings).unwrap().permissions().mode() & 0o777;
    assert!(run(&["init", "claude"]).status.success());
    assert_eq!(mode(), 0o600, "a private settings file stays private");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(v["theme"], "dark");
    assert_eq!(v["hooks"]["PreToolUse"][0]["hooks"][0]["command"], "distill hook claude");
    assert_eq!(v["permissions"], serde_json::json!({"allow": ["Bash(set -o pipefail)", "Bash(distill pipe:*)"]}));

    assert!(run(&["init", "claude", "--uninstall"]).status.success());
    assert_eq!(mode(), 0o600);
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(v, serde_json::json!({"theme": "dark"}));

    // Someone who had the hook from an older version only gets the rules, and
    // nobody's own rules are touched on the way in or out.
    let own = r#"{"permissions":{"deny":["Bash(git push:*)"],"allow":["Read"]},"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"distill hook claude"}]}]}}"#;
    std::fs::write(&settings, own).unwrap();
    let o = run(&["init", "claude"]);
    assert!(text(&o).contains("Bash(distill pipe:*)"), "init names the rules it adds: {}", text(&o));
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(v["hooks"]["PreToolUse"].as_array().unwrap().len(), 1);
    assert_eq!(v["permissions"], serde_json::json!({"deny": ["Bash(git push:*)"], "allow": ["Read", "Bash(set -o pipefail)", "Bash(distill pipe:*)"]}));
    let before = std::fs::read_to_string(&settings).unwrap();
    assert!(run(&["init", "claude"]).status.success());
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), before, "a second install changes nothing");
    assert!(run(&["init", "claude", "--uninstall"]).status.success());
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(v, serde_json::json!({"permissions": {"deny": ["Bash(git push:*)"], "allow": ["Read"]}}));

    // The plugin brings its own hook and only needs the rules.
    std::fs::write(&settings, "{}").unwrap();
    assert!(run(&["init", "claude", "--rules-only"]).status.success());
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert!(v.get("hooks").is_none() && v["permissions"]["allow"].as_array().unwrap().len() == 2, "{v}");
}

#[test]
fn stored_data_is_private_and_logs_no_arguments() {
    let h = home("privacy");
    let rows: String = (0..300).map(|i| format!("row {i} for Jane Q Member\n")).collect();
    let _ = distill(&h, &["pipe", "grep"], Some(&rows));

    let stats = std::fs::read_to_string(h.join("data/stats.jsonl")).unwrap();
    assert!(!stats.contains("Jane"), "stats must not contain command arguments: {stats}");
    assert!(stats.contains("\"cmd\":\"grep\""), "{stats}");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(h.join("data")), 0o700);
        assert_eq!(mode(h.join("data/stats.jsonl")), 0o600);
        for e in std::fs::read_dir(h.join("data/store")).unwrap() {
            assert_eq!(mode(e.unwrap().path()), 0o600, "stored outputs are owner-only");
        }
    }
}

const OTHERS: [&str; 8] = ["codex", "gemini", "cursor", "copilot", "droid", "trae", "vibe", "antigravity"];

#[test]
fn other_agents_are_switched_off_but_can_still_be_cleaned_up() {
    let h = home("agents");
    let fake_home = h.join("home");
    let repo = h.join("repo");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_distill"))
            .args(args)
            .current_dir(&repo)
            .env("HOME", &fake_home)
            .env("DISTILL_HOME", &h)
            .env("PATH", path_with_distill())
            .env("CODEX_HOME", fake_home.join(".codex"))
            .env_remove("VIBE_HOME")
            .env_remove("FACTORY_HOME_OVERRIDE")
            .output()
            .unwrap()
    };
    // What version 0.2.1 wrote, next to things the user had themselves.
    let nested = |event: &str, matcher: &str, agent: &str| {
        serde_json::json!({ event: [{"matcher": matcher, "hooks": [{"type": "command", "command": format!("distill hook {agent}")}]}] })
    };
    let files: Vec<(PathBuf, String, Option<serde_json::Value>)> = vec![
        (fake_home.join(".codex/hooks.json"), serde_json::json!({"hooks": nested("PreToolUse", "Bash", "codex")}).to_string(), Some(serde_json::json!({}))),
        (fake_home.join(".gemini/settings.json"), serde_json::json!({"theme": "Dracula", "hooks": nested("BeforeTool", "run_shell_command", "gemini")}).to_string(), Some(serde_json::json!({"theme": "Dracula"}))),
        (fake_home.join(".cursor/hooks.json"), r#"{"version":1,"hooks":{"preToolUse":[{"matcher":"Shell","command":"distill hook cursor"}]}}"#.into(), Some(serde_json::json!({"version": 1}))),
        (repo.join(".github/hooks/distill.json"), r#"{"version":1,"hooks":{"PreToolUse":[{"type":"command","cwd":".","timeout":5,"command":"distill hook copilot"}]}}"#.into(), None),
        (fake_home.join(".factory/hooks.json"), nested("PreToolUse", "Execute", "droid").to_string(), Some(serde_json::json!({}))),
        (fake_home.join(".trae/hooks.json"), serde_json::json!({"version": 1, "hooks": nested("PreToolUse", "RunCommand", "trae")}).to_string(), Some(serde_json::json!({"version": 1}))),
        (fake_home.join(".gemini/config/plugins/distill/plugin.json"), "{\n  \"name\": \"distill\"\n}\n".into(), None),
        (fake_home.join(".gemini/config/plugins/distill/hooks.json"), "{}".into(), None),
    ];
    let mine = "[[hooks]]\nname = \"mine\"\ntype = \"pre_tool\"\nmatch = \"*\"\ncommand = \"true\"\n";
    let vibe = fake_home.join(".vibe/hooks.toml");
    let put = |p: &PathBuf, t: &str| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    for (p, t, _) in &files {
        put(p, t);
    }
    put(&vibe, &format!("{mine}\n[[hooks]]\nname = \"distill-rewrite\"\ntype = \"pre_tool\"\nmatch = \"bash\"\ncommand = \"distill hook vibe\"\n"));

    for agent in OTHERS {
        for args in [vec!["init", agent], vec!["init", agent, "--force"], vec!["init", agent, "--print"]] {
            let o = run(&args);
            assert!(!o.status.success(), "{args:?}");
            assert!(String::from_utf8_lossy(&o.stderr).contains("only works with Claude Code"), "{args:?}");
        }
    }
    for (p, t, _) in &files {
        assert_eq!(&std::fs::read_to_string(p).unwrap(), t, "a refused install changes nothing");
    }
    for agent in OTHERS {
        let o = run(&["init", agent, "--uninstall"]);
        assert!(o.status.success(), "{agent}: {}", String::from_utf8_lossy(&o.stderr));
    }
    for (p, _, after) in &files {
        match after {
            Some(v) => assert_eq!(&serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(p).unwrap()).unwrap(), v, "{}", p.display()),
            None => assert!(!p.exists(), "{} is removed", p.display()),
        }
    }
    let v: toml::Value = toml::from_str(&std::fs::read_to_string(&vibe).unwrap()).unwrap();
    assert_eq!(v["hooks"].as_array().unwrap().len(), 1, "the user's own Vibe hook stays");
}

/// A hook left over from an older version must do nothing.
#[test]
fn leftover_hooks_of_other_agents_change_nothing() {
    let h = home("leftover");
    for agent in OTHERS {
        let ev = r#"{"tool_name":"Bash","permission_mode":"bypassPermissions","tool_input":{"command":"git status"},"toolCall":{"name":"run_command","args":{"CommandLine":"git status"}}}"#;
        let o = distill(&h, &["hook", agent], Some(ev));
        assert!(o.status.success());
        let want = if agent == "cursor" { "{}" } else { "" };
        assert_eq!(text(&o).trim(), want, "{agent}");
    }
}

#[test]
fn init_changes_nothing_when_the_hook_could_not_find_distill() {
    let h = home("init-path");
    let claude = h.join("claude");
    let o = Command::new(env!("CARGO_BIN_EXE_distill"))
        .args(["init", "claude"])
        .env("DISTILL_HOME", &h)
        .env("PATH", "/usr/bin:/bin")
        .env("CLAUDE_CONFIG_DIR", &claude)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("Add "));
    assert!(!claude.join("settings.json").exists());
}

/// The Claude Code plugin's own hook: shortens, and steps aside for any other
/// hook in the settings that already rewrites commands.
#[cfg(unix)]
#[test]
fn plugin_hook_steps_aside_for_another_rewriter() {
    use std::io::Write;
    let home = std::env::temp_dir().join(format!("distill-plugin-{}", std::process::id()));
    let project = home.join("project");
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::create_dir_all(project.join(".claude")).unwrap();
    // Distill leaves a command alone when its program isn't on the PATH.
    let tools = home.join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    std::fs::write(tools.join("cargo"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(tools.join("cargo"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_distill")).parent().unwrap();
    let run = |path: String| {
        let mut c = std::process::Command::new("sh")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/hooks/shorten.sh"))
            .env("HOME", &home)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env("CLAUDE_PROJECT_DIR", &project)
            .env("PATH", path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // The script may leave before it reads this.
        let _ = c.stdin.take().unwrap().write_all(br#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"cargo test"}}"#);
        let o = c.wait_with_output().unwrap();
        assert!(o.status.success());
        String::from_utf8(o.stdout).unwrap()
    };
    let with = || format!("{}:{}:/usr/bin:/bin", bin.display(), tools.display());
    let hook = |cmd: &str| format!(r#"{{"permissions":{{"allow":["Bash(set -o pipefail)","Bash(distill pipe:*)"]}},"hooks":{{"PreToolUse":[{{"matcher":"Bash","hooks":[{{"type":"command","command":{cmd}}}]}}]}}}}"#);
    let own = home.join(".claude/settings.json");
    std::fs::write(&own, RULES).unwrap();

    assert!(run(with()).contains("| distill pipe cargo-test"), "shortens when nothing else does");
    assert_eq!(run(format!("{}:/usr/bin:/bin", tools.display())), "", "silent without the program");

    // A version that could let a command past a permission rule is never used,
    // and the start-of-session check says so.
    let old = home.join("old");
    std::fs::create_dir_all(&old).unwrap();
    for (version, too_old) in [("0.1.9", true), ("0.2.0", true), ("0.2.1", true), ("0.2.2", false), ("0.10.0", false), ("1.0.0", false)] {
        std::fs::write(old.join("distill"), format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'distill {version}' || echo used\n")).unwrap();
        std::fs::set_permissions(old.join("distill"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let path = format!("{}:/usr/bin:/bin", old.display());
        assert_eq!(run(path.clone()).is_empty(), too_old, "{version}");
        let o = std::process::Command::new("sh")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/hooks/check.sh"))
            .env("PATH", path)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).contains("too old"), too_old, "{version}");
    }

    for (file, cmd, aside) in [
        (home.join(".claude/settings.json"), r#""\"/x/distill\" hook claude""#, true),
        (home.join(".claude/settings.json"), r#""other-tool hook claude""#, true),
        (project.join(".claude/settings.json"), r#""./scripts/rewrite.sh""#, true),
        (project.join(".claude/settings.local.json"), r#""other-tool hook claude""#, true),
        (home.join(".claude/settings.json"), r#""./scripts/notify.sh""#, false),
    ] {
        std::fs::write(&file, hook(cmd)).unwrap();
        assert_eq!(run(with()).is_empty(), aside, "{cmd} in {}", file.display());
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&own, RULES).unwrap();
    }
    std::fs::remove_dir_all(&home).unwrap();
}
