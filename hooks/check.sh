#!/bin/sh
# At the start of a session, says so when the Brevaron program isn't there.
if command -v brevaron >/dev/null 2>&1; then
  exit 0
fi
if [ -x "$HOME/.local/bin/brevaron" ]; then
  echo '{"systemMessage":"Brevaron is installed in ~/.local/bin, but your terminal does not look there. Your commands run as usual. Type /brevaron:setup to see the one line that fixes it."}'
else
  echo '{"systemMessage":"The Brevaron program is not installed yet, so your commands run as usual. Type /brevaron:setup to install it."}'
fi
exit 0
