# Reading a Pi session as a chat

An experiment on iPhone, iPad and Android (map 218, ticket 223): a Pi session shown as messages
instead of its terminal. It's off until Chat View is turned on in Settings, or `chat_view` is
`true` in `settings.json` (`docs/settings.md`). The design is Eli's mockups (map 218, D3 and D5).
Sending from it is ticket 224, and the desktop's is ticket 226.

## When a session can be a chat

Its Pi has the chat extension, which names itself in the terminal's `dotfiles.pi_chat` label. Such a
session opens as the chat. The two-part switch left of the machine's name goes to the terminal and
back, and the device remembers which one each session was left on. A session without the extension
has no switch and is its terminal, as before.

While the chat shows, the device isn't attached to the terminal and leaves its size alone. Nothing
typed or pasted over the chat goes to the terminal.

## What it shows

- **Messages** in full, his in bubbles. A message of his over 20,000 characters is cut until "Show
  all of it" is tapped.
- **Activity as counts**, "2 commands, 5 reads". A tap opens the group where it is and loads what's
  in it.
- **Pictures** as small copies. A tap opens the original (`docs/ios.md` "Pictures").
- **What Pi does now**, after the last message: the reply as it's written, "Working 1m 48s", or one
  line with the error that stopped it, such as a usage limit.
- **What Pi asks only in its terminal**, such as the yes or no before a dangerous command, with a
  button that goes there. This is herdr-core's blocked status and its message. Pi's questions to
  Eli stay in the questions popup, and the chat says nothing about them.
- A button to the newest message, once he has scrolled up.

Holding a word selects it, with handles to drag and a menu to copy. Links open as they do in the
questions popup.

## What stays on the device

The messages, and the small pictures that were on screen, are saved in the state folder's `chats/`
for every session read. A session read before opens at once from there, connected or not, and then
only what's missing is fetched: the newest messages first, and older ones after them. What a group
holds isn't saved. Before the first connection after a launch, the saved sessions are listed in the
Agents sidebar, the last one read first.

## How it's fetched

Horde asks the extension through herdr-core's `machine.exec`, which runs `curl` against the
extension's socket on Pi's machine. One request waits for news of the session on screen. Nothing is
asked while Horde is in the background or shows the terminal.

## Testing

`crates/model/tests/chat/protocol-examples.json` holds the protocol's examples, which the extension's
tests use too. Copy it from there, and never edit it by hand. `just snap mobile-chat --size 390x678`
draws the chat; `mobile-chat-group` and `mobile-chat-live` draw an open group and a reply coming in.
