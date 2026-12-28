#!/bin/sh
# At the start of a session, says so when the Distill program isn't there or is too old.
if command -v distill >/dev/null 2>&1; then
  case "$(distill --version 2>/dev/null)" in
    "distill 0.0."* | "distill 0.1."* | "distill 0.2.0" | "distill 0.2.1" | "")
      echo '{"systemMessage":"This version of Distill is too old to be safe with your permission rules, so the plugin leaves your commands alone. Type /distill:setup to update it."}' ;;
  esac
  exit 0
fi
if [ -x "$HOME/.local/bin/distill" ]; then
  echo '{"systemMessage":"Distill is installed in ~/.local/bin, but your terminal does not look there. Your commands run as usual. Type /distill:setup to see the one line that fixes it."}'
else
  echo '{"systemMessage":"The Distill program is not installed yet, so your commands run as usual. Type /distill:setup to install it."}'
fi
exit 0
