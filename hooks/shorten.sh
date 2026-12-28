#!/bin/sh
# Before a shell command runs, asks Brevaron whether its output can be shortened.
# It does nothing until the setup step has added the two rules Brevaron needs.
# This never downloads anything and never approves a command.

# No program yet: every command runs exactly as it was.
command -v brevaron >/dev/null 2>&1 || exit 0

# Someone else's hook in the settings already changes commands, or `brevaron init
# claude` put this same step there: leave it to that one. Same test as `brevaron init`.
for settings in "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json" \
  "${CLAUDE_PROJECT_DIR:-.}/.claude/settings.json" \
  "${CLAUDE_PROJECT_DIR:-.}/.claude/settings.local.json"; do
  if [ -r "$settings" ] && grep -Eq '"command"[^,}]*( hook claude|rewrite)' "$settings"; then
    exit 0
  fi
done

exec brevaron hook claude
