---
name: remove
description: Removes the Brevaron program and the outputs it kept from this computer.
disable-model-invocation: true
---

# Remove Brevaron

1. Run `command -v brevaron` and `ls -ld ~/.local/bin/brevaron ~/.local/bin/distill ~/.local/share/brevaron ~/.config/brevaron 2>/dev/null` to see what is there. Leave `distill` out of the list unless it is a link to `brevaron`: another program has that name too.
2. Show the person that list and ask whether to delete it. `~/.local/share/brevaron` holds the full outputs Brevaron kept. `~/.config/brevaron` holds filters they may have written: ask about it separately. Someone who used this tool when it was called Distill may have these two folders under the name `distill`.
3. After their yes, run `brevaron init claude --uninstall`, which takes the two allow rules and any Brevaron hook out of the settings. Then delete what they agreed to, and nothing else.
4. Tell them the last step is theirs: type `/plugin uninstall brevaron`.

If `brevaron` was installed with Rust, it is in `~/.cargo/bin`: use `cargo uninstall brevaron` instead of deleting the file.
