---
"herdr-frontend": patch
---
The which-key popup opens 250 ms after a prefix or a held modifier, so a quick shortcut never flashes it, and closes 5 s after it opens if the shortcut isn't finished. The prefix still waits for its next key.
