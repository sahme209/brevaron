# Security and data handling

This page is for security reviewers and for teams working with sensitive data
(PHI, PII, credentials).

## What Brevaron does

Brevaron is a local command-line program. Claude Code calls it through a hook
before running a shell command. For known commands (git, test runners, builds,
linters, installers, search, file listings) the hook adds a filter behind the
command:

```
set -o pipefail; cargo test 2>&1 | brevaron pipe cargo-test
```

Claude Code checks and runs that line itself. `brevaron pipe` reads the output,
shortens it and prints the result, which is what the agent then reads.
Brevaron never runs a command.

## Data flow

```
Claude Code ──(command text)──> brevaron hook ──(same command + filter)──> Claude Code
Claude Code ──checks your rules, runs the command──> output ──> brevaron pipe
                         │
                         ├── prints shortened output ──> Claude Code ──> model provider
                         └── saves full output locally (optional, 7 days)
```

- **Network:** none. Brevaron opens no sockets, makes no HTTP calls, and has no
  telemetry, update checks, or crash reporting. You can verify this in the
  source. It starts no other programs.
- **What leaves the machine:** nothing from Brevaron. Claude Code sends command
  output to its model provider as it always does. Brevaron only makes that
  output shorter, so it reduces what is sent, but it does **not** detect or
  remove sensitive data. If a command prints PHI, the shortened output can
  still contain it.

## Data stored on disk

All data lives under `~/.local/share/brevaron/` (or `$XDG_DATA_HOME/brevaron`).

| File | Contents | Permissions | Retention |
|---|---|---|---|
| `store/<id>.log` | Full raw output of a shortened command | `0600` in a `0700` folder | 7 days (`retention_days`), then deleted |
| `stats.jsonl` | Per command: time, filter name, command name only (e.g. `git log`), exit code, token counts, project folder name | `0600` | 90 days |

- **No arguments are logged.** The savings log records `grep`, never `grep
  'patient name' file.csv`.
- Stored outputs are plain text, so they're protected by file permissions and
  by full-disk encryption (FileVault on macOS), not by Brevaron.

## Recommended settings for sensitive work

If you run commands that may print PHI or secrets, turn off local storage in
`~/.config/brevaron/config.toml`:

```toml
store = false        # don't keep full outputs on disk
```

To skip Brevaron for a single command, run `BREVARON_RAW=1 <command>`. To skip
it for a whole session, set `BREVARON_DISABLE=1`.

## Safety properties

- **It can't approve or run anything.** The hook never sends a decision, and
  `brevaron pipe` only reads text.
- **Your permission rules see the original command.** It stays in the line word for
  word, so Claude Code checks it against your allow, ask and deny rules, wherever they
  come from. We ran real Claude Code 2.1.358 with Brevaron's hook off and on, with a
  deny and an ask rule for `git push`, from five places (user settings, project
  settings, `--settings`, and both kinds of company-managed settings), and 28
  ways to write the command. No command that was stopped with the hook off ran with the hook on.
  Claude Code's own limits stay the same: a rule on `git push` doesn't
  stop `sh -c 'git push'`, with or without Brevaron.
- **It adds two allow rules, for its own part only:** `Bash(set -o pipefail)` and
  `Bash(brevaron pipe:*)`. `brevaron init claude` prints them, and `--uninstall`
  removes them.
- **Versions up to 0.2.1 had a hole here.** They wrapped the command in quotes, so
  some commands got past deny and ask rules. Update, and remove any allow rule for
  `distill run`.
- **Only Claude Code for now.** Hooks for other agents are off until the same
  test has been done in each of them. If an older hook is still installed there, it
  answers "no change".
- **It wraps conservatively.** It never wraps joined commands (`&&`, `;`), pipelines, redirects, `&`,
  subshells, command substitution, `sudo`, `eval`, multi-line scripts, shell
  functions or aliases, or commands asking for machine-readable output
  (`--json`, `--porcelain`, `-z`, `--format`, `-o json`). Servers, watchers
  and interactive tools (`docker compose up` without `-d`,
  `mvn spring-boot:run`, `aws configure`, `top`) and commands that print a
  response body or source code (`curl URL`, `prettier file.js`) are left
  alone; the test suite checks a list of these.
- **It keeps the exit code.** The command runs in the agent's own shell, folder and
  environment. Two things do change: error output is merged into normal output, and
  the output is no longer a terminal. If Brevaron hits an internal error, it prints
  the raw output.
- **Errors are kept.** Lines that look like errors, warnings, failures or
  stack traces are protected from removal. The test suite checks this on
  every fixture.
- **Repositories can't change it.** Filters inside a project folder are
  ignored unless the user enables `trust_project_filters`.

## Supply chain

- Written in Rust with no `unsafe` code in this project.
- Direct dependencies: `anyhow`, `clap`, `regex`, `serde`, `serde_json`,
  `toml`. All are widely used, and all versions are pinned in `Cargo.lock`.
- Every dependency is MIT, Apache-2.0 or Unlicense licensed.
- Every version in `Cargo.lock` was compared with the RustSec advisory database on
  2026-12-28: no open entries. Run `cargo audit` before each release:

  ```bash
  cargo install cargo-audit
  ```
  ```bash
  cargo audit
  ```

## Reporting a problem

Contact the maintainer directly, or open an issue in this repository.
