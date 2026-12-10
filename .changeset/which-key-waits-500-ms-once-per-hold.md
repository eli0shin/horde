---
"herdr-frontend": patch
---
The which-key popup opens 500 ms after a prefix or a held modifier, and shows at most once per hold: a shortcut pressed while Ctrl, Cmd or Alt stays down (ctrl-u, ctrl-d, …) hides it for the rest of that hold, so it no longer pops up again after each key. Letting go starts a new 500 ms; a prefix typed with the modifier held (ctrl-g) still shows its keys, even after such a shortcut.
