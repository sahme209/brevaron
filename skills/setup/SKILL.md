---
name: setup
description: Installs the Brevaron program on this computer, or checks that it works.
disable-model-invocation: true
---

# Set up Brevaron

Do these steps in order. Stop at the first problem and say what it is.

1. Run `brevaron --version`. If it prints a version, go to step 4. If the command isn't found, go on with step 2. (Brevaron was called Distill until 0.2.2; a `distill` command alone isn't enough.)
2. Tell the person what the installer does, then ask whether to go on: it downloads one ready-made program from Brevaron's own GitHub releases, stops if the checksum doesn't match, and copies that one file to `~/.local/bin`. If this tool is already there under its old name, `distill`, that file becomes a link to the new one. It never uses `sudo` and changes no settings by itself. It works on Mac and Linux, and on Windows inside WSL.
3. After their yes, run `sh "${CLAUDE_PLUGIN_ROOT}/install.sh"`. If it says that the terminal doesn't look in that folder yet, show the person the line it prints. They run it themselves and restart Claude Code.
4. Tell the person that Brevaron needs two allow rules in `~/.claude/settings.json`, and ask whether to add them: `Bash(set -o pipefail)`, which keeps a command's exit code, and `Bash(brevaron pipe:*)`, which only shortens text and can't run a command. Their own commands are still checked against their own rules. After their yes, run `brevaron init claude --rules-only`.
5. Look in `~/.claude/settings.json` for an allow rule that starts with `Bash(distill run`. An older version, called Distill, needed it, and it allowed every command behind it. If there is one, ask the person to remove it.
6. Run `brevaron rewrite 'git status'`. If it shows a new line, tell the person in one sentence that Brevaron is ready after they restart Claude Code. If not, show what it says.

Don't run `brevaron init claude` without `--rules-only`, even if the installer suggests it. This plugin already has the hook.
