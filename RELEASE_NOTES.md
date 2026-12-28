**Distill is now called Brevaron.** It is the same tool with a new name. Everything you set up as Distill keeps working.

### How to update

```bash
curl -fsSL https://raw.githubusercontent.com/sahme209/brevaron/main/install.sh | sh
brevaron init claude
```

Then restart Claude Code. This swaps the old hook and its allow rule for the new ones, and keeps a backup of your settings.

Coming from 0.2.1 or older? Please update now. In those versions, with the hook on, some commands could get past your own `deny` and `ask` rules. If you have an allow rule for `distill run`, remove it.

### What changed

- The command is `brevaron`. If you had `distill` from us, the installer turns it into a link to `brevaron`, so your old hook keeps working until you run `brevaron init claude`. It never touches another program called `distill`.
- Your settings and saved outputs stay in the folders you have. `DISTILL_RAW`, `DISTILL_DISABLE` and `DISTILL_HOME` still work.
- The Claude Code plugin is now `brevaron`. See the README.
- Fixed: `init` could make a private Claude Code settings file readable by other people on the same computer. It now keeps the file's permissions. If you share a computer and ran `distill init`, check yours with `ls -l ~/.claude/settings.json`; `chmod 600 ~/.claude/settings.json` makes it private again.
- Updated `serde_json` to 1.0.157, which closes three public security entries (RUSTSEC-2026-0649, 0650 and 0659). Distill 0.2.2 doesn't use the affected parts.

### Good to know

- Only Claude Code is supported for now. If you used Distill with another agent, run `brevaron init <agent> --uninstall`.
- Brevaron can't see an `excludedCommands` list passed only with `--settings`. A command on such a list then runs inside the sandbox instead of outside it, and it can run there without the question you would otherwise get. It is never let out of the sandbox.
- Claude Code itself doesn't look inside `sh -c '...'`, so a `deny` rule for `git push` doesn't stop `sh -c 'git push'`. That is the same with or without Brevaron, which leaves such commands unchanged.
- The files named `distill-…` below are the same program under its old name, for older installers. New installs don't need them.
