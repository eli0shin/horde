# A Pi session as a chat

An experiment (map 218, tickets 223, 224, 226 and 229): a Pi session shown as messages instead of
its terminal. The design is Eli's mockups (map 218, D3, D5 and D8).

## When a session can be a chat

Its Pi has the chat extension, which names itself in the terminal's `dotfiles.pi_chat` label. Such a
session has a two-part switch left of the machine's name, on every device, and that's the only way
to the chat and back: there is no setting. A session without the extension has no switch.

A session is its terminal until it's switched to the chat. The device remembers the sessions left on
their chat, whichever terminal they're in. So a new session in the same terminal is a terminal again,
and one resumed elsewhere is still a chat. Nothing is fetched for a session that was never switched.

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

On a desktop the messages are a column in the middle of the pane. The mouse selects text across
messages, and it's copied as in a terminal: on selecting it (`copy_on_select`), or with the copy key.
A right click opens the pane's menu.

## Sending

- **Return** on the on-screen keyboard starts a new line, and the arrow sends. A hardware keyboard's
  Return sends, and its Shift+Return or Option+Return starts a new line.
- **While Pi works**, the button is Stop until something is written. A message sent then waits for
  Pi, as one typed in its terminal does. Esc stops Pi too.
- **Without a connection**, messages say "waiting to send" and go in order once it's back, or at the
  next launch. Each goes in once, however often the connection drops on the way.
- **A message for a session that ended** isn't sent to the one that took its terminal. It shows in
  that one's chat with a choice: send it here, edit it, or delete it. When its terminal closed, it
  shows in that core's other chats. A toast names it when the session in its terminal isn't showing
  its chat, or the terminal closed. One that may have reached its session can only be deleted, so Pi
  never gets it twice.
- **Photos and files** come from the plus and the key bar's share and paste keys. They go to Pi's
  machine when the message does, as files sent to a terminal do (`docs/send-files.md`), and the
  message starts with their paths.
- **On a desktop** the message box has the keyboard whenever the chat is in use, and a click in the
  messages leaves it there. The plus opens the system's file dialog, and files can be dropped on the
  chat or pasted. A file already on Pi's machine isn't copied: the message has its own path.
- A draft stays with its session, its files too.
- **A session open in two panes** has one message box, in the pane in use. The other shows the same
  draft, and a click there moves the box to it.

## What stays on the device

The messages, and the small pictures that were on screen, are saved in the state folder's `chats/`
for every session read. A session read before opens at once from there, connected or not, and then
only what's missing is fetched: the newest messages first, and older ones after them. What a group
holds isn't saved. Before the first connection after a launch, the saved sessions are listed in the
Agents sidebar, the last one read first.

Drafts, messages that haven't gone and their files are in `chats/` too, and only there.

## How it's fetched

Horde asks the extension through herdr-core's `machine.exec`, which runs `curl` against the
extension's socket on Pi's machine. One request waits for news of the session on screen. With several
side by side it's the focused one's, as herdr-core runs at most 16 commands at once. The others are
asked about when they change, and every 2 seconds while their Pi works.

Nothing is asked while the phone's Horde is in the background. A desktop's goes on behind other
windows, where it may still be seen.

When another session finishes a turn, what it said is fetched and saved, so it's there when the
session is opened. That's only for sessions left on their chat and read on this device before. They
go one at a time, after what the session on screen waits for. Turns that ended without a connection
are caught up once it's back.

## Testing

`crates/model/tests/chat/protocol-examples.json` holds the protocol's examples, which the extension's
tests use too. Copy it from there, and never edit it by hand. `just snap mobile-chat --size 390x678`
draws the chat; `mobile-chat-group` and `mobile-chat-live` draw an open group and a reply coming in,
and `mobile-chat-draft` and `mobile-chat-waiting` a message being written and two that wait. The same
on a desktop are `shell-chat`, `shell-chat-group` and so on.
