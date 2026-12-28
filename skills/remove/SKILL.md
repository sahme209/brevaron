---
name: remove
description: Removes the Distill program and the outputs it kept from this computer.
disable-model-invocation: true
---

# Remove Distill

1. Run `command -v distill` and `ls -d ~/.local/bin/distill ~/.local/share/distill ~/.config/distill 2>/dev/null` to see what is there.
2. Show the person that list and ask whether to delete it. `~/.local/share/distill` holds the full outputs Distill kept. `~/.config/distill` holds filters they may have written: ask about it separately.
3. After their yes, run `distill init claude --uninstall`, which takes the two allow rules and any Distill hook out of the settings. Then delete what they agreed to, and nothing else.
4. Tell them the last step is theirs: type `/plugin uninstall distill`.

If `distill` was installed with Rust, it is in `~/.cargo/bin`: use `cargo uninstall distill` instead of deleting the file.
