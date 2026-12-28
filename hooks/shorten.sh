#!/bin/sh
# Before a shell command runs, asks Distill whether its output can be shortened.
# It does nothing until the setup step has added the two rules Distill needs.
# This never downloads anything and never approves a command.

# No program yet: every command runs exactly as it was.
command -v distill >/dev/null 2>&1 || exit 0

# Versions before 0.2.2 can let a command past a deny or ask rule: never use them.
case "$(distill --version 2>/dev/null)" in
  "distill 0.0."* | "distill 0.1."* | "distill 0.2.0" | "distill 0.2.1" | "") exit 0 ;;
esac

# Someone else's hook in the settings already changes commands, or `distill init
# claude` put this same step there: leave it to that one. Same test as `distill init`.
for settings in "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json" \
  "${CLAUDE_PROJECT_DIR:-.}/.claude/settings.json" \
  "${CLAUDE_PROJECT_DIR:-.}/.claude/settings.local.json"; do
  if [ -r "$settings" ] && grep -Eq '"command"[^,}]*( hook claude|rewrite)' "$settings"; then
    exit 0
  fi
done

exec distill hook claude
