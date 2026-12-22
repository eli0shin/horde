---
"herdr-frontend": minor
---

Clicking a relative file link, such as `notes/plan.md:42`, opens the file in Neovim at that line. Horde looks for it in the folder the pane's program runs in, on the pane's machine. When there's no such file, a toast shows the path and folder it tried, and the program gets the click.
