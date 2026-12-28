#!/bin/sh
# At the start of a session, says so when the Distill program isn't there.
command -v distill >/dev/null 2>&1 && exit 0
if [ -x "$HOME/.local/bin/distill" ]; then
  echo '{"systemMessage":"Distill is installed in ~/.local/bin, but your terminal does not look there. Your commands run as usual. Type /distill:setup to see the one line that fixes it."}'
else
  echo '{"systemMessage":"The Distill program is not installed yet, so your commands run as usual. Type /distill:setup to install it."}'
fi
exit 0
