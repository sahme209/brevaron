# Design notes

## Goals, in priority order

1. **Never make the agent worse.** A wrong summary costs more than the tokens
   it saves: the agent retries, guesses, or misses the failing test. So errors
   are protected, uncertainty means pass-through, and the full output is
   always one command away.
2. **Never get in the way of a rule.** The person's allow, ask and deny rules
   must see the original command. If Brevaron can't be sure of that, it leaves
   the command alone.
3. **Be cheap.** The hook runs before *every* shell command, so it must decide
   in milliseconds and add nothing to the prompt.
4. **Be extensible without Rust.** Filters are data, not code.

## Key decisions

### Add a filter behind the command

Claude Code's `PreToolUse` hook can return `updatedInput`. Brevaron turns
`cargo test` into:

```
set -o pipefail; cargo test 2>&1 | brevaron pipe cargo-test
```

The original command stays in the line word for word, unquoted. Claude Code splits
the line and checks each part, so its own rule check sees `cargo test`, whatever
file or flag the rule came from. Brevaron doesn't read or judge anyone's rules.

Versions up to 0.2.1 wrapped the command in quotes (`distill run -- '…'`) and tried
to repeat the agent's rule check themselves. That can't be made complete:
Claude Code understands more spellings than a copy of it would, and rules can come
from places a hook can't see, such as command line flags. `distill run` is
gone for a second reason: an allow rule for it allowed every command behind it.

`set -o pipefail` keeps the exit code. Other ways to keep it (`$PIPESTATUS`,
groups) make Claude Code ask every time.

Brevaron's own two parts of the line need allow rules, which `init` adds and shows.
`brevaron pipe` only reads text, so allowing it allows no command.

One setting works differently. `sandbox.excludedCommands` names commands that run
outside Claude Code's sandbox, and it no longer matches once anything is added to the
line. Brevaron looks for that list in the settings files and leaves those commands
alone. A list passed with `--settings` is invisible to a hook. The command then stays
inside the sandbox, which can make it fail but gives it no extra access.

The hook never sends a decision. Hooks for other agents are off until the same thing
has been shown in each of them.

### Never change the command

Some tools get shorter output by adding flags (`pytest -q`, `jest --json`,
`git status --porcelain`). Brevaron doesn't. The agent and the user approved a
specific command; that is what runs. All shortening happens on the output,
and the full output is always one `brevaron show` away.

### Elide, don't drop

`drop` rules are for pure noise. For long runs that might matter (a deleted
file in a diff, passing output after a successful build) Brevaron uses
`elide` and `success_keep`, which leave an exact recall pointer in place of
what they remove. `fold_repeats` handles compiler error floods: identical
notes and code frames keep one copy with a count, and every unique
`file:line: error` stays.

### Conservative parsing (`shell.rs`)

The hook accepts a command only if it is a plain word list, optionally after
`VAR=value` assignments. Anything else is refused: `&&`, `||`,
`|`, `;`, `&`, `<`, `>`, `$(…)`, backticks, braces, comments, `sudo`,
`eval`, multi-line scripts.

Refusing pipelines is deliberate. When an agent writes `git log | head -20`, it
has already chosen how to shape the output, and inserting a filter in front of
`head` changes what `head` sees.

Joined commands are left alone for one more reason: a rule can name the whole line, as in
`Bash(cd app && git push*)`, and it would stop matching once anything is added.

The hook also checks that the program is a real executable on `PATH`. A shell
function such as `nvm` may have to change the shell it runs in, which a pipe
would prevent.

### Protected lines

A single case-insensitive regex marks lines that must survive: error words,
`error[E0308]`, `-->` compiler pointers, `^^^` carets, pytest `E   ` lines,
`at foo (file:12)` stack frames, "not found", "cannot", "unable to". Filters
can add patterns (`keep`), remove false positives (`unprotect`: `test
parse_error ... ok`), or switch protection off for data output where "error"
is just a word (`grep` results, file lists).

Protected lines bypass `drop` rules and the line budget. The budget keeps them
with one line of context, up to 3× the budget, so a flood of 10,000 warnings
still can't blow up the context. Every omitted span is marked with its exact
line range.

`brevaron bench` checks the guarantee: it lists each fixture's protected raw
lines and verifies that each one appears in the output. CI runs it.

### Line provenance

Every output line carries the number of the raw line it came from. That is
what makes `… 84 lines omitted (brevaron show 3fa9c1 --lines 41-124)` exact,
and it is why recall can return a slice instead of the whole log.

### Token estimation

Loading a real BPE vocabulary takes tens of milliseconds, which is too much
per command. `tokens.rs` counts words, digit groups, punctuation runs,
indentation and newlines the way BPE tokenizers tend to split them. Numbers are
always labelled as estimates (`~`).

### Storage

- `store/<id>.log`: raw bytes, 24-bit hex id, created with `create_new` so ids
  never collide silently.
- `stats.jsonl`: an append-only line per command. JSONL needs no database
  dependency, appends are atomic enough for single lines, and it's easy to
  inspect.
- The directory is mode 0700. Pruning runs at most every 6 hours, triggered by
  normal use, so there's no daemon.

### Fail-safe execution

`run.rs` captures stdout+stderr through one pipe (`{ cmd; } 2>&1`), so the
interleaving matches what the agent would have seen. If filtering fails for
any reason, the raw bytes are printed. Output above 64 MB is truncated in
memory; the command itself is never interrupted.

## Known limits

- Commands that stream forever (`tail -f`, dev servers, watch modes) aren't
  matched by built-ins, and `skip_if_args` excludes `-f`/`--follow`/`--watch`
  where needed. A filter that matched a streaming command would buffer its
  output until it exits.
- A shell function that shadows a real program with the same name (for
  example, a `git` wrapper function) is bypassed when wrapped.
- Token counts are estimates. Use them to compare, not to bill.
