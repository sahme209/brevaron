**Please update.** In v0.2.1 and earlier, with the hook on, some commands could get past your own `deny` and `ask` rules in Claude Code. We saw it with a rule on `git push` and commands such as `cd app && git push`, `git "push"` and `/usr/bin/git push`. This version fixes that.

### How to update

```bash
curl -fsSL https://raw.githubusercontent.com/sahme209/distill/main/install.sh | sh
distill init claude
```

Then restart Claude Code. If you have an allow rule for `distill run`, remove it.

### What changed

- Your command now stays in the line word for word, and Claude Code runs it and checks it against your rules. Distill only shortens what it prints. The hook never approves, refuses or asks.
- `distill init claude` adds two allow rules and shows them: `Bash(set -o pipefail)` and `Bash(distill pipe:*)`. Neither one allows a command of yours.
- `distill run` is gone.
- Joined commands such as `cd app && cargo test` are left alone.
- Commands in your `sandbox.excludedCommands` list are left alone.
- New: Distill also comes as a Claude Code plugin. See the README.

### Good to know

- Only Claude Code is supported for now. If you use Distill with another agent, run `distill init <agent> --uninstall`.
- Distill can't see an `excludedCommands` list passed only with `--settings`. A command on such a list then runs inside the sandbox instead of outside it, and it can run there without the question you would otherwise get. It is never let out of the sandbox.
- Tested with Claude Code 2.1.358.
