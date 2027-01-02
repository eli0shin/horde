# A Pi session as a chat

An experiment on iPhone, iPad and Android (map 218, tickets 223 and 224): a Pi session shown as
messages instead of its terminal. It's off until Chat View is turned on in Settings, or `chat_view` is
`true` in `settings.json` (`docs/settings.md`). The design is Eli's mockups (map 218, D3 and D5).
The desktop's is ticket 226.

## When a session can be a chat

Its Pi has the chat extension, which names itself in the terminal's `dotfiles.pi_chat` label. Such a
session opens as the chat. The two-part switch left of the machine's name goes to the terminal and
back, and the device remembers which one each session was left on. A session without the extension
has no switch and is its terminal, as before.

While the chat shows, the device isn't attached to the terminal and leaves its size alone. What's
typed or pasted goes in the message box, never to the terminal.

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

## Sending

- **Return** on the on-screen keyboard starts a new line, and the arrow sends. A hardware keyboard's
  Return sends, and its Shift+Return or Option+Return starts a new line.
- **While Pi works**, the button is Stop until something is written. A message sent then waits for
  Pi, as one typed in its terminal does. Esc stops Pi too.
- **Without a connection**, messages say "waiting to send" and go in order once it's back, or at the
  next launch. Each goes in once, however often the connection drops on the way.
- **A message for a session that ended** isn't sent to the one that took its terminal. It shows
  there with a choice: send it here, edit it, or delete it. When its terminal closed, it shows in
  that core's other chats. One that may have reached its session can only be deleted, so Pi never
  gets it twice.
- **Photos and files** come from the plus and the key bar's share and paste keys. They go to Pi's
  machine when the message does, as files sent to a terminal do (`docs/send-files.md`), and the
  message starts with their paths.
- A draft stays with its session, its files too.

## What stays on the device

The messages, and the small pictures that were on screen, are saved in the state folder's `chats/`
for every session read. A session read before opens at once from there, connected or not, and then
only what's missing is fetched: the newest messages first, and older ones after them. What a group
holds isn't saved. Before the first connection after a launch, the saved sessions are listed in the
Agents sidebar, the last one read first.

Drafts, messages that haven't gone and their files are in `chats/` too, and only there.

## How it's fetched

Horde asks the extension through herdr-core's `machine.exec`, which runs `curl` against the
extension's socket on Pi's machine. One request waits for news of the session on screen. Nothing is
asked while Horde is in the background or shows the terminal.

## Testing

`crates/model/tests/chat/protocol-examples.json` holds the protocol's examples, which the extension's
tests use too. Copy it from there, and never edit it by hand. `just snap mobile-chat --size 390x678`
draws the chat; `mobile-chat-group` and `mobile-chat-live` draw an open group and a reply coming in,
and `mobile-chat-draft` and `mobile-chat-waiting` a message being written and two that wait.
