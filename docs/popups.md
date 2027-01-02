# Popups: the palette, the pickers, dialogs and menus

The popups of `research/feature-inventory.md` §3, §9, §10, §11 and §12, as Horde draws
them. They share one frame and one list, so a popup is a row builder and a body, not a new
overlay. The machine popups are described in `docs/machines.md`.

## How a popup works

- **A popup holds the keyboard** while it's open (`docs/keys.md` "Modes").
- **A list is counted again** after every key, core news or control call, and before a click
  picks a row, so a tab or space made or closed elsewhere is reachable at once and a click picks
  the row drawn.
- **A pick that opens a prompt keeps the prompt's focus.**
- **Every prompt, confirm and menu draws the same way**, whichever feature opened it.

## Where the folders and PRs come from

- **Folders.** When the new-space picker opens, Horde asks the shown space's machine
  (`machine.exec`, `on` it when it's another machine, 5 s each) for `zoxide query -l`, the repos
  config (`sh -c 'cat "${XDG_CONFIG_HOME:-$HOME/.config}/repos/config.json"'`) and, on another
  machine, `sh -c 'printf %s "$HOME"'` for `~`. A lookup that fails or exits non-zero counts as
  empty. Nothing is walked, so the focused folder shows at once and the rest when they answer.
  The commands run in herdr-core's environment on that machine, as Ctrl+H/J/K/L's `nvim` does;
  Herdr app runs local ones in its own process with the person's login environment.
- **PRs.** From each Pi's `dotfiles.pi_pr_watch` label (trusted only while the terminal runs Pi):
  its `prs` (display names like `#1901` or `tool#7`) and `refs` (`owner/repo#N`). A Pi from
  before `refs` names its own repo's PRs `#N` only, so the space name's repo stands in. A
  `merge of #N` sha watch counts as that PR when nothing else is watched. No `gh` call is made:
  the mod reads labels only.

## Where the questions come from

The questions popup lists the open questions of every Pi session in the Agents list but a
worker: orchestrators and ordinary sessions alike (`dotfiles.pi_pr_watch`'s `questions`; hidden
machines left out, as the list leaves them). Each question belongs to its `store`, or to the
label's `orchestration` when it names none, as Pi labels from before ordinary sessions asked
don't; one with neither is left out. Their context comes from `pi-questions list` (whose
`orchestration` names the store), run with `machine.exec` (30 s) on each machine whose sessions have
a question without one, when the popup opens and when a new question arrives while it's open. A
list that takes longer leaves the context loading and is run again while the popup stays open; one
that fails otherwise says why in place of the context and is tried again the next time the popup
opens. A question that arrives while its machine's list is running waits for the next list. A send
runs `pi-questions answer <store> <id>` on the asking session's machine with the answer on stdin,
trimmed; one that exits non-zero puts the question back with its draft and raises "Your answer
wasn't sent" with the command's stderr. A question that leaves its label while it's on screen is
asked about with `pi-questions get <store> <id>`: withdrawn, it stays; answered elsewhere or
unreadable, it goes. Nothing here peeks the asking session or moves pane focus.

## The frame and the list

Every popup uses Herdr app's overlay frame: a box in the popover color with a 1 pt border, radius 8 and a shadow.

| Kind | Where | Behind it |
| --- | --- | --- |
| Dialog (prompt, confirm, keys help, settings) | centered | the window, dimmed 35% |
| Popup (pickers, palette) | centered across, `offset` from the top, at most a share of the window tall | nothing |
| Menu | at the last right-click, kept inside the window | nothing |

A press outside closes it (a right-click too); a press inside stays inside. A right-click on a
tab pill opens the tab menu; one on a pane opens the terminal menu, unless its
terminal takes right-clicks (`herdr.right-click=program`, Shift+right-click still opens it).
Either opens where the right-click was. The keyboard goes to
the popup's text field, or to the box itself when it has none (the Text field column below). A
popup without a field reads plain H/J/K/L as its arrows: J
and K move as ↓ and ↑ do, and H and L do what ← and → do, which is nothing in every popup today
(`docs/keys.md` "Modes"). One with a field types them.

The pickers, the palette, settings and the machine dialogs share one list: a column of every row
and group title, scrolling within a fixed most height (the palette's and the picker's 320
points, ten rows). The wheel and the trackpad scroll the viewport
and leave the cursor where it is; a list that fits doesn't scroll. When the cursor moves (a key),
the list opens or its query changes, the cursor's row scrolls into view, only as far as it must (a row that opens a group shows with its title), as Herdr app's
lists scroll; core news never scrolls it back. A press on a row picks it.

## Matching

Every typed filter but the keys help's uses Eli's matching (`cfg/mods/space-picker/match.js`):
each space-separated term must match, in any order, and a
term's letters match in order. The item's name counts first, then its other fields. Within a
field, a whole field beats a word start, which beats a match mid-word, which beats scattered
letters; shorter fields win; ties keep the list's order.

| Popup | Name | Other fields |
| --- | --- | --- |
| Space picker | the space's name | its branch, its folder (`~` for home), its machine |
| Picker | the tab's name | its space's name, its agents' programs |
| Palette | the command's title | its group, command name and keywords |

Herdr app's picker filters by substring and its palette by its own fuzzy score; Horde
uses Eli's matching for both.

A space's branch is the one its selected tab's focused terminal is on. Each live terminal's folder
is looked up with `git -C <folder> rev-parse --show-toplevel --abbrev-ref HEAD` through
`machine.exec` on the terminal's machine, once per machine and folder (the home folder on this
computer is never a checkout). The top it gives names an unnamed space (a worktree's own folder),
and stands until git answers for a folder the terminal moved to. A folder is looked up again only
when the answer could have changed, as Herdr app does: the terminal moved, a program in front of
its shell or an agent's working turn ended (a checkout, a commit), or, in a repo while the window
is in front, a minute went by.

The new-space picker and the PR finder keep their mods' own matching:

- **Folders** (`cfg/mods/new-space/folders.js`): every
  term must match the folder as shown (`~` for home), its letters in order. A term in the last
  segment beats one elsewhere, a segment start beats mid-word, shorter names win, ties keep the
  gathered order. A typed `/…`, `~` or `~/…` path is offered first, tagged "path".
- **PRs** (`cfg/mods/pr-finder/match.js`): terms split on
  whitespace and `#`, and every term must match one PR. A number matches the PR's number (exact,
  then a prefix, then inside it); a word matches the repo (its name exact, then its start, then
  anywhere in `owner/repo`, then its letters in order: "fmr" finds ffs-mono-repo). Rows rank by
  their best PR and keep the PRs that matched; ties keep the Agents list's order.

## The popups

| Popup | Keys | Size | Rows | Enter | Text field |
| --- | --- | --- | --- | --- | --- |
| Command palette | `cmd-shift-p` | 620 wide, 60 from the top, ≤ 0.85 | Empty: up to 5 recent commands, then every group (Tab, Pane, Space, Layout, Terminal, Agent, Window, App), each with its key (below). Typed: matches, best first, recent first among equals, each with its group. 10 show and the rest scroll; ↑/↓ stop at the ends; Page Up/Down move 10. | Runs it, remembered among the recent commands in the saved view. A command that needs a name asks in the prompt. | Yes |
| Tab and agent picker | `cmd-p` | 640 wide, 40 from the top, ≤ 0.8 | Spaces with an agent first (one that needs you first), each under its avatar (first emoji or letter, in the space's color, as the sidebar keeps it) and its tabs: status glyph (a spinner while working), name (semibold when shown), "needs you" / "finished", the agents' programs and "+N" sub-agents. Then "earlier: N quiet spaces ▾", then "new tab", "new space" and "new space on <machine>" per connected machine. 10 show. | Shows the tab; makes a tab or space. "earlier" unfolds and stays open. Ctrl+D closes the selected tab. | Yes |
| Space picker | `ctrl-g s` | 520 wide, 40 from the top, ≤ 0.6 | Number (1-9), status glyph, name (semibold when shown), machine when remote, "N tabs". Opens on the shown space, and goes back to it when the field empties. 12 show; the rest scroll. | Shows the space, on its first terminal tab when its selected tab is an agent's or the review's. | Yes |
| New space in a folder | `cmd-n`, `ctrl-g ctrl-s` | 640 wide, 40 from the top, ≤ 0.6; "New space" or "New space on <machine>" | The focused terminal's folder ("here"), then `zoxide query -l` in frecency order, then the `repos` config's paths zoxide hasn't seen ("repo"). Each row: the folder's name (semibold), its parent (dim, `~` for home) and its tag. 12 show; the rest scroll; "Loading folders…" until the lookups answer. | Makes a space there and shows it (`space.new {machine, folder}`). With nothing matching, where plain `space.new` starts; while loading with nothing matching, Enter waits. | Yes |
| PR finder | `ctrl-g f` | 620 wide, 40 from the top, ≤ 0.6; "Find a PR" | Agents watching a PR, in the Agents list's order, minus hidden machines. Each reads like an Agents row without status, jump label or time: icon, title, the space in its color, the ticket and "N workers" for an orchestrator, up to 3 matched PR chips and "+N", the machine; a live agent keeps its status edge. About 9 show; the rest scroll. Empty: "No agent is watching a PR" / "No agent watches a PR like that". | Focuses that agent (a click too). | Yes |
| Prompt | `f2`, `ctrl-g r`, `shift-f2`, the terminal menu's Rename | 380 wide dialog | "Rename tab" / "Rename space" / "Rename pane", a "Name" field holding the name, selected, and a hint ("empty: its number" / "empty: named after its folder" / "empty: unnamed"), Cancel and Save. A second rename closes it. | Saves the trimmed name; empty goes back to the automatic one (a pane: no name). | Yes |
| Confirm | `ctrl-g x`, closing a space's last tab | 380 wide dialog | "Close space?", "<name> — N tabs, M terminals", Cancel and Confirm. | Closes the space and ends its terminals. | No (no arrows: H/J/K/L do nothing) |
| Tab menu | right-click a tab | 200 wide menu | Rename, New tab, Close, each with its icon and key. | Runs the item. | No: J/K move |
| Terminal menu | right-click a pane, or the peek's terminal | 220 wide menu | Rename, Split right, Split down, Zoom; "Send right-clicks to pane" or "Use Herdr right-click menu"; "Send back to <parent>" for a sub-agent; Close pane. Pane items are left out for a terminal outside a tab, and always in the peek (`docs/review-and-peek.md`). | Runs the item on that pane, or the peeked terminal. | No: J/K move |
| Settings | `cmd-,`, `ctrl-g c` | 520 wide dialog | `settings.json`, `keys.json`, `programs.json` and the theme's file (when the theme came from the config folder's `themes/`, or the settings name one that isn't built in), each with its path; what is wrong with the files now; "Machines"; "Show the config folder". | Opens the file in a new tab running `$EDITOR`, else Neovim; the window follows the saved file. "Machines" opens the Machines dialog. The last row shows the config folder in Finder. | No: J/K move |
| Keys help | `cmd-/` | 640 × 520 dialog | `docs/keys.md` "Keys help". | — | Yes |
| Sort menu | the sidebar's sort button | under that button, in the sidebar's own frame | The sorts, the current one checked. | Sorts the Agents list. | No: J/K move |
| Agent-jump bar | `ctrl-;` | 360 × 32, 6 from the top (8 window points at least) | No rows: "JUMP", the labels it takes ("1–9 · 0 · a s d · Esc"), the letter typed so far; the sidebar's rows show their labels, bright (`docs/sidebar.md`). | No Enter: a whole label focuses its row. | No: letters are labels |
| Which key | 500 ms after a chord starts: a prefix (`ctrl-g`), or Cmd, Ctrl or Alt held alone; closes 5 s after it opens | 320 wide, the top right corner, at most the window tall | The keys so far, then a row per next key, or per run of keys that does one thing in turn (`1–9`, `!–)`, `h j k l`): the key, `➜`, its icon if the window has one, its title, or `+N keymaps` for a group; "esc close · backspace back" for a prefix (`docs/keys.md` "Which key"). Takes no keyboard. | — (the key runs it) | No |
| Copy mode's bar | `ctrl-g [` | 420 × 32, 6 from the top (8 window points at least) | No rows: COPY, VISUAL, VISUAL LINE or VISUAL BLOCK; the hints, the `/` prompt or the last message; the keys typed so far; the cursor's row of all rows. The cursor and selection draw in the terminal (`docs/keys.md` "Modes"). | Copies the selection and leaves; with none, leaves. | No: Vim keys |
| Machine filter | `ctrl-g /`, the sidebar's monitor button | 340 wide, 40 from the top, ≤ 0.5 | "All machines", this computer, each machine: a checkbox, "offline", the agent count, "⏎ only" on the cursor's row. J/K move too; Space or a click shows or hides one. | Shows only that machine (or all) and closes. | No: J/K move |
| Review on | `ctrl-g /` on the review | 340 wide, 40 from the top, ≤ 0.5 | This computer and each machine: its status dot, "offline" when it isn't up, a check on the machine whose review shows (the cursor starts there), "⏎ review" on the cursor's row (`docs/review-and-peek.md`). | Shows that machine's review, starting one there if none runs, and closes. | No: J/K move |
| Machines | the palette, the settings dialog's Machines row | 520 wide dialog | This computer and each machine: its line, hc version and what it needs run; "Add a machine". | Opens the machine's menu (Connect now, Copy <command>, Rename, Remove), or the add dialog. | No: J/K move (a machine's menu too) |
| Questions | `ctrl-g a` (`questions.open`), the Questions row at the top of the Agents list, a "? N" chip, a question's toast | 1056 wide (never wider than the window), 40 from the top, down to 40 from the bottom at most, the context taking the height; "Questions", "N open · Esc" | Every open question, grouped by the session that asked (its icon and name, as its Agents row has it), the group with the oldest question first and each oldest first: a yellow dot, the question, "draft" once an answer is started, its age. 230 tall at most, and on iPhone and iPad its first two questions, whole, with the session headers above them; the rest scroll. Under them the selected question: the context (CommonMark with tables, as rune-kit's Markdown draws it; scrolls) and an answer field growing to 8 lines. On iPhone, iPad and Android the popup fills the screen above the keyboard with the answer field always at its bottom, the empty space over it. The questions, the context, the reason and the answer are set in the terminal's font, size and weight (`font`, `font_size`, `font_style`, and the bold style for bold); code in the context is drawn as Pi draws it in the terminal, inline code purple and code blocks indented, neither on a background. `ctrl-g a` and the Questions row open on the oldest question, a chip on that session's oldest, a toast on its question; with none open, `ctrl-g a` opens on "No questions are waiting on you." and shows the first question that arrives. Ctrl+J/K move through the list, wrapping; a press on a row selects it. Ctrl+X clears the answer and sends nothing. On iPhone and iPad the answer field keeps the keys while a question shows: a tap anywhere in the popup, a question picked, an answer sent, the app back in the foreground, or the keyboard back leaves them there, and a key that finds the focus elsewhere goes to the answer. Drafts are kept per question until sent or the question goes. A question withdrawn while on screen stays, dimmed and struck through under its context, with "Withdrawn: <reason>" and its unsent draft read-only, until Ctrl+J/K or Esc. The context, and a withdrawn question's struck-through line, select and copy as a terminal's text does, and selecting or copying never touches the answer, which keeps the keyboard: a drag selects (across the context's blocks and into a withdrawn question too), a double-click a word, a triple-click a paragraph, letting go copies (`copy_on_select`), and `terminal.copy`'s key (`cmd-c`) copies, unless the answer has a selection of its own, which it copies instead. `mod.open:copy-mode`'s key (`ctrl-g [`) runs copy mode on them, as on a terminal, its cursor a block on the last line shown and its selection the terminal's: Vim's motions (`j` and `k` by line, a paragraph or a list item each one; `H`, `M`, `L` and the page keys by what the context shows, which scrolls with them), `v`, `V`, `ctrl-v` and `y`; a yank copies the text as drawn (a blank line between blocks) and leaves, and Esc drops the selection, else leaves, back on the answer. On iPhone and iPad a long press selects the word under the finger, with the terminal's blue handles and an edit menu of Copy and Select All; a tap on the text puts it away. | Sends the answer; the question leaves and the oldest left is selected; the popup closes when none are left. An empty answer sends nothing. | Yes |
| Picture | a click on a picture in a Pi session | the whole window, dimmed 85% | The picture ([Pictures](#pictures)). | — | No |
| Add a machine | the palette, the Machines dialog | 560 wide dialog | A `user@host` field over the ssh config's hosts not added yet, then "Add <typed>". A row says when it's connecting and what went wrong. | Adds the machine and stays open; copies `hc machine add <target>` when it needs a terminal. | Yes |

A key shown beside a command (the palette's rows, menu items, the keys help's first key) is its
prefix key when it has one, since Eli drives almost everything by his `ctrl-g` prefix: New tab
shows `ctrl-g t`, not `cmd-t`; Close tab `ctrl-g shift-q`; Rename tab `ctrl-g r`. A command with
no sequence shows its other key (Zoom pane: `cmd-shift-enter`). Only `global` and `layout:eli`
keys count. There is no command or key that resets the keys (`docs/keys.md`).
"Send right-clicks to pane" sets the terminal's `herdr.right-click=program` label, which Herdr
app reads too; "Use Herdr right-click menu" clears it. "Send back to <parent>" is
`terminal.park`: the terminal's `herdr.space` and `herdr.tab` labels are cleared, then keep is
turned off, then its pane goes (if it has one); the terminal keeps running under its parent.

The settings dialog lists files instead of editing values: Horde is set up by files
(`docs/settings.md`, `docs/keys.md`), and Herdr app's 880 pt settings window has no counterpart.
The editor runs as `/bin/sh -c 'exec ${EDITOR:-nvim} "$1"' sh <file>` on this computer: in the
shown space when it is this computer's, else the first of this computer's spaces, else a new one.

## Pictures

Clicking a picture in a Pi session opens the original over the window, not the small copy Pi draws
in the terminal. The session can run on any machine; the picture opens where it was clicked
([`cli.md`](cli.md#opening-pictures-where-you-are)).

- **Fitted.** All of the picture shows, 24 points from the window's edges at least. One smaller than
  that shows at a point for each of its pixels, never enlarged.
- **Zoom.** Cmd+scroll and, on the Mac, a pinch on the trackpad zoom about the pointer. The keys that zoom the
  window (`cmd-=`, `cmd--`, `cmd-0`) zoom the picture instead while it's open: in, out, and back to
  fitted. It goes from fitted to 8 times its pixels. Ctrl+scroll zooms too, and Linux has
  the zoom keys on Ctrl as well (`docs/keys.md` "On Linux"): Omarchy keeps Super with the scroll
  wheel, `=`, `-` and `0` for itself.
- **Moving around.** Zoomed in, a drag or a scroll moves the picture, no further than its edges.
- **The others.** ← and → show the previous and next picture of the whole session, each fitted, and
  stop at the first and the last.
- **Closing.** `q`, Esc, or a press outside the picture. Esc closes it zoomed in too.

"Loading the picture…" shows once a picture has taken half a second. One that can't be shown says
why, and is read again when the arrows come back to it.

On iPhone, iPad and Android a tap opens one, and fingers do the rest ([`ios.md`](ios.md#pictures),
[`android.md`](android.md#pictures)).

## Pane names

The terminal menu's Rename is Herdr app's `pane.rename` (since 0.1.17; read at 0.1.18). The name is
the pane's block `title` in the shared `herdr-app` document, written as Herdr app's `pane.rename`
writes it: trimmed, and an empty name
removes `title` rather than writing `""`. Each app reads a name the other one wrote, and the name
moves with its pane on swaps and drags. Herdr app shows pane names in its stock `pane` header mod
and gives them to mods (`panes()[].name`, `agents()[].pane_name`). Eli's layout has no pane
headers, and none of his mods read pane names (`feature-inventory.md` §5), so Horde shows
the name only in the rename prompt, as its starting value.

![the picker](images/shell-picker.png)

![the terminal menu](images/shell-terminal-menu.png)

![the new-space folder picker](images/shell-new-space.png)

![the PR finder](images/shell-pr-finder.png)

![the questions popup](images/shell-questions-popup.png)
