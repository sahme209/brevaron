# Brevaron

> **This was called Distill until December 2026.** Same tool, new name. The
> `distill` command and your settings keep working: see
> [Coming from Distill](#coming-from-distill). Using Distill 0.2.1 or older?
> Please update: with the hook on, some commands could get past your own `deny`
> and `ask` rules.

**Lossless, error-safe output compression for AI coding agents.**

By [V19](https://visionxixlabs.com/personal?utm_source=brevaron&utm_campaign=readme), which checks the changes AI makes to your app, asks you before they go live, and helps you roll back.

AI coding agents such as Claude Code read every byte a shell command
prints, and they pay for it in tokens, context window, and attention. Most of
that output is noise: progress bars, `Compiling foo v1.2.3` ×200, 400 lines of
`test ... ok`, the same directory prefix on every `find` result, git's
`(use "git add <file>..." to ...)` hints.

Brevaron sits between the agent and the shell. Your agent runs the command as usual, and Brevaron strips the
noise, **keeps every error, warning, failure and stack frame**, and saves the
full output so the agent can pull back any part of it with one command.

```
$ cargo test          # 65 lines of raw output; this is what the agent sees instead
     Running unittests src/lib.rs
test … 41 passed (names collapsed)
test tests::cents_are_padded ... FAILED
---- tests::cents_are_padded stdout ----
thread 'tests::cents_are_padded' (351584) panicked at src/lib.rs:50:37:
assertion `left == right` failed
  left: 105
 right: 150
    tests::cents_are_padded
test result: FAILED. 41 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
error: test failed, to rerun pass `--lib`
[brevaron: -79% of ~752 tokens · full output: brevaron show 3fa9c1]
```

## Results

Measured with `brevaron bench fixtures` on 17 recorded outputs (15 real
captures, 2 hand-written in the same shape; see [fixtures/README.md](fixtures/README.md)):

| Fixture | Command | Tokens before | Tokens after | Saved | Error lines kept |
|---|---|---:|---:|---:|---:|
| cargo-build | `cargo build` | 534 | 35 | 93% | – |
| cargo-test-fail | `cargo test` | 752 | 158 | 79% | 5/5 |
| cargo-test-pass | `cargo test` | 389 | 18 | 95% | – |
| find-files | `find … -name "*.rs"` | 7,570 | 1,001 | 87% | – |
| git-log | `git log -n 25` | 8,036 | 1,765 | 78% | – |
| git-show | `git show <sha>` | 6,133 | 3,229 | 47% | – |
| git-status | `git status` | 173 | 44 | 75% | – |
| grep-recursive | `grep -rn "fn new" …` | 12,993 | 4,106 | 68% | – |
| jest-fail | `npx jest --verbose` | 1,161 | 336 | 71% | 4/4 |
| ls-long | `ls -la /opt/homebrew/bin` | 5,720 | 1,339 | 77% | – |
| make-fail | `make` (clang, 12 warnings, 3 errors) | 1,356 | 604 | 55% | 29/29 |
| npm-install | `npm install` | 553 | 73 | 87% | – |
| pip-install | `pip install …` | 1,179 | 134 | 89% | – |
| pytest-fail | `python -m pytest -v` | 3,246 | 323 | 90% | 8/8 |
| swift-build-fail | `swift build` | 2,702 | 713 | 74% | 10/10 |
| swift-error-flood | `swift test` (30 repeated errors) | 18,476 | 3,202 | 83% | 64/64 |
| swift-test-fail | `swift test` | 1,854 | 414 | 78% | 8/8 |
| **Total** | | **72,827** | **17,494** | **76%** | **128/128** |

- **Every error line survives.** The test suite fails if a single protected
  line goes missing from any fixture, so this can't silently regress.
- **Fast.** The hook decides in a median **11 ms** (p90 12 ms) per command,
  including process start, on an Apple-silicon Mac.
- Token counts are estimates. A real tokenizer takes too long to load inside
  a per-command hook, so Brevaron uses a BPE-shaped heuristic.
- **Shorter output isn't the same as a lower bill.** These numbers are about what
  a command prints. Most of what an AI reads in a session is something else, and
  it may take more or fewer steps when it reads less. We haven't measured
  Brevaron's effect on a bill, so we don't promise one.
- Diffs (`git show`) save the least on purpose: changed lines are signal, so
  Brevaron keeps every one. It removes plumbing headers, keeps one unchanged
  line around each change (what `git diff -U1` prints, with exact `@@` line
  numbers; pass `-U3` or `-W` yourself to get more), shortens long deleted
  runs, and budgets very long diffs.

## How it works

```mermaid
flowchart LR
  A[Agent wants to run<br/><code>cargo test</code>] --> H{brevaron hook}
  H -- "piped, redirected, joined,<br/>machine output, unknown program" --> R[Runs unchanged]
  H -- "known command" --> W["set -o pipefail; cargo test 2>&1 | brevaron pipe cargo-test"]
  W --> Q{Claude Code checks<br/>your rules on cargo test}
  Q --> X[Claude Code runs it<br/>exit code kept]
  X --> S[(Full output saved<br/>~/.local/share/brevaron)]
  X --> P[Filter pipeline]
  P --> O[Short output + footer<br/><code>brevaron show &lt;id&gt;</code>]
```

The pipeline, in order:

1. **Normalize**: strip ANSI colors and resolve `\r` progress bars to their final state.
2. **Protect**: mark error-like lines (`error`, `panicked`, `FAILED`, `Traceback`,
   `E   ` lines, `--> src/x.rs:3`, stack frames, …). Protected lines can't be
   dropped by rules or cut by the line budget.
3. **Process**: structural transforms. `grep_group` prints each file path once
   and caps matches per file. `path_group` prints the shared root once and
   lists files per directory.
4. **Replace / drop / collapse**: declarative regex rules from the filter's TOML.
   Collapse folds runs (or all occurrences) of a pattern into one summary line
   with a count.
5. **Dedupe and squeeze**: `same line (x40)`; collapse blank runs.
6. **Budget**: keep the head and tail, plus every protected line with one line of
   context around it. Each gap becomes an exact pointer:
   `… 84 lines omitted (brevaron show 3fa9c1 --lines 41-124)`.
7. **Pass-through check**: if the result isn't at least 10% smaller, the
   original output is shown unchanged, with no footer.

Brevaron **never loses output because of itself**. If a filter fails, the raw
output is printed, and the command's exit code is kept.

## What makes it different

| | Brevaron |
|---|---|
| **Runs your exact command** | Your command stays in the line word for word, and your agent runs it. Brevaron only reads what it prints. |
| **Error safety** | A checked guarantee: protected lines survive every rule and budget, and CI fails if a fixture loses one. |
| **Recall** | Every omitted span names its exact line range. `brevaron show <id> --lines A-B` or `--grep REGEX` fetches just that part. |
| **Prompt overhead** | None. No instruction file is added to `CLAUDE.md`/`AGENTS.md`; the footer explains itself the moment it appears. |
| **What it wraps** | Only one plain command it fully understands. Never joined commands (`cd app && cargo test`), pipelines, redirects, subshells, `sudo`, shell functions/aliases (in Claude Code, `rg` is a shell function!), servers, watchers, interactive tools, or `--json`/`--porcelain`/`-z`/`--format`/`-o json` output. |
| **Permissions** | The hook never approves, refuses or asks. Your command stays in the line unquoted, so Claude Code checks it against your own allow, ask and deny rules, including company rules and rules given at start. Tested in Claude Code 2.1.358; see [SECURITY.md](SECURITY.md). |
| **Network** | None. No telemetry, no update checks, no proxy. Brevaron starts no other programs. |
| **Filters** | 100% declarative TOML, built-ins included: 55 filters for 171 programs. Override any built-in by name, add your own in `~/.config/brevaron/filters/`, test them with `brevaron try` and `brevaron bench`. |
| **Repo trust** | Per-project filters (`.brevaron/filters.toml`) are opt-in, so a repository you clone can't decide what your agent sees. |
| **Escape hatch** | `BREVARON_RAW=1 <cmd>` for one command; `BREVARON_DISABLE=1` for a whole session. |

## Install

On a Mac or on Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/sahme209/brevaron/main/install.sh | sh
```

[The script](install.sh) is short, so you can read it first. It downloads a
ready-made program from this repository's
[releases](https://github.com/sahme209/brevaron/releases), stops if the checksum
doesn't match, and copies one file to `~/.local/bin`. It never uses `sudo` or
edits your shell files. On Windows, use it inside WSL.

Or build it yourself with Rust 1.87 or newer:

```bash
cargo install --git https://github.com/sahme209/brevaron
```

If your terminal then can't find `brevaron`, add the folder it was installed in
to your PATH (`~/.local/bin`, or `~/.cargo/bin` with Rust) and open a new one.
`brevaron init` checks this first and changes nothing until it works.

Hook it into Claude Code, then restart it:

```bash
brevaron init claude
```

This edits `~/.claude/settings.json` and keeps a backup next to it. It adds the
hook and two allow rules, and prints them:

| Rule | Why |
|---|---|
| `Bash(set -o pipefail)` | Keeps your command's exit code when its output goes through Brevaron |
| `Bash(brevaron pipe:*)` | Lets Brevaron shorten text. It can't run a command |

Neither rule allows your own commands. Without them Claude Code would ask about
Brevaron's part of the line each time, so the hook does nothing until both are
there (except in bypass permissions mode, which doesn't ask).

If you use Claude Code's sandbox, commands in your `excludedCommands` list are left
alone, because Claude Code only recognises them as written. Brevaron can't see a list
passed with the `--settings` flag: such a command then runs inside the sandbox, without
the question Claude Code would ask for running it outside. Put the list in a settings
file instead.

If another rewriting hook is installed, `init` refuses to stack on
top of it. Two hooks rewriting the same command fight each other. Remove the
other one first, or pass `--force`. `--print` shows the snippet without
writing anything.

**Other agents:** hooks for Codex, Copilot, Cursor, Gemini CLI, Droid, Trae, Vibe
and Antigravity are switched off in this version. Each one comes back when we have
shown in that agent that your rules still apply. `brevaron init <agent>
--uninstall` removes a hook from an older version.

Undo:

```bash
brevaron init claude --uninstall
```

### As a Claude Code plugin

```
/plugin install brevaron --marketplace sahme209/brevaron
/brevaron:setup
```

The first line adds the plugin. The second installs the program with the script
above, after asking you. The setup step also adds the two allow rules described above. The plugin runs two small scripts on your computer:
[one](hooks/check.sh) tells you at the start of a session if the program is
missing, and [one](hooks/shorten.sh) asks Brevaron whether a command's output can
be shortened. They send nothing anywhere and never approve a command. Without
the program, or if you already ran `brevaron init claude`, the plugin leaves
your commands alone. It also steps aside when a hook in your Claude Code
settings, or in the project's, already rewrites commands. It can't see a hook
that another plugin brings, so use only one plugin that rewrites commands.

To remove everything, type `/brevaron:remove`, then `/plugin uninstall brevaron`.

### Coming from Distill

Install Brevaron with the line above, then run `brevaron init claude` and restart
Claude Code. That swaps the old hook and its allow rule for the new ones.

- **If you do nothing,** your hook keeps working. The installer turns an existing
  `distill` of ours into a link to `brevaron`. It leaves another program with that
  name alone, and never adds `distill` where there was none.
- **Your files stay where they are.** Brevaron keeps using `~/.config/distill` and
  `~/.local/share/distill` if you have them, and `DISTILL_RAW`, `DISTILL_DISABLE`,
  `DISTILL_HOME` and `.distill/filters.toml` still count.
- **With the plugin,** add the new one with the two lines above, then type
  `/plugin uninstall distill`.
- **From 0.2.1 or older,** remove an allow rule for `distill run` if you have one:
  it allowed every command behind it. If you used Distill with another agent, run
  `brevaron init <agent> --uninstall`.

## Commands

| Command | What it does |
|---|---|
| `<cmd> 2>&1 \| brevaron pipe <filter>` | Shorten what a command prints (what the hook adds) |
| `brevaron show <id> [--lines A-B] [--grep RE] [--head N] [--tail N]` | Print stored full output, or a slice of it |
| `brevaron rewrite '<cmd>'` | Show what the hook would do with a command |
| `brevaron gain [--days N]` | Token savings in the terminal, by filter and by project |
| `brevaron report [-o file.html]` | Self-contained HTML savings report ([sample](docs/sample-report.html)) |
| `brevaron filters [--check FILE]` | List filters, or validate a filter file |
| `brevaron try -i out.txt [--exit N] -- '<cmd>'` | Shorten saved output as if the command had printed it |
| `brevaron bench <dir> [--compare DIR --label NAME]` | Benchmark a folder of fixtures, optionally against another tool's outputs; exits non-zero if an error line is lost |
| `brevaron init claude [--uninstall] [--print]` | Install or remove the hook and its two allow rules |

## Built-in filters

55 filters covering 171 programs. See them all with `brevaron filters`.

- **Git:** `status` · `log`/`reflog` · `diff`/`show` · `push/pull/fetch/clone` · `branch/tag/stash list`
- **Rust, Go, C/C++, Swift, Apple:** `cargo build/check/clippy/test/nextest` · `go test/build/vet` ·
  `make`/`cmake --build`/`ninja` · `gcc`/`clang`/`cc` · `ctest` · `swift build/test` · `xcodebuild`
- **JavaScript:** `npm/pnpm/yarn/bun install` · `jest`/`vitest`/`mocha`/`npm test` · `playwright test` ·
  `tsc`/`vite`/`next build` · `eslint`/`biome`/`oxlint` · `turbo`/`nx`/`lerna` · `deno test/check/lint`
- **Python:** `pytest` (incl. `python -m`, `uv run`, `poetry run`) · `pip`/`uv`/`poetry` install ·
  `ruff`/`flake8`/`pylint` · `mypy`/`pyright`/`ty` · `tox`/`nox`/`hatch` · `pre-commit`
- **JVM and .NET:** `mvn`/`mvnw` · `gradle`/`./gradlew` · `sbt` · `dotnet build/test/restore/publish`
- **Ruby, PHP, Elixir:** `rspec`/`rails test`/`rake test` · `rubocop` · `bundle install` · `phpunit`/`pest`/`paratest` ·
  `phpstan` · `composer install` · `mix compile/test`
- **Formatters (check mode only):** `prettier --check` · `black --check` · `ruff format --check` · `cargo fmt --check` · `gofmt -l` · …
- **Infra and cloud:** `terraform`/`tofu`/`terragrunt` plan/apply/init · `helm` · `pulumi` · `ansible-playbook` ·
  `docker build/pull/push` · `docker compose up -d/down` · `kubectl get/describe/apply/logs` · `aws`/`az`/`gcloud`/`gh` listings
- **System:** `rg`/`grep`/`git grep`/`ag`/`ack` · `ls`/`eza` · `find`/`fd` · `tree` · `curl -o` · `wget`/`rsync`/`scp` ·
  `ps`/`df`/`du`/`lsof` · `brew`/`apt`/`dnf` install · `systemctl status`

Writing your own takes a few lines of TOML: see [docs/FILTERS.md](docs/FILTERS.md).

## Configuration

`~/.config/brevaron/config.toml` (every key optional):

```toml
store = true                  # keep full outputs for `brevaron show`
retention_days = 7            # stored outputs are pruned after this
min_tokens = 80               # smaller outputs pass through untouched
max_lines = 120               # default line budget
disabled_filters = ["ls"]     # switch built-ins off by name
trust_project_filters = false # load .brevaron/filters.toml from repos
```

Stored outputs live in `~/.local/share/brevaron/store/`, readable only by you
(files 0600, folder 0700), and are deleted after `retention_days`. The savings
log records only command names (`git log`), never arguments. Stored outputs
hold whatever the commands printed, so if you work with PHI or secrets, set
`store = false`. See [SECURITY.md](SECURITY.md) for the full data-handling
details.

## Project layout

```
src/
  main.rs      CLI (clap)
  shell.rs     conservative command parser: what is safe to wrap
  filters.rs   TOML filter specs, loading, override order, matching
  engine.rs    the pipeline: normalize → protect → process → rules → budget
  pipe.rs      reads output on stdin, stores it, prints the short version
  hook.rs      the Claude Code hook: adds a filter behind a command
  permissions.rs  the two allow rules Brevaron needs for its own part of the line
  init.rs      installs and removes the hook and its rules
  config.rs    settings, folders, and the old Distill names
  store.rs     recall store, retention, stats log
  gain.rs      terminal and HTML savings reports
  tokens.rs    fast token estimator
filters/       built-in filter packs (embedded at compile time)
fixtures/      recorded command outputs used by `brevaron bench` and CI
tests/cli.rs   end-to-end tests against the real binary
docs/          design notes, filter guide, sample report
```

## Development

```bash
cargo test                     # unit + end-to-end tests, including the fixture benchmark
cargo clippy --all-targets
cargo run -- bench fixtures    # the results table above
```

## Roadmap

- Bring back hooks for other agents, one at a time, after showing in each that permission rules still apply
- Real-output fixtures for the JVM, .NET, Ruby, PHP and infra filters (today they are tested on matching rules only)
- Streaming mode for long-running commands (today, servers, watchers and unknown streaming commands are left alone)
- Optional exact token counts with a real tokenizer, outside the hook's hot path
- Community filter packs: `brevaron filters install <url>` with checksum pinning

## License

MIT. See [LICENSE](LICENSE).
