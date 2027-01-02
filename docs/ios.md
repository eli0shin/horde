# iPhone and iPad

Horde on iOS and iPadOS: the same app and Rune views as the desktop, in a UIKit app of
its own, connected to herdr-core on a machine over SSH. Ticket 075 builds it on Eli's
decisions from ticket 073 (`docs/research/ios.md`, `prototypes/ios/`).

The display link runs only while Rune has something to draw; news from the core or a timer wakes
it.

The device doesn't dim or lock itself while Horde is in front, Settings included. The power button
still locks it, and it sleeps as usual once Horde isn't in front.

## Screens

The terminal and the Agents list look as on the desktop; the rest follows in later PRs from
Eli's design decision (ticket 075, "Eli's design decision after reviewing PR #113's
prototype"). The app draws the desktop's shell inside the safe area and above the on-screen
keyboard, and **the keyboard resizes the terminal**, as in any app. With the keyboard down the
terminal runs into the bottom inset, to the screen's rounded corners. It never shows "This
computer": nothing runs on the device, so the core's own machine goes by the name it was added
under.

**The Agents sidebar's header** has no "Agents" title: the
desktop's machine filter and sort buttons, then Spaces and Settings, each a finger's target, in
the desktop's terminal icon style. Spaces is the desktop's space picker, floating in the middle
on iPad, and on iPhone across the screen inside the safe area, never behind the keyboard, with
a Done button.

**Settings** are native UIKit, dark, a floating window in the middle of the screen on iPad (a form sheet) and
full screen on iPhone. They're the one place UIKit's own transitions run (the sheet's slide, a
page's push), as Eli asked for standard iOS navigation there; everything Rune draws still
changes in one frame. The palette's and cmd-,'s Settings and Machines open them too, in place of
the desktop's popups:
- **Settings**: Font (the family in use, a page of its own), Font Size (a stepper, half points
  from 8 to 32; a pinch on a terminal too), Agent Finished (a switch for the "<name> finished"
  toasts, `docs/attention.md`), Machines, Logs, and Chat View (an experiment, off by default,
  `docs/chat.md`).
- **Font**: the families to pick from, SF Mono's and those of the files picked in Files, the one
  in use checked, and Add from Files….
- **Machines**: the saved machines, each with its status dot (green is connected, orange is being
  connected to, gray isn't being tried), address and connection's status;
  a tap connects (or reconnects), the info button edits it, a swipe deletes it. Add Machine.
  The machines the connected core relays, listed under "Through MacBook" (they're added on that
  machine, never here). This device's setup command and public key, to copy.
- **A machine's form**: Name, User, Host and Port, with Cancel and Add, or Save and Delete
  Machine when editing. A machine moved to another host or port forgets its pinned host key.
  The machine connected to reconnects when its user, host or port changes (a rename keeps the
  session), and deleting it disconnects.
- `HORDE_IOS_OPEN=settings|font|machines|add-machine` (in the simulator,
  `SIMCTL_CHILD_HORDE_IOS_OPEN`) opens that page at launch, for screenshots.

**The Agents sidebar**:
- **The sidebar button**, at the tab strip's start, opens and closes it, as ctrl-b does: a
  terminal-style button in the theme's blue, three lines, the top one longest. It stays put
  while the pills beside it scroll.
- **A swipe in from the screen's left edge** opens it (only while it's closed and no touch
  selection is up, so a selection's handle at the edge still drags).
- **A swipe to the left across it** closes it, in every layout.
- **iPad landscape** keeps the desktop's layout: the sidebar pushes the terminal aside.
- **iPhone, in every orientation, and iPad portrait**: the sidebar is a drawer over the
  terminal, which keeps its size. A tap or a swipe to the left beside it closes
  it too, and so does opening an agent from it: a row, a sub-agent's row (its peek), or any
  jump key's pick, the agent already focused included. It opens and closes in one
  frame.

**The tab strip**: tabs that don't fit keep their width, and a finger's swipe
across them, from a pill or between two, scrolls them and flings them on with Rune's touch
momentum, the same wherever it starts; a finger landing on the strip stops it. A tap shows a
tab and a double tap renames it. A press held half a second holds the tab:
moved, it drags the tab, let go over another pill to move it to that one's place; let go where
it landed, it opens the tab's menu there. The iPad's pointer drags and right-clicks as on the
desktop. The tab shown scrolls into view in the frame it shows.

**iPhone Duo** keeps a strip of the screen for its clock and battery, and Horde uses it (ticket 163, Eli's
mockups). The layout follows the phone as it opens, closes and turns, from where iOS 27.1 puts bars of its own.
- **The strip at the side** (closed, open in landscape, and in Split View, on whichever side iOS puts it): the key bar
  is a column in the strip, centered under the clock and as wide as the battery's ring, and nothing is at the bottom.
  The terminal takes the bar's lines and widens up to the column. The keyboard button is at the bottom and stays put;
  the keys go up from it in the bottom bar's order, the bar's leftmost lowest. Keys that don't fit carry on up behind
  the battery and clock, which iOS draws over them, to the top of the screen, with no cut-off. Dragging down brings
  them out, until the topmost is 15 points below the battery (ticket 168). Open in landscape with the keyboard down
  they stand a little further apart, so the top one touches the battery. With the arrow for location showing, iOS draws
  the battery about 10 points lower. The column stands on the on-screen keyboard while it's up, and goes back to its
  first keys whenever the keyboard comes or goes. It stays the same size at every zoom, as the strip does. A hardware
  keyboard hides it, and the terminal keeps its width.
- **The strip along the top** (open in portrait): the top bar is centered on the clock's line, the machine's name just
  left of the time, and the terminal starts right below it. The key bar stays at the bottom.
- **Half folded, with the hinge across the screen and the keyboard up**: the terminal takes the whole top half, down to
  the hinge, and the key bar stands on the keyboard, on the bottom half (ticket 206). With the keyboard away the
  terminal takes the whole screen. iOS reports the keyboard as the whole bottom half, however tall it is, and leaves
  the space over it to the app. Hordex and Apple's keyboard are both 396 points tall there, and Apple's 445 with its
  suggestions, in Pi's prompt; another height is known once that keyboard has been put away. An accessory view of the
  keyboard's doesn't help: iOS puts it over the hinge. Horde never reloads the keyboard to ask for its height, since
  Hordex ends a dictation when its keyboard is replaced.
- **The screen's rounded corners hide no characters**: the terminal, the tab bar and the popups stay clear of the ones
  beside them, with as little blank space as that takes. The sharp corners along the closed phone's hinge get none,
  Eli decided (ticket 171).
- **The terminal makes no room for the clock** or the blur iOS draws behind it: text there is fine, Eli decided
  (ticket 163).

## Keys

- **A hardware keyboard is the desktop's keymap, unchanged.** Each key is the key macOS would
  give: ⌘ as `cmd`, Control as `ctrl`, Option as `alt`, the character the key types unmodified,
  and where the key sits for the kitty protocol. So ctrl-b, ctrl-; and the jump keys, the ctrl-g
  prefix and its keys (t, v, h, q, …) and the ⌘ keys work as on the Mac, and the default
  `keys.json` is the Mac's. Keys arrive with or without the on-screen keyboard.
- **Escape is the key bar's**, and a hardware keyboard's Esc key. Nothing else stands in for it.
- **The on-screen keyboard** comes up when a terminal is tapped or a text field is focused, and
  types with nothing corrected (except in Pi's prompt, the answer to a question and the message in a chat), capitalized or made smart. Return, Backspace and Tab type their
  keys. Its Shift is a case key: a capital or a shifted US symbol (`:`, `!`) goes as Shift with the
  key it's on, as a hardware keyboard's does (under the kitty protocol, `A` is Shift+A, not a);
  Shift on Return, Tab, the arrows and End is the key bar's.
- **Holding the space bar and dragging moves the cursor** in Pi's prompt, the answer to a question and the message in a chat, with Hordex
  and with Apple's keyboard (ticket 209). In Pi's prompt it goes as presses of Left and Right, and what's typed next goes
  in at the cursor however far behind Pi is.
  - It goes to every line of the prompt. An extension of Eli's in Pi (`prompt-text.ts`, in his dotfiles) says what's
    around the cursor, and one from before 2026-12-31 says it of the cursor's line only. A drag stays in that line until
    that Pi is reloaded.
  - Up and Down are never pressed for it: they can swap the prompt for an earlier one.
  - Only a finger going more up or down than sideways changes rows: a thumb's arc drifts enough to cross one, and so does
    its turn from up or down to sideways. Apple's keyboard leaves that to the app, and Hordex decides it itself
    (ticket 215).
  - A shell and any other program get no drag: they don't say what their text is, so the keyboard has none to move in.
- **A held hardware key repeats** after macOS's delay and at its rate (UIKit sends one press and
  no repeats), as on the desktop.
- **The key bar** stays under a terminal, on the on-screen
  keyboard while it's up, in the keyboard's own dark look: esc, ctrl, opt, cmd, the prefix (⌃G),
  tab, shift, end, the arrows (← ↑ ↓ →), paste and share (paste and share are Lucide icons: a
  clipboard, a box with an arrow out of it). A single tap on a modifier applies it to the next key, and the
  key stays lit in system blue until that key is sent; a double tap latches it, filled blue,
  until it's tapped again (double-tap ctrl, then type `a s t` for ctrl-a ctrl-s ctrl-t). The
  prefix sends ctrl-g before its key. Shift is one of them, the desktop's Shift: a letter or
  symbol the keyboard types becomes what it types with Shift on a US layout (`A`, `!`), and
  Shift+Tab, Shift+Return, Shift+End and Shift with the arrows encode as the program's keyboard
  modes ask. End sends the End key. Esc, tab, end, the arrows and what the keyboard types carry
  them. Paste pastes the clipboard into the terminal: its text, else its images and files, sent
  to the terminal's machine and their paths there pasted (`docs/send-files.md` "On iOS"). Share
  opens a menu of Photos or Files, then that picker; what's picked is sent the same way.
  A lit or latched modifier shows the which-key popup 500 ms after the first tap, for 5 s, in the top right corner clear of
  the safe area: ⌃G lists `ctrl-g`'s next keys (with ctrl, opt, cmd or shift lit too, the
  ones that modifier sends), ctrl, opt or cmd their keys; the key that spends
  it, or the tap that turns it off, closes it (`docs/keys.md` "Which key"). A hardware keyboard's
  held modifiers show it as on the desktop.
- **The bar is the same on iPhone and iPad.** Its keys, paste and share scroll sideways under a
  swipe where they don't fit (a swipe presses nothing), and a keyboard button pinned on the
  right, outside the scroll, puts the keyboard away (a down arrow) or brings it up (a keyboard),
  giving the terminal the keyboard's rows back or taking them. The bar stays under a terminal
  either way, its keys working without the keyboard, and with the keyboard down its tray runs
  into the bottom inset, its keys above the home indicator. Toasts stand above the key bar, the
  keyboard and the safe area, so they never cover a key.
- **A hardware keyboard hides the key bar**, on iPhone and iPad alike, and the terminal gets its
  rows: the keyboard's own keys do what the bar's would. When the last one goes away the bar comes back as it was, the
  on-screen keyboard up if it was wanted: the system putting it away for a hardware keyboard
  isn't the person putting it away.
- **The keyboard's own dismiss key** puts it away for good: the app stops asking for it until a
  terminal is tapped again, and a text field that had the focus keeps it away until the next
  tap or another focus (scrolling the list behind it leaves it away).
- **Turning, opening or closing the phone leaves the keyboard as it was**, up or down (ticket 205). iOS takes it away
  and brings it back about a second later, as in any app, and says nothing that tells this from the person putting it
  away, except that the window was about to change. So a keyboard that goes then counts as put away only if it isn't
  back within 3 seconds. Closing it any sooner ends a Hordex dictation: Hordex hands over the words once its keyboard
  is back.

## Touch

- A tap presses (a row, a button, a pane, which it focuses). A short tap on a terminal brings
  up the keyboard, and a program tracking the mouse hears it as a left click at that cell (Pi's
  message groups open on a tap). The app keeps only long presses (the touch selection), drags
  (scrolling) and taps on links for itself.
- **A tap on a link opens it on the iPhone or iPad**, never on the machine the terminal runs on
  (`docs/research/open-links-where-clicked.md`). The URLs it takes are the ones the device
  opens: `http:`, `https:` and `mailto:`. On an OSC 8 link to one (Pi's
  links) the program never hears the tap, whatever it does with the mouse, so Pi can't open it
  on the Mac.
  On a URL in the text, the same, but only when the program leaves the mouse: in Pi or Neovim a
  tap on plain text stays the program's click. The keyboard stays as it was, and the second tap
  of a double tap opens nothing more. The device opens no other scheme (`ssh:`, `tel:`), so a tap
  there, or on a path in the text, is a tap as anywhere else: the keyboard comes up as for any
  tap. A long press on a link selects, as anywhere, which is how to reach the
  text under it.
- **A tap on an OSC 8 `file:` link, or one to a path, opens the file in Neovim**, on the machine the terminal runs
  on: in a new tab after the terminal's own on iPhone, in a split to its right on iPad. The
  program hears the tap only when a path names no file.
- **Cmd-click** from an iPad's keyboard and pointer opens links too. The core is always another
  machine's here: a path found there never goes to the device's opener.
- **Scrolling is the desktop's**: a finger dragging on a terminal scrolls it as the trackpad does,
  pixel by pixel into its history, or the program's when it takes the wheel, and a flick coasts
  on with iOS's momentum (UIScrollView's normal deceleration, 0.998 a millisecond); a flick that
  catches a coasting one goes faster, so long scrollback is quick to cross. Two fingers do the
  same. Lists scroll under the finger.
- **A long press on a terminal selects** the word under the finger, with iOS's blue handles at
  its ends to drag, and the edit menu over it: Copy (to the clipboard), Paste, Select All, and
  More…, which opens the terminal's own menu (rename, split, zoom). A tap puts it away. The
  keyboard stays as it was: putting it away would move the terminal and the selection with it,
  so only the key bar's keyboard button does.
  The selection ends once none of its text is left, as when the keyboard comes up over a program that fills the
  screen, such as Pi, and takes its top lines. It also ends when a key is typed.
  While a finger drags either end, iOS's own magnifier (`UITextLoupeSession`) shows the text at that
  end above the finger; the iPad's pointer covers nothing, so it gets none. iOS always puts it about 75
  points above the text, so on the terminal's top rows it's partly or wholly off the screen, as in
  Apple's own text views.
- **A long press on the questions popup's text** (the context or the question) selects the word
  under the finger the same way, with the handles, their magnifier and an edit menu of Copy and Select All; a tap
  on the text puts it away, and the answer keeps its draft.
- The iPad's pointer (trackpad or mouse) is a mouse, as on the desktop: a drag on a terminal
  selects, a right-click opens the terminal's menu, and the trackpad's two fingers and a mouse
  wheel scroll. A plain
  click on an OSC 8 link in a program tracking the mouse opens it on the device, as a desktop
  does for a terminal on another machine.
- A pinch changes the terminal font size.
- On iOS the Agents list's machine filter and sort buttons are 44 points wide, a finger's
  target.

## Pictures

A tap on a picture in a Pi session opens the original over Horde, whichever machine the session runs on
([`popups.md`](popups.md#pictures)).

- **Fitted** to the whole screen, edge to edge, behind the clock, the iPhone Duo's strip and the home indicator, Eli
  decided. Zoomed in it can cover all of the screen. Only the close button stays clear of them.
  iOS keeps a finger that lands on the battery to itself.
- **A pinch zooms**, about what's between the fingers, from fitted to 8 times its pixels, and two fingers moving
  together move it. Zoomed in, one finger moves it, no further than its edges.
- **A swipe** left or right shows the next or previous picture, as soon as the finger has gone 40 points. Zoomed in, a
  finger only moves the picture: pinch back to fitted to swipe.
- **iOS's own close button**, in glass from iOS 26, is in the top left corner. A tap anywhere else, or a finger held
  still, does nothing.
- **The on-screen keyboard** goes away while a picture shows and is back after it, as it was. The tap that opens a
  picture doesn't bring it up: no tap on a picture does, in a program that hears taps.
- A hardware keyboard's keys, and an iPad's trackpad and mouse, do what they do on the desktop.

## Machines and connections

- The app starts with no machines; nothing about Eli's machines is in the source. A machine has
  a name (it defaults to the host's first label) and `user@host` or `user@host:port`, and the
  list is the state folder's `machines.json`.
- The app makes its own SSH key (Ed25519, from the system's random source) on first launch and
  keeps it in its container. Settings show the public key and the command that adds it to a
  machine's `~/.ssh/authorized_keys`, run there once, as Herdr app does.
- Connecting to a machine connects to its core: SSH runs `hc connect` there, found where
  herdr-core's installers put it, else through the login shell, and the protocol runs
  over that channel as it does over the socket (`core:schema/README.md` "Connecting"). A machine
  in `machines.json` may set `"command"` to run something else (an `hc` elsewhere, an isolated
  core for testing). Terminals stay on the cores.
- The machine's host key is trusted on the first connect and pinned in `machines.json`; a
  changed key fails the connect with a message saying so.
- **Relayed or direct.** The core connected to shows the machines it has added (devbox relayed
  by MacBook), as on the desktop. A machine added here is reached directly, so it stays
  reachable while the machine that relays it sleeps: connect to its core instead. The app is
  connected to one core at a time, the last one picked, and reconnects to it at launch.
- **Another machine when the chosen one can't be reached.** After 5 s in front without a working
  connection, the app also connects to the other saved machines, all at once, and goes over to the
  first that answers unless the chosen one is back before. Measured drops recover in up to 3.4 s
  (`docs/research/durable-transport.md` §10). The 5 s start again when the network changes, and
  nothing is tried in the background.
  - It stays on that machine, at the next launch too, as if it had been picked.
  - At a launch too: the session last in use is kept with the view (`view.json`) and opened there.
  - The session in use goes on there, matched by its core's id and its terminal's, with what was
    typed and never sent. That typing is dropped if the core left behind never
    confirmed what went out before it, and if the new machine doesn't show the session.
  - A question's popup goes along with the answer being written, and so does copy mode. Any other
    popup holds the move until it's closed: typing meant for it would go to a terminal.
  - A machine that answers and refuses (its key, its host key, no `hc` or one too old) is stayed
    on, so Settings shows why.
  - A saved machine never connected to isn't tried: its host key would be trusted unseen.
- **Durable.** herdr-client's supervisor reconnects with backoff after any drop. A connection that
  stops answering is noticed in seconds: Horde keeps what's typed and connects
  again beside it; whichever answers first is kept. A link that has just been slow gets longer.
  `docs/research/durable-transport.md` measures what a reconnect costs and weighs mosh, QUIC and
  other transports against tuning this one; the app has that doc's three in-app changes:
  - **Compressed.** The SSH session asks for `zlib@openssh.com`, then `zlib`, then none
    and OpenSSH's sshd compresses after login by default. The snapshot
    and scrollback a reconnect downloads shrink several times over, which is most of a
    reconnect on a slow link.
  - **The network changing.** The app follows the device's network path with
    Network.framework's path monitor. When it goes over other interfaces (Wi-Fi to cellular,
    another Wi-Fi) or comes back after none, the connection is replaced at once if the device no longer has the
    address it left from, and otherwise tested at once. Over Tailscale the session
    doesn't survive a handoff on iOS: moving to Wi-Fi, Tailscale rebuilds its tunnel and the
    phone's tailnet address goes for a moment, and moving to cellular, the connection stops
    answering. The app is back in about 2 s and 6 s, against 45 to 60 s of keepalives
    (`docs/research/durable-transport.md` §10). A connect under way, or waiting out its
    backoff, starts again over the new network. A path turning
    expensive or constrained, or going away, changes nothing. It shows in the app only, as the
    connection's status.
- **In the background** every pane detaches at once, telling the core first it lost focus, so
  the size goes back to the desktop at once. The SSH session and the
  subscription stay, under a `beginBackgroundTask` (Apple's TN2277: keep a costly socket through
  a quick switch to another app and back). Back within the task's time, the panes reattach over
  the same connection, with no handshake, snapshot or documents. When the task's time is up, the
  app lets the core go: the SSH
  session ends, and back in the foreground the app connects again and every shown pane
  reattaches, as after any dropped connection. It never waits on the UI thread: an SSH dial under
  way gives up within 50 ms of being stopped, rather than waiting out its 15 s timeout on a
  machine that sleeps (iOS ends an app that takes seconds to go to the background). If iOS
  takes the socket while the app is suspended, the first read or write fails and the
  supervisor reconnects, as after any drop. The task lasts about 26 s on Eli's iPhone and iPad:
  back within it, the panes are there in about 0.1 to 0.3 s on Wi-Fi and 0.3 s on cellular;
  after it, a reconnect takes 0.5 to 1 s on Wi-Fi and 1 to 3 s on cellular
  (`docs/research/durable-transport.md` §10). While it's away the app opens no link a
  program asks for (`herdr.open_url`, [`cli.md`](cli.md#opening-a-link-where-you-are)), even
  for a pane it still owns, so `horde-open` says nothing opened it.
- No notifications, no sounds: attention shows in the app only.

## Fonts and settings

- The terminals draw in **SF Mono** until a font is picked: the system's own files
  (`/System/Library/Fonts/Core/SFUIMono*.ttf`), which CoreText doesn't list by family. Operator Mono is never in the bundle.
- **A font from Files**: the picked files are copied into the container's `config/fonts/`, and
  the first one's family becomes the terminal font. Each style takes the face whose bold and
  italic match, nearest a regular or a bold weight. SF Mono can be picked again.
- **The terminal font size** (half points, 8 to 32), and a pinch.
- These are the container's `config/settings.json`, which the app writes and applies at once.
- The default `keys.json` is the Mac's. The first iOS builds wrote the Linux one; at launch the
  app replaces a key file that is exactly that with the Mac's, and
  leaves an edited one alone. The first launch writes SF Mono, 13 pt on iPad and 12.5 on iPhone, and no
  zoom.
- The glyph atlas (fallback faces, emoji) rasterizes with CoreText on iOS as on macOS, at
  Ghostty's Apple DPI.

## Building and installing

Both recipes need macOS with Xcode and its iOS SDK, and the Rust targets `aarch64-apple-ios` and
`aarch64-apple-ios-sim` (`rustup target add`).

- `just ios-sim [simulator]` builds a debug app for the simulator, boots the simulator (the iPad mini unless named) and opens the app there.
- `just ios-install [device]` builds the release app, signs it for development, and installs
  and opens it on each paired iPhone and iPad this Mac can reach now (over the network or USB),
  or the one named. Signing uses a development profile of the team (`GY6L5GL2Z7`, or
  `HERDR_IOS_TEAM`), which Xcode makes when there's none, with the Apple ID in Xcode's
  Settings › Accounts. A device that isn't
  in the profile yet gets in once it's connected and the recipe runs again.
- `just testflight` builds the same release app, signs it for the App Store and uploads it to
  App Store Connect as a TestFlight build ([TestFlight](#testflight)). `just testflight --export`
  signs it into `target/ios/testflight/export/Horde.ipa` and uploads nothing.

The app's icon is the desktop's (`assets/icon/herdr-frontend.icon`), compiled for
iPhone and iPad by `just icon` on a Mac and committed (`assets/icon/ios/`), since Linux can't compile it.
The app is `com.eli0shin.horde`, one window scene, iOS 18 and later. On iPad it's full screen, in
every orientation. On iPhone it turns sideways both ways, and upside down on an open iPhone Duo. iOS
turns no app upside down on a closed Duo, or on any other iPhone without a Home button. An app that
sets `UIRequiresFullScreen` on iPhone doesn't turn upside down on the open Duo either, so only the
iPad sets it. `NSLocalNetworkUsageDescription` explains the local network prompt the first SSH
connection on Wi-Fi brings.

## TestFlight

Eli's iPhone and iPad get the app from TestFlight, as an internal tester of the team
(`GY6L5GL2Z7`): App Store Connect's app record for `com.eli0shin.horde`, internal testing only,
with no App Review. Every release uploads a build (`docs/release.md` "TestFlight"), and
`just testflight` uploads one from this Mac.

Uploads from a Mac sign the way Xcode's Organizer does (Product › Archive, then Distribute App › App Store
Connect), which is how Eli's MyGoLinks app reached TestFlight, with automatic signing:

- the App ID `com.eli0shin.horde` is registered if it's missing, with the App Store profile
  "iOS Team Store Provisioning Profile: com.eli0shin.horde";
- builds are signed with the team's **cloud-managed** Apple Distribution certificate, whose
  private key stays with Apple. No distribution certificate or profile lives on the Mac,
  and Apple renews the certificate itself;
- uploads are internal testing only, so a build can't reach external testers or the App Store by
  accident. A build keeps its own version and build number.

Xcode signs in with the Apple ID in its Settings › Accounts, or with an App Store Connect API key
when `APP_STORE_CONNECT_API_KEY_ID`, `APP_STORE_CONNECT_API_ISSUER_ID` and
`APP_STORE_CONNECT_API_KEY_P8` (the `.p8` file's contents) are all set. Cloud signing with an API key needs the key's **Admin** access: App Manager or Developer
fails with "Cloud signing permission error". `target/ios/testflight/xcodebuild.log` has Xcode's
output.

- **Version and build number.** `CFBundleShortVersionString` is the release version from
  `Cargo.toml`. `CFBundleVersion` is the build's UTC time, `YYYYMMDD.HHMMSS`, so every upload's is higher than the last, from any Mac or runner.
- **Export compliance.** The app's only encryption is SSH to Eli's machines (russh on `ring`:
  standard algorithms), and `Info.plist` declares `ITSAppUsesNonExemptEncryption` false, so App
  Store Connect asks no encryption questions per build.
- **No symbols.** The release build has no debug info, so nothing is uploaded for crash reports.
- **Fonts.** The bundle is the same as `just ios-install`'s: SF Mono, no Operator Mono. A font
  Eli picks in the app's settings is copied into the app's container on the device, never into
  the bundle.

Once App Store Connect has processed a build (a few minutes to an hour), TestFlight offers it to
the internal testers: install TestFlight on the iPhone or iPad, signed in with an Apple ID that is
an internal tester (App Store Connect › the app › TestFlight › Internal Testing), and install
Horde there. Later builds update it from TestFlight. Internal builds expire after 90 days.

The one-time setup in App Store Connect, done once by the account holder:

1. The app record: Apps › + › New App, iOS, name **Horde**, bundle ID `com.eli0shin.horde`
   (Xcode registered it on the first `just testflight --export`), SKU `horde`. App Store Connect
   names are unique across the store: if "Horde" is taken, pick a close variant ("Horde
   Terminal", say). That name is only the store's; the home screen shows the bundle's
   `CFBundleDisplayName`, Horde, either way. The bundle ID is new with the rename (it was
   `dev.herdr.frontend`), so this is a new app record, with its own TestFlight builds and testers.
2. An internal testing group with Eli's Apple ID, under the app's TestFlight tab.
3. For the release job: the App Store Connect API team key, with Admin access, an Apple
   Distribution certificate and an App Store profile made with it, in the `signed-release`
   environment (`docs/release.md` "TestFlight").

## Testing

- CI's `macos` job (macOS 27, Xcode 27) checks that the app builds for an iPhone and the
  simulator.
- CI's `ios (simulator)` job runs that simulator build in Frostline on a Linux runner, types
  in a terminal on an isolated core over SSH, and checks that the core's terminal printed it
  (`docs/ci.md` "The iOS simulator on Linux"). `just ios-frostline` runs it on any arm64 Linux
  machine with Frostline.
- `HORDE_IOS_TRACE=1` in the app's environment (`xcrun devicectl device process launch
  --console --environment-variables '{"HORDE_IOS_TRACE":"1"}' com.eli0shin.horde`)
  prints, on stderr, the times from a return to the app or a network change to the core
  connecting, every shown pane attaching and each repaint, and every report of the network
  path and change of the connection's status.
- `HORDE_LATENCY=tmp/latency.jsonl` times keys from the handler to the program's echo
  (`docs/latency.md`). On iOS a relative path is in the app's container, whose path changes
  with each install; `xcrun devicectl device copy from --domain-type appDataContainer
  --domain-identifier com.eli0shin.horde --source tmp/latency.jsonl` brings it back. Its lines
  stop at `built`: on iOS there is no `drawn` or `presented`, so each key's line is written when
  the next key comes.
- By hand in the simulator, against an isolated core, never Eli's: run a private sshd on a
  local port (its own host key and `AuthorizedKeysFile` in a scratch folder, `UsePAM no`), put
  the app's public key there, and give the machine in the simulator's `machines.json` a
  `"command"` that starts an isolated core, such as
  `env HC_SESSION=test-ios XDG_STATE_HOME=/tmp/x/state XDG_CONFIG_HOME=/tmp/x/config hc connect`.
