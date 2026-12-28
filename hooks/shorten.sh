#!/bin/sh
# Before a shell command runs, asks Distill whether its output can be shortened.
# It does nothing until the setup step has added the two rules Distill needs.
# This never downloads anything and never approves a command.

# No program yet: every command runs exactly as it was.
command -v distill >/dev/null 2>&1 || exit 0

# `distill init claude` already put the same step in the settings: leave it to that one.
settings="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json"
if [ -r "$settings" ] && grep -Eq 'distill"?'"'"'? hook claude' "$settings"; then
  exit 0
fi

exec distill hook claude
