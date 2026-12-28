---
name: setup
description: Installs the Distill program on this computer, or checks that it works.
disable-model-invocation: true
---

# Set up Distill

Do these steps in order. Stop at the first problem and say what it is.

1. Run `distill --version`. If it prints a version, go to step 4.
2. Tell the person what the installer does, then ask whether to go on: it downloads one ready-made program from Distill's own GitHub releases, stops if the checksum doesn't match, and copies that one file to `~/.local/bin`. It never uses `sudo` and changes no settings. It works on Mac and Linux, and on Windows inside WSL.
3. After their yes, run `sh "${CLAUDE_PLUGIN_ROOT}/install.sh"`. If it says that the terminal doesn't look in that folder yet, show the person the line it prints. They run it themselves and restart Claude Code.
4. Run `distill rewrite 'cargo test'` and tell the person in one sentence that Distill is ready.

Don't run `distill init claude`, even if the installer suggests it. This plugin already does that part.
