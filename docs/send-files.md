# Sending files to a terminal's machine

Ticket 078. Eli, December 2026: "I shouldn't feel the barrier of working on multiple machines."
When a terminal runs on another machine, getting an image or a file to an agent there is as easy
as on this one.

## Where a terminal runs

- **Desktop.** The app is connected to the local core, so a bare address (`t4`) runs on this
  computer, and another machine's terminals come as `devbox/t4`, relayed ones included
  (`docs/machines.md`).
- **iOS.** The app is connected to a Mac's core over SSH (`hc connect`), so nothing runs on the
  device: every terminal is on another machine, the Mac's own `t4` included.

## What a paste or a drop does

- **A terminal on this device** (desktop, bare address): copied or dropped files paste their
  paths, quoted for the shell, as Ghostty pastes them. An image alone is Ctrl+V for the program,
  which reads the clipboard itself, as in Herdr app. Nothing is sent.
- **A terminal on another machine:** each file is sent beside it first (below) and the paths it
  landed at there are pasted, in order, as one paste. An image alone goes as
  `herdr-paste-<nanoseconds>.png`, since the program there can't read this clipboard.

## On iOS

Every terminal is on another machine, so a paste or a pick always sends; the paths it pastes are
the machine's.

- **Paste** (the key bar's, the edit menu's, ⌘V on a hardware keyboard): the clipboard's text
  pastes as text, as before. A clipboard with no text sends its items: a copied photo, an image
  from a web page, files copied in Files. "Paste an image" (Ctrl+Shift+V) sends only an image,
  even when there's text too.
- **Share** (the key bar's box with an arrow out of it) opens a menu by the key, Photos or Files,
  then that picker, each presented with no animation:
  - Photos (`PHPickerViewController`, run outside the app, so it needs no access to the
    library): images and videos, as many as are picked, numbered as they're picked and sent in
    that order (its ordered selection). It hands over what the library has (its current
    representation), so an HEVC recording arrives as HEVC; the compatible one may convert it first.
    Photos still offers a HEIC photo as JPEG too, and that's the one read.
  - Files (`UIDocumentPickerViewController`, import mode): any files, as many as are picked,
    under their own names; Files' copies in the app are removed once read. An image among them
    goes by its extension, as a paste's image goes by its type.
- Each item is read as a file of the item's own type: not what Photos (its id in
  the library) or Files (its node for the file) add beside it. An image is read as PNG, JPEG,
  GIF or WebP when the item has one; else (HEIC, TIFF) it's made into a JPEG, since agents
  can't read the others. Any other file, a video included, goes as it is. Agents take frames from
  a video with `ffmpeg`, which reads the iPhone's HEVC.
- Pasting from another app needs the person's leave: iOS asks each time ("Allow Paste") unless
  Settings › Apps › Horde › Paste from Other Apps allows it. When iOS refuses, a toast
  says so ("Pasting from other apps isn't allowed") and where to allow it.
- An image over 8 MB is made a JPEG at lower qualities, then smaller, until it fits; agents
  scale images down anyway.
- A file goes under the item's own name, else the name of the copy iOS hands over, with the
  copy's extension when the name has none, and `herdr-paste-<nanoseconds>` with neither; an image made a JPEG ends in `.jpg`.
- The items of one paste go as one batch, in order. Items still
  being read when the app connects to another machine are dropped, never sent to the same
  address there. An upload under way when the app goes to the background carries on while the
  app keeps its core (`docs/ios.md` "Machines and connections"): back in time, its toast is
  still there, and paths that landed meanwhile are pasted once the pane has attached again.
  When the app lets the core go, an upload under way ends: its toast goes, and each of its files
  says it wasn't sent once the app is back. Items read in the background, or before the core
  has connected, go once the app is in front and connected.

## How a file gets there

herdr-core does the moving: Horde never dials another machine.

Every file goes in pieces of 256 KB. `terminal.put` puts the first beside the terminal, and
`machine.exec` on the terminal's machine adds each of the others to it (`cat >>`) and answers with
the size so far, which has to be what was sent. So a terminal on the connected core (`t4`, iOS's
usual case) and one on a machine the core added (`devbox/t4`) work alike.

- Each piece is its own call, so keys typed meanwhile go out between pieces on a slow SSH line, and
  each answer moves the progress on. A piece may take 2 minutes, so a weak cellular line doesn't
  fail one.
- The path is pasted once all of the file is there. A send that fails removes what came, unless the
  connection dropped: then that part stays until the terminal is removed.
- herdr-core has pieces of its own (`terminal.put_begin`, `put_chunk`, `put_finish`), about 2 seconds
  faster for 8 MB on a fast line. They take 8 MB at most, and the core deletes what came when the last
  piece never does, where a stopped send keeps it.

Where a file lands is the core's choice: a folder of the terminal's own,
`~/.local/state/herdr-core/<session>/files/<terminal>/<name>` on the terminal's machine. The
name is kept (so `.png` stays `.png`), and a name already there gets a suffix (`shot-2.png`).
The folder goes when the terminal is removed: it outlives a killed program and goes with
`hc rm`.

## Limits and what shows

- No limit on a file's size. A file is read from disk as it's sent, never held whole.
  (Android holds it when the app it's picked from streams it instead of handing over a file.)
- An upload that has gone on for half a second shows an in-app toast, "Sending shot.png to
  devbox" (or "Sending 3 files to devbox"), with how far it got in plain numbers ("1.5 of
  6.4 MB", or KB under a megabyte). It stays until the upload ends, and then goes. A quicker
  upload is pasted before that, with no toast. A click puts the toast away early; the upload
  goes on.
- **Stop**, on that toast, ends the upload once the piece on its way is there. Eli, December 2026:
  "don't remove what was already sent and still paste paths for any full files that were sent". So
  the unfinished file's part stays on the machine, under the file's name, and its path isn't pasted.
  `ffmpeg` can't open that part of an iPhone's recording: a `.mov` has its index at the end.
- A file that can't be sent says why in an error toast ("Couldn't send photos to devbox" over
  "It's a folder"; or a file that can't be read, the core's reason, a dropped
  connection), one toast for each file. The files that did land are still pasted.
- No native notification and no sound, as everywhere (`AGENTS.md`).

## Why a video isn't made smaller first

Ticket 214 compared sending a screen recording as it is with converting it on the phone. Eli's
recordings are about 14.5 MB for 45 seconds. Fitting 3 minutes in 8 MB leaves 0.37 Mbit/s, and
small text already broke up at 0.6 Mbit/s in H.264. As it is, simulated lines took this long
(those marked * are worked out, not timed):

| Recording | Size | 100 Mbit/s | 5 Mbit/s up | 1 Mbit/s up |
|---|---|---|---|---|
| 15 s | 4.8 MB | 3 s | 14 s | 58 s |
| 45 s | 14.5 MB | 10 s | 43 s | 2 min 55 s |
| 1 min | 19 MB | 13 s | 57 s | 4 min* |
| 3 min | 58 MB | 39 s | 3 min 43 s | 12 min* |
