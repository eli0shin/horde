# herdr-frontend

## 0.40.0

### Minor Changes

- [#381](https://github.com/eli0shin/horde/pull/381) [`b4346ca`](https://github.com/eli0shin/horde/commit/b4346ca2661ac9a220466e23a9d640152de84efb) Thanks [@eli0shin](https://github.com/eli0shin)! - The two-part switch beside the machine's name is now the only way to a Pi session's chat and back. It's there on every device, for every Pi with the chat extension, and the Chat View setting is gone. A session stays its terminal until you switch it, and each device remembers which one you left it on. On iPhone and iPad, the switches in Settings do what their own row says: turning on Chat View used to change Agent Finished instead.

## 0.39.0

### Minor Changes

- [#379](https://github.com/eli0shin/horde/pull/379) [`1810f7e`](https://github.com/eli0shin/horde/commit/1810f7eed0cc5e26aad845cae8687c464f3c8ef6) Thanks [@eli0shin](https://github.com/eli0shin)! - Read and write a Pi session as a chat on the desktop too. Set `chat_view` to `true` in `settings.json`, and the switch beside the machine's name goes between the chat and the terminal. On every device, a session you've read before is caught up when it finishes a turn, so it's current when you open it.

## 0.38.0

### Minor Changes

- [#375](https://github.com/eli0shin/horde/pull/375) [`b0ef771`](https://github.com/eli0shin/horde/commit/b0ef7712400210eb76b81ba4b4efb41cb2ed5e86) Thanks [@eli0shin](https://github.com/eli0shin)! - An experiment for iPhone, iPad and Android: read a Pi session as a chat instead of its terminal. Turn on Chat View in Settings, and a Pi with the chat extension shows its messages, pictures and live replies. What you've read stays on the device and opens without a connection. The switch beside the machine's name goes to the terminal and back.

- [#378](https://github.com/eli0shin/horde/pull/378) [`8b595b7`](https://github.com/eli0shin/horde/commit/8b595b7c9b5d20d36d7d70d64a79bb8b4a8ed5f8) Thanks [@eli0shin](https://github.com/eli0shin)! - Write to Pi from its chat on iPhone, iPad and Android: send messages, photos and files, and stop Pi while it works. Messages written without a connection wait on the device and go in order when it's back.

## 0.37.2

### Patch Changes

- [#374](https://github.com/eli0shin/horde/pull/374) [`3e49910`](https://github.com/eli0shin/horde/commit/3e49910bf003157a9c004e6788f4beb09667044e) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone, iPad and Android, a swipe dismisses a notification. It moves with your finger, and a short swipe puts it back.

## 0.37.1

### Patch Changes

- [#372](https://github.com/eli0shin/horde/pull/372) [`577f3b3`](https://github.com/eli0shin/horde/commit/577f3b394625cffbab6bab844bbc780fd5aab800) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone, iPad and Android, the answer box in the questions popup is always at the bottom, right above the keyboard, however short the question is.

## 0.37.0

### Minor Changes

- [#370](https://github.com/eli0shin/horde/pull/370) [`de7aed6`](https://github.com/eli0shin/horde/commit/de7aed6946c8444e3d9542b3d1b829521d63de4a) Thanks [@eli0shin](https://github.com/eli0shin)! - While an agent's question waits for you, a Questions row tops the Agents list, in the sidebar and in the phone's drawer. It shows how many are waiting and the one that has waited longest, and opens the questions popup.

### Patch Changes

- [#369](https://github.com/eli0shin/horde/pull/369) [`9db2562`](https://github.com/eli0shin/horde/commit/9db25620ce2815151ebcc8432713b494403ce929) Thanks [@eli0shin](https://github.com/eli0shin)! - With nothing connected, the messages in the terminal area and in the Agents sidebar wrap inside it, with even space around them. They used to run off the sides. A long error wraps too, and scrolls when it's taller than the terminal area.

## 0.36.1

### Patch Changes

- [#367](https://github.com/eli0shin/horde/pull/367) [`bf99a19`](https://github.com/eli0shin/horde/commit/bf99a1945e453c3aa511c4310f5a5a1721163586) Thanks [@eli0shin](https://github.com/eli0shin)! - A selection in a terminal ends once none of its text is left, such as when the keyboard comes up over Pi and takes the top lines. It used to leave one stray character highlighted. On iPhone, iPad and Android, the handles and the edit menu go with it.

## 0.36.0

### Minor Changes

- [#365](https://github.com/eli0shin/horde/pull/365) [`d919def`](https://github.com/eli0shin/horde/commit/d919defa4e64f219f3b952d6641fcc8867e3f90e) Thanks [@eli0shin](https://github.com/eli0shin)! - Tap a picture in a Pi session to open it over Horde on iPhone, iPad and Android. Pinch to zoom, drag to move around it, swipe for the next or previous one, and close it with the button in the corner.

- [#366](https://github.com/eli0shin/horde/pull/366) [`dff5395`](https://github.com/eli0shin/horde/commit/dff53954f0678bd91bb143334a77504b2e047380) Thanks [@eli0shin](https://github.com/eli0shin)! - Share › Photos on iPhone and iPad offers videos beside photos. Files over 8 MB, such as a screen recording, are sent from every device, and Stop on the message that shows how far a file is ends it.

### Patch Changes

- [#359](https://github.com/eli0shin/horde/pull/359) [`ad0a213`](https://github.com/eli0shin/horde/commit/ad0a213ee878cbfd552bc4bd22539c05eaad2527) Thanks [@eli0shin](https://github.com/eli0shin)! - Dragging sideways on the space bar with Apple's keyboard no longer takes the cursor a row up or down when the thumb drifts.

- [#365](https://github.com/eli0shin/horde/pull/365) [`d919def`](https://github.com/eli0shin/horde/commit/d919defa4e64f219f3b952d6641fcc8867e3f90e) Thanks [@eli0shin](https://github.com/eli0shin)! - A picture zoomed in and back out fits again when the window changes size.

- [#363](https://github.com/eli0shin/horde/pull/363) [`cd97594`](https://github.com/eli0shin/horde/commit/cd97594c511e9d36daa2eadfbff2a29702977693) Thanks [@eli0shin](https://github.com/eli0shin)! - With Apple's keyboard, dragging up or down on the space bar and then sideways no longer slips the cursor back a row.

## 0.35.0

### Minor Changes

- [#357](https://github.com/eli0shin/horde/pull/357) [`a54312e`](https://github.com/eli0shin/horde/commit/a54312ee28d51eef59ac11eb2d79a15c8c6573c1) Thanks [@eli0shin](https://github.com/eli0shin)! - Click a picture in a Pi session to open it over Horde at full size, on the Mac and Linux. Cmd+scroll, the zoom keys or, on the Mac, a pinch zoom it, dragging or scrolling moves around it, the arrows show the other pictures, and `q` or Esc closes it.

## 0.34.0

### Minor Changes

- [#354](https://github.com/eli0shin/horde/pull/354) [`f06cdda`](https://github.com/eli0shin/horde/commit/f06cdda52e4eb0a3981271df5923fe78765160cf) Thanks [@eli0shin](https://github.com/eli0shin)! - Holding the space bar and dragging moves the cursor in Pi's prompt on iPhone and iPad, through all its lines, with Hordex and with Apple's keyboard, and what you type next goes in there. It keeps up on a slow connection. The arrows on the key bar no longer turn off corrections there until Pi answers.

## 0.33.0

### Minor Changes

- [#353](https://github.com/eli0shin/horde/pull/353) [`4f8d360`](https://github.com/eli0shin/horde/commit/4f8d360fefb9ebb610a511cd2ea8f29c5179ea88) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, dragging either end of a selection shows iOS's magnifier over the finger, and the menu with Copy and Paste has more room at its sides

## 0.32.2

### Patch Changes

- [#351](https://github.com/eli0shin/horde/pull/351) [`9798a3c`](https://github.com/eli0shin/horde/commit/9798a3c77eda647767d34ecb3b1e7873dd44a251) Thanks [@eli0shin](https://github.com/eli0shin)! - Horde's icon shows in omarchy's bar, and in other Linux apps that draw icons with Qt. It was a plain dark square there.

## 0.32.1

### Patch Changes

- [#347](https://github.com/eli0shin/horde/pull/347) [`8e24715`](https://github.com/eli0shin/horde/commit/8e247150e11a02b7b2befedc26c6ab2b1962b607) Thanks [@eli0shin](https://github.com/eli0shin)! - Horde turns upside down on an open iPhone Duo. iOS doesn't allow it on a closed one.

- [#347](https://github.com/eli0shin/horde/pull/347) [`8e24715`](https://github.com/eli0shin/horde/commit/8e247150e11a02b7b2befedc26c6ab2b1962b607) Thanks [@eli0shin](https://github.com/eli0shin)! - The on-screen keyboard stays up when you turn, open or close the phone, so a Hordex dictation isn't lost.

## 0.32.0

### Minor Changes

- [#348](https://github.com/eli0shin/horde/pull/348) [`9f042c1`](https://github.com/eli0shin/horde/commit/9f042c18f1882294c0d84e789a0f7f093331fb7c) Thanks [@eli0shin](https://github.com/eli0shin)! - On a half-folded iPhone Duo with the keyboard up, the key bar stands on the keyboard and the terminal takes the whole top half, down to the hinge.

## 0.31.1

### Patch Changes

- [#345](https://github.com/eli0shin/horde/pull/345) [`a5cd372`](https://github.com/eli0shin/horde/commit/a5cd372d04d8328cd0dadde8a69adccae2ea36cb) Thanks [@eli0shin](https://github.com/eli0shin)! - Text a program copies in a terminal (OSC 52), such as Pi on another machine, goes on the clipboard of the machine Horde runs on, so the next paste has it.

## 0.31.0

### Minor Changes

- [#342](https://github.com/eli0shin/horde/pull/342) [`035cd1a`](https://github.com/eli0shin/horde/commit/035cd1a6b89921b8b5f300accbe773fd7a0ab95c) Thanks [@eli0shin](https://github.com/eli0shin)! - Terminal text on Linux is the same size as on the Mac for the same `font_size` and `zoom`. It was a third bigger. On Linux and Android, a line's height also matches the Mac's, where it could be a pixel off.

### Patch Changes

- [#341](https://github.com/eli0shin/horde/pull/341) [`fc7bc05`](https://github.com/eli0shin/horde/commit/fc7bc05bf092b1a8ffd95e4d1d6ffb2d60bf496b) Thanks [@eli0shin](https://github.com/eli0shin)! - The outline around the selected agent in the sidebar shows on all four sides at every display scale and zoom.

## 0.30.0

### Minor Changes

- [#339](https://github.com/eli0shin/horde/pull/339) [`fd55584`](https://github.com/eli0shin/horde/commit/fd555842ea88b08bb0afa08e00121c457d761195) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone, iPad and Android, a swipe to the right that starts anywhere on the screen opens the Agents sidebar, not only one from the left edge, which a case can cover. A sideways swipe on the tabs or the key bar still scrolls them, and dragging a selection's handles or the line between two panes still moves those.

## 0.29.0

### Minor Changes

- [#333](https://github.com/eli0shin/horde/pull/333) [`55fb0b0`](https://github.com/eli0shin/horde/commit/55fb0b0ddcd4fe1c8d0477b9c40fd2fd3ba2d713) Thanks [@eli0shin](https://github.com/eli0shin)! - The top bar shows an orange dot and "reconnecting" left of the machine's name while the tab you're looking at isn't connected and Horde is reconnecting it, whether it's your own connection that dropped or the one from the machine it goes through. A slow connection that still works doesn't show it.

## 0.28.0

### Minor Changes

- [#328](https://github.com/eli0shin/horde/pull/328) [`9af56ae`](https://github.com/eli0shin/horde/commit/9af56ae85d932b146f6a1f73002157d89ef13ef4) Thanks [@eli0shin](https://github.com/eli0shin)! - Settings on iPhone, iPad and Android has Logs: when Horde connected, to which machine and address, what came back, when and why it lost or let go of a connection, when it went to the background and came back, and when the network changed. Each machine's page has its own Connection Log. Both can be shared as a file, and they're still there after Horde is closed. They never hold what you type, what a terminal shows, or a key.

### Patch Changes

- [#330](https://github.com/eli0shin/horde/pull/330) [`d764497`](https://github.com/eli0shin/horde/commit/d764497d1cb6aca15fe02a01996b111078afea21) Thanks [@eli0shin](https://github.com/eli0shin)! - Links in an agent's question open as they do in the terminal: web links in your browser, and file paths in Neovim on the agent's machine, from its folder. Click or tap a link in the question or its context, or ⌘-click a path in plain text. A file takes the question's place, and the question comes back with your draft when you close the file or go to the agent that asked. A path right before a question mark opens too, here and in the terminal.

- [#332](https://github.com/eli0shin/horde/pull/332) [`72cf516`](https://github.com/eli0shin/horde/commit/72cf516d6ea1c290a426d26c861c5dd4307c6a74) Thanks [@eli0shin](https://github.com/eli0shin)! - Clicking in the question popup on the desktop leaves the keyboard in the answer box, so you can click a question and type its answer straight away. Clicking another question's notification while the popup is open does the same.

## 0.27.0

### Minor Changes

- [#327](https://github.com/eli0shin/horde/pull/327) [`6708c63`](https://github.com/eli0shin/horde/commit/6708c63ff33ba7c47d5fd162f917627b2c7c531e) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone, iPad and Android, when the machine you're connected to can't be reached, Horde connects through another saved machine by itself after about 5 seconds. The session you were in opens there, and Horde stays on that machine. What you typed while it was frozen goes along, unless something you typed just before may already have arrived. In Settings, a machine's dot is orange for as long as Horde is trying to connect to it.

### Patch Changes

- [#326](https://github.com/eli0shin/horde/pull/326) [`63f6983`](https://github.com/eli0shin/horde/commit/63f6983d1fc123dddea5fe4df227c9777be9e3eb) Thanks [@eli0shin](https://github.com/eli0shin)! - What the keyboard draws at the cursor, such as Apple's correction bubble, is in the right place in Pi's prompt on iPhone and iPad. On the desktop, input methods for languages such as Japanese and Chinese work in terminals and open their window at the cursor.

## 0.26.3

### Patch Changes

- [#324](https://github.com/eli0shin/horde/pull/324) [`68d2e7a`](https://github.com/eli0shin/horde/commit/68d2e7a4c9465bc240dddaa8702632a55956646d) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, letters on their way to Pi's prompt when the connection drops are no longer lost. After reconnecting, Horde sees how much Pi got and types the rest once, before anything typed meanwhile. A word caught by the drop is corrected like any other.

- [#323](https://github.com/eli0shin/horde/pull/323) [`e5428b4`](https://github.com/eli0shin/horde/commit/e5428b4be0c5d71515301abe5dbd97e4d07e1155) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, words you type in the answer to an agent's question are corrected, as in Pi's prompt. Hordex shows no suggestion bar there and keeps its height, and backspace right after a correction takes it back.

## 0.26.2

### Patch Changes

- [#319](https://github.com/eli0shin/horde/pull/319) [`9617b14`](https://github.com/eli0shin/horde/commit/9617b1474bc5c03741650d23858e8e22a900249a) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, words typed in Pi's prompt are corrected however far behind Pi is. Horde goes by what was typed on the phone instead of waiting for Pi to confirm it. Before, words stayed as typed after switching to a session, while Pi was printing or answering slowly, after a shortcut, an arrow or a tap, and while the connection was being replaced.

- [#321](https://github.com/eli0shin/horde/pull/321) [`afe5d8c`](https://github.com/eli0shin/horde/commit/afe5d8ca892ab37d99b240bad5d030d6b2fe862c) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPad, iPadOS's undo, redo and paste bar is gone from Horde. It no longer covers the key bar and blocks its keys while the keyboard is closed, and the terminal gets its room while the keyboard is open.

## 0.26.1

### Patch Changes

- [#318](https://github.com/eli0shin/horde/pull/318) [`efd48e3`](https://github.com/eli0shin/horde/commit/efd48e3355ac742ab28fa6ff55d06d590b2add13) Thanks [@eli0shin](https://github.com/eli0shin)! - A session keeps the phone's size when you leave Horde on the phone. A Horde window on another device that shows the same session no longer resizes it until you use that window.

## 0.26.0

### Minor Changes

- [#315](https://github.com/eli0shin/horde/pull/315) [`a26a978`](https://github.com/eli0shin/horde/commit/a26a97862ad6379f6b3641499e3897e455fcdc5a) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone, iPad and Android, coming back to Horde brings each terminal on screen back at the phone's size straight away, instead of first at the size another device left it. On a slow connection, turning or unfolding the phone redraws the terminal once, at the size it ends at.

## 0.25.0

### Minor Changes

- [#310](https://github.com/eli0shin/horde/pull/310) [`4ec0f53`](https://github.com/eli0shin/horde/commit/4ec0f5316ac4cf08c3615baad7491ba67839aeda) Thanks [@eli0shin](https://github.com/eli0shin)! - On a phone or tablet with a slow connection, letters typed in Pi's prompt show at once instead of after a round trip to Pi. Pi's own text replaces them when it arrives. Where a letter may wrap the line, in `/commands` and `@files`, and after Return, they still wait for Pi. On a fast connection nothing changes. Pi needs its `prompt-text` extension.

## 0.24.0

### Minor Changes

- [#308](https://github.com/eli0shin/horde/pull/308) [`5cf9146`](https://github.com/eli0shin/horde/commit/5cf9146a911ce1a910bf6fc32ebf396e6e6c2e8a) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone, iPad and Android, only the terminals on screen use the connection, so busy tabs in the background no longer slow down the one you're in. Going back to a tab shows its last screen at once and then catches up, and coming back to Horde loads what's on screen first.

## 0.23.0

### Minor Changes

- [#302](https://github.com/eli0shin/horde/pull/302) [`24917ef`](https://github.com/eli0shin/horde/commit/24917ef4fa8fe8fd86ba2899caeb182ceb938526) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, the keyboard's autocorrect works in Pi's prompt, on a slow connection too. It stays off in `/commands`, `@files` and `!` shell commands, in Pi's menus, and everywhere else in the terminal. Pi needs its `prompt-text` extension. Apple's keyboard shows its suggestion bar there, which makes it a little taller.

## 0.22.1

### Patch Changes

- [#304](https://github.com/eli0shin/horde/pull/304) [`f2d38d3`](https://github.com/eli0shin/horde/commit/f2d38d3486fddf1706e71776f63f9d9403a374f3) Thanks [@eli0shin](https://github.com/eli0shin)! - Horde recovers in seconds when a connection or a terminal stops answering. It connects again beside the old connection and keeps whichever answers first. A terminal that doesn't answer is tried again for as long as it exists. What you type meanwhile is kept and sent in order once there's an answer.

## 0.22.0

### Minor Changes

- [#303](https://github.com/eli0shin/horde/pull/303) [`d3bd9b9`](https://github.com/eli0shin/horde/commit/d3bd9b9242847aa643aa1b6fcbe43f8e2cae72cd) Thanks [@eli0shin](https://github.com/eli0shin)! - The "finished" notification shown when an agent finishes can be turned off: set `"finished_notifications": false` in `settings.json`, or use the Agent Finished switch in Settings on iPhone, iPad and Android. Notifications for agents that need you, questions and errors still show, and the sidebar still marks finished agents.

## 0.21.8

### Patch Changes

- [#300](https://github.com/eli0shin/horde/pull/300) [`f8ddf08`](https://github.com/eli0shin/horde/commit/f8ddf0807434e32ce222310607b6adfbdec9c15e) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, a letter or Backspace still on its way as Horde closes the on-screen keyboard is no longer lost.

## 0.21.7

### Patch Changes

- [#298](https://github.com/eli0shin/horde/pull/298) [`ce4e117`](https://github.com/eli0shin/horde/commit/ce4e11740a57f69b4730dde318d03c4f571c0702) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone Duo with the keys beside the terminal, there's no blank space under the terminal's last row when the phone is closed and upright, or closed and sideways with its sharp corners down. The screen's rounded corners no longer hide any text: the terminal keeps just clear of them, and the machine's name moves in from the corner.

## 0.21.6

### Patch Changes

- [#296](https://github.com/eli0shin/horde/pull/296) [`cf11711`](https://github.com/eli0shin/horde/commit/cf11711293fe6309f0efbcc8f6d97afbc718acbe) Thanks [@eli0shin](https://github.com/eli0shin)! - The questions popup shows only the question's text and the answer field under the list. The row under the answer (the keys, "your draft wasn't sent" and copy mode's status) and the line with the session's name and age are gone. The keys and copy mode work as before.

## 0.21.5

### Patch Changes

- [#294](https://github.com/eli0shin/horde/pull/294) [`60186ae`](https://github.com/eli0shin/horde/commit/60186aed17e12396c4b769af60c31366ed9fe9fe) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone Duo the keys beside the terminal carry on up behind the battery and clock to the top of the screen, and any of them can be pulled down clear of the battery. They're in the bottom key bar's order, esc nearest the keyboard button, and go back to the first keys when the on-screen keyboard opens or closes.

## 0.21.4

### Patch Changes

- [#292](https://github.com/eli0shin/horde/pull/292) [`200231f`](https://github.com/eli0shin/horde/commit/200231f1b128d2fd306ec0529ea460322999e783) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone Duo the keys beside the terminal go all the way up to the battery, with no gap.

## 0.21.3

### Patch Changes

- [#290](https://github.com/eli0shin/horde/pull/290) [`16b7046`](https://github.com/eli0shin/horde/commit/16b704688706573c743175b82628bc944480fbc1) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone Duo the keys beside the terminal reach up to just below the battery, and ^G is right above the up and down arrows.

## 0.21.2

### Patch Changes

- [#287](https://github.com/eli0shin/horde/pull/287) [`e29a66c`](https://github.com/eli0shin/horde/commit/e29a66cd8f1bc1e8259daeb13da0f175ac1300c8) Thanks [@eli0shin](https://github.com/eli0shin)! - On Android, pressing Home while Horde is still coming back from another app gives your terminals their size back.

## 0.21.1

### Patch Changes

- [#286](https://github.com/eli0shin/horde/pull/286) [`6adaeb3`](https://github.com/eli0shin/horde/commit/6adaeb3e928c65bb98d552bcf0f58f1d5ede7f8e) Thanks [@eli0shin](https://github.com/eli0shin)! - Zooming Horde (cmd and minus or plus) no longer puts taps off target on iPhone, iPad and Android: a touch, and the iPad's pointer, act on what is drawn under them at every zoom. The key bar stays on the on-screen keyboard and the top bar stays below the clock. Right-click menus open at the pointer at every zoom, on the desktop too.

## 0.21.0

### Minor Changes

- [#284](https://github.com/eli0shin/horde/pull/284) [`5464854`](https://github.com/eli0shin/horde/commit/546485408a50d0a08a608b7e7480a55578408b9a) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone Duo, Horde uses the strip iOS keeps for the clock and battery. Closed, or open in landscape, the key bar is a column under the clock, and the terminal takes the bar's lines and widens up to the column. Open in portrait, the top bar moves up beside the clock, and the terminal starts right below it.

## 0.20.0

### Minor Changes

- [#281](https://github.com/eli0shin/horde/pull/281) [`d426fbc`](https://github.com/eli0shin/horde/commit/d426fbc2d48d2350dfbddf56f245e43f0d8cdeb8) Thanks [@eli0shin](https://github.com/eli0shin)! - On Android, one Back opens the Agents sidebar, or closes what's open over the terminal, even with the on-screen keyboard up. The keyboard stays up as the sidebar opens and closes, as on iPhone, and the key bar's keyboard button puts it away.

## 0.19.0

### Minor Changes

- [#279](https://github.com/eli0shin/horde/pull/279) [`e08a173`](https://github.com/eli0shin/horde/commit/e08a17333b195d6d4dc7278ed21f00b3d27ae751) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone, iPad and Android, the screen stays on while Horde is open, so it no longer dims or locks while you read or dictate. The power button still locks the device, and it sleeps as usual once you leave Horde.

## 0.18.0

### Minor Changes

- [#269](https://github.com/eli0shin/horde/pull/269) [`50e129d`](https://github.com/eli0shin/horde/commit/50e129df5da4ee09ca0e2a6b78d0d14c6ba3faf6) Thanks [@eli0shin](https://github.com/eli0shin)! - Horde for Android keeps its connection for 30 seconds after you leave the app, and gives the desktop its terminal sizes back at once. It reconnects at once when the phone changes networks. Paste and Share send photos and files to the terminal's machine, and links open on the phone, including ones a program opens with `horde-open`.

- [#268](https://github.com/eli0shin/horde/pull/268) [`dcf3a8c`](https://github.com/eli0shin/horde/commit/dcf3a8cc8facc2eb6bf13eec2d6f7d66058e6384) Thanks [@eli0shin](https://github.com/eli0shin)! - On Android, Back closes what's open, or opens the Agents sidebar when only the terminal shows. Flicks scroll a terminal at Android's own speed, a pinch changes the font size, and the on-screen keyboard's Enter and Backspace take the key bar's modifiers.

### Patch Changes

- [#268](https://github.com/eli0shin/horde/pull/268) [`dcf3a8c`](https://github.com/eli0shin/horde/commit/dcf3a8cc8facc2eb6bf13eec2d6f7d66058e6384) Thanks [@eli0shin](https://github.com/eli0shin)! - On Android, keyboards no longer take the terminal for a password field, so voice keyboards can type into it.

## 0.17.0

### Minor Changes

- [#267](https://github.com/eli0shin/horde/pull/267) [`9390bc8`](https://github.com/eli0shin/horde/commit/9390bc8dc6871f147eea4d5767060e397df294a9) Thanks [@eli0shin](https://github.com/eli0shin)! - Horde for Android has Settings: pick a font or add one from your files, change the font size, and add, edit, delete and connect to machines.

### Patch Changes

- [#267](https://github.com/eli0shin/horde/pull/267) [`9390bc8`](https://github.com/eli0shin/horde/commit/9390bc8dc6871f147eea4d5767060e397df294a9) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, Horde opens on the machine you last tapped in Machines, even one you had connected to before.

- [#267](https://github.com/eli0shin/horde/pull/267) [`9390bc8`](https://github.com/eli0shin/horde/commit/9390bc8dc6871f147eea4d5767060e397df294a9) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, a terminal always gets the screen's size after you connect to another machine, even when it connects quickly.

## 0.16.0

### Minor Changes

- [#266](https://github.com/eli0shin/horde/pull/266) [`0be4d3b`](https://github.com/eli0shin/horde/commit/0be4d3b16ac0502e12dfb71ab18fe88cfe9854e3) Thanks [@eli0shin](https://github.com/eli0shin)! - Every release uploads Horde for Android to Google Play's internal testing, as TestFlight gets the iPhone and iPad app.

### Patch Changes

- [#271](https://github.com/eli0shin/horde/pull/271) [`a33c3b0`](https://github.com/eli0shin/horde/commit/a33c3b072b552f5174b30f98ea5d39bea6d20947) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone, and iPad in portrait, touching the empty part of the Agents sidebar no longer brings up the keyboard, scrolls or selects in the terminal behind it.

## 0.15.0

### Minor Changes

- [#257](https://github.com/eli0shin/horde/pull/257) [`bc4f733`](https://github.com/eli0shin/horde/commit/bc4f7332f3799b62adbc607478cf82bcff30a533) Thanks [@eli0shin](https://github.com/eli0shin)! - A machine's address can be edited: Settings → Machines, then "Edit address" in the machine's menu. Its name, spaces and terminals stay as they are. If the new address can't be used, the machine keeps its old one and the dialog says why.

## 0.14.0

### Minor Changes

- [#255](https://github.com/eli0shin/horde/pull/255) [`fae48fa`](https://github.com/eli0shin/horde/commit/fae48fa034494e01678b4dc0b18ddb40690dfd7a) Thanks [@eli0shin](https://github.com/eli0shin)! - Clicking a relative file link, such as `notes/plan.md:42`, opens the file in Neovim at that line. Horde looks for it in the folder the pane's program runs in, on the pane's machine. When there's no such file, a toast shows the path and folder it tried, and the program gets the click.

## 0.13.0

### Minor Changes

- [#253](https://github.com/eli0shin/horde/pull/253) [`5bd793a`](https://github.com/eli0shin/horde/commit/5bd793a4f91cbb935a87cc23fe749d82407385a8) Thanks [@eli0shin](https://github.com/eli0shin)! - Clicking a file link in Pi opens the file in Neovim, in a split to the right on the machine the pane runs on, or in a new tab on iPhone. A link Horde can't open says why.

## 0.12.1

### Patch Changes

- [#249](https://github.com/eli0shin/horde/pull/249) [`0e2a29b`](https://github.com/eli0shin/horde/commit/0e2a29bc6365962f568112be2f885bd0f9fc435f) Thanks [@eli0shin](https://github.com/eli0shin)! - The macOS release is built, signed and notarized on Linux.

## 0.12.0

### Minor Changes

- [#246](https://github.com/eli0shin/horde/pull/246) [`86d8207`](https://github.com/eli0shin/horde/commit/86d8207c7e7eb9765560dc2413f2a00fd29f3b38) Thanks [@eli0shin](https://github.com/eli0shin)! - The Chief of Staff sits at the very top of the agents list, above Pinned and every section, with a "chief of staff" chip. With several, this computer's Chief comes first, then other machines' Chiefs in the order herdr-core lists the machines. A Chief whose role ends goes back to its usual place.

## 0.11.8

### Patch Changes

- [#244](https://github.com/eli0shin/horde/pull/244) [`0dd0d7f`](https://github.com/eli0shin/horde/commit/0dd0d7fc9f9b47e82efa38b79cac3da26af1da3a) Thanks [@eli0shin](https://github.com/eli0shin)! - After logging out of macOS and back in, Horde reopens each kept terminal left over from the earlier login with a fresh shell, so agents resume as they do after a restart.

## 0.11.7

### Patch Changes

- [#241](https://github.com/eli0shin/horde/pull/241) [`a461306`](https://github.com/eli0shin/horde/commit/a461306183ca0170cf74f71f7faf1e5908c1837d) Thanks [@eli0shin](https://github.com/eli0shin)! - On desktop, a long context in the questions popup runs the popup down to the window's bottom margin instead of stopping at 90% of the window. The context gets all the extra height.

## 0.11.6

### Patch Changes

- [#239](https://github.com/eli0shin/horde/pull/239) [`0279d89`](https://github.com/eli0shin/horde/commit/0279d89a63a8f5a1114aca65e09e5853abee5816) Thanks [@eli0shin](https://github.com/eli0shin)! - The questions popup no longer repeats the question in yellow under its context; the question shows in its row in the list. On desktop the popup is a fifth wider (1056 instead of 880), as far as the window allows. `ctrl-x` clears your answer without sending anything, on desktop and on iPhone and iPad with a hardware keyboard. Copy mode now starts on the last line of the context you can see.

## 0.11.5

### Patch Changes

- [#236](https://github.com/eli0shin/horde/pull/236) [`bfd3dfd`](https://github.com/eli0shin/horde/commit/bfd3dfd1a1701bd5fb492b5247f427e648e7ebde) Thanks [@eli0shin](https://github.com/eli0shin)! - You can now select and copy the text in the questions popup, as you would in a terminal. With the mouse, drag across the question or its context, double-click a word or triple-click a paragraph. Letting go copies the selection, and `cmd-c` copies it too. `ctrl-g [` starts copy mode on the popup's text, with the same Vim keys as a terminal's copy mode, and Esc takes you back to your answer. On iPhone and iPad, a long press selects a word, and you can drag the handles and tap Copy. Selecting or copying never sends your answer or clears your draft.

## 0.11.4

### Patch Changes

- [#235](https://github.com/eli0shin/horde/pull/235) [`fd4b1d6`](https://github.com/eli0shin/horde/commit/fd4b1d62bae43184fc997730c02f5d030a1c1e24) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad the questions popup lists at most two questions at a time and scrolls the rest, so the context and the answer field always have room below. Typing always goes into the answer: after the popup opens, after tapping another question, its toast or anywhere in the popup, after Ctrl+J/K, after an answer is sent, after the app comes back to the foreground, and after the keyboard is put away and brought back. A key that arrives while the answer has lost focus is no longer dropped.

## 0.11.3

### Patch Changes

- [#233](https://github.com/eli0shin/horde/pull/233) [`3f5c92a`](https://github.com/eli0shin/horde/commit/3f5c92a56ff4732a273baeb908bba822e4f0e31b) Thanks [@eli0shin](https://github.com/eli0shin)! - The questions popup now waits up to 30 seconds for a question's context, up from 5, so a busy machine still gets to show it. If it takes longer than that, the popup keeps saying the context is loading and tries again while it stays open, instead of showing "No context". Other lookups that run on a machine, such as a checkout's branch, now also get their full time limit, where before they gave up after 10 seconds.

## 0.11.2

### Patch Changes

- [#231](https://github.com/eli0shin/horde/pull/231) [`c3df5c6`](https://github.com/eli0shin/horde/commit/c3df5c6f1efaff2238b54a0a49724ceeaa779e95) Thanks [@eli0shin](https://github.com/eli0shin)! - Your `keys.json` now sits on top of the default keys instead of replacing them. A key it binds still does what it says, and every default key it leaves out works too. An old copy of the defaults, like the one an iPhone or iPad got on its first launch, or a file you edited, now gets keys added since, such as `ctrl-g a` for the questions popup, on the next start, without the file being changed. `ctrl-alt-shift-escape` no longer resets your keys or moves `keys.json` aside.

## 0.11.1

### Patch Changes

- [#227](https://github.com/eli0shin/horde/pull/227) [`c78e2b3`](https://github.com/eli0shin/horde/commit/c78e2b3be875a97d4794c10664740a6922401e61) Thanks [@eli0shin](https://github.com/eli0shin)! - An orchestrator with no workers running shows an "orchestrator" chip in the sidebar where its worker count goes, so it stands apart from a plain session at a glance.

## 0.11.0

### Minor Changes

- [#226](https://github.com/eli0shin/horde/pull/226) [`992fb09`](https://github.com/eli0shin/horde/commit/992fb09f4ea86ee63f3196f32ce8d683340fc61e) Thanks [@eli0shin](https://github.com/eli0shin)! - A Pi session that isn't an orchestrator can ask you questions too: with questions open it ranks under Needs you with the `? N` chip, each new question raises a toast, and the questions popup (`ctrl-g a`, the chip, the toast) lists its questions under the session's name, on desktop, iPhone and iPad. A question asked before its session became an orchestrator now reads and answers in the popup too. A withdrawn question now reads "Withdrawn: <reason>".

## 0.10.3

### Patch Changes

- [#224](https://github.com/eli0shin/horde/pull/224) [`a77d9d5`](https://github.com/eli0shin/horde/commit/a77d9d532e62a4219fe37dcfbacb0855a1544ed7) Thanks [@eli0shin](https://github.com/eli0shin)! - The which-key popup opens 500 ms after a prefix or a held modifier, and shows at most once per hold: a shortcut pressed while Ctrl, Cmd or Alt stays down (ctrl-u, ctrl-d, …) hides it for the rest of that hold, so it no longer pops up again after each key. Letting go starts a new 500 ms; a prefix typed with the modifier held (ctrl-g) still shows its keys, even after such a shortcut.

## 0.10.2

### Patch Changes

- [#222](https://github.com/eli0shin/horde/pull/222) [`a7b214d`](https://github.com/eli0shin/horde/commit/a7b214d781e32bb0bfdbad3eb4778e05b3bcb18b) Thanks [@eli0shin](https://github.com/eli0shin)! - The Questions popup reads like your terminal: the questions, their context and your answer use the terminal's font, size and weight, and code in the context is drawn as Pi draws it, inline code purple with no grey box behind it. `ctrl-g a` with no open questions now opens the popup, which says no questions are waiting and shows the next one that arrives.

## 0.10.1

### Patch Changes

- [#220](https://github.com/eli0shin/horde/pull/220) [`a6577db`](https://github.com/eli0shin/horde/commit/a6577dbb8c5ef175455bc9a29b3cbf7f89793786) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad the Questions popup spans the screen, above the keyboard and the key bar, and answers with the on-screen keyboard and the key bar as with a hardware keyboard: Return sends, the key bar's shift with Return starts a new line, and its ctrl, esc and the rest reach the popup. The key bar keeps the text field you're typing in focused: its paste pastes into that field (the popup's answer, or a terminal's find), and its keyboard button puts the keyboard away from it. While a popup is open nothing pasted reaches the terminal behind it, on the desktop too, and share leaves the key bar. The popup's key hints wrap to the next line when they don't fit.

## 0.10.0

### Minor Changes

- [#218](https://github.com/eli0shin/horde/pull/218) [`4f8a30c`](https://github.com/eli0shin/horde/commit/4f8a30cebb683a2907ba618593bbea176e4c059b) Thanks [@eli0shin](https://github.com/eli0shin)! - A Questions popup answers the orchestrators' questions without leaving your pane: `ctrl-g a`, a "? N" chip or a question's toast opens it on every open question grouped by orchestrator, with the selected one's context and a free-text answer. Enter sends, Shift+Enter starts a new line, Ctrl+J/K move between questions, Ctrl+U/D scroll the context and Esc closes it, keeping your drafts. A question withdrawn while you're reading it stays on screen with the orchestrator's reason and your unsent draft.

## 0.9.0

### Minor Changes

- [#216](https://github.com/eli0shin/horde/pull/216) [`8229cbd`](https://github.com/eli0shin/horde/commit/8229cbdf9e3cfa9fc9180c91335db0a5a6fa3201) Thanks [@eli0shin](https://github.com/eli0shin)! - An orchestrator with open questions for you ranks under Needs you in the Agents sidebar, with a yellow edge and a yellow "? N" chip, and each new question raises an "<orchestrator> asks you" toast, on desktop, iPhone and iPad.

## 0.8.6

### Patch Changes

- [#214](https://github.com/eli0shin/horde/pull/214) [`714139b`](https://github.com/eli0shin/horde/commit/714139b80bbcc9bef3bdd128ffe4eb101441b42f) Thanks [@eli0shin](https://github.com/eli0shin)! - The which-key popup opens 250 ms after a prefix or a held modifier, so a quick shortcut never flashes it, and closes 5 s after it opens if the shortcut isn't finished. The prefix still waits for its next key.

## 0.8.5

### Patch Changes

- [#212](https://github.com/eli0shin/horde/pull/212) [`8d0f320`](https://github.com/eli0shin/horde/commit/8d0f32069e2b2a72c921c6eb3225f58a7bbde521) Thanks [@eli0shin](https://github.com/eli0shin)! - An agent that changes state while Horde is open now shows the time it changed, instead of the time of its previous state. Other devices reading that time see the right one too. Needs herdr-core 0.1.23.

## 0.8.4

### Patch Changes

- [#210](https://github.com/eli0shin/horde/pull/210) [`a51a046`](https://github.com/eli0shin/horde/commit/a51a046cdbe1238247cbd9d71a45f5ce81c6fd51) Thanks [@eli0shin](https://github.com/eli0shin)! - An agent's time in the Agents list is now when it actually changed state, not when this device first noticed. If an agent finished at 1 PM, every device, including a phone or another computer you open at 2 PM, shows one hour. Agents within a section sort by that time too, and it survives herdr-core restarts.

## 0.8.3

### Patch Changes

- [#208](https://github.com/eli0shin/horde/pull/208) [`fa24019`](https://github.com/eli0shin/horde/commit/fa24019675fca1cd9964918f5abf46eb2597a2dd) Thanks [@eli0shin](https://github.com/eli0shin)! - Closing the tab or space you're on now takes you back to where you were before, the same place `ctrl-g o` goes, instead of the tab beside it. This holds whether the tab closes with `ctrl-g q` or because its last terminal exits. Closing one pane of a split still keeps you in that tab.

## 0.8.2

### Patch Changes

- [#206](https://github.com/eli0shin/horde/pull/206) [`05af0b3`](https://github.com/eli0shin/horde/commit/05af0b3b4ddabf1f2a0d269a78586f9a6651209d) Thanks [@eli0shin](https://github.com/eli0shin)! - Toasts now show in the top right of the window, just below the tab bar, newest on top, stacking downward. On iPhone and iPad they sit in the top right of the terminal area, below the tab bar, and only as many show as fit above the key bar. The which-key popup draws over them while it is open.

## 0.8.1

### Patch Changes

- [#204](https://github.com/eli0shin/horde/pull/204) [`51d24d1`](https://github.com/eli0shin/horde/commit/51d24d1c1360f9629877d24d2af88c17e13b9c72) Thanks [@eli0shin](https://github.com/eli0shin)! - The Agents sidebar's tree lines join up. Each parent has one unbroken line from under its icon down to its last child, with ├ for a child that has siblings after it and └ for the last. A worker's terminals and sub-agents hang from a line under the worker's icon, and an agent's own sub-agents sit one step in, under their parent's icon. Every row draws each line in the same column at every scale and zoom.

## 0.8.0

### Minor Changes

- [#196](https://github.com/eli0shin/horde/pull/196) [`f8aac54`](https://github.com/eli0shin/horde/commit/f8aac5420f1dd0e99586379f0e54fd5ccb6be82c) Thanks [@eli0shin](https://github.com/eli0shin)! - A link a program opens itself now opens on the device whose Horde window owns the program's pane. Each window labels a terminal `herdr.owner` when it takes the terminal's size: focusing the pane, a click, typing, and on the desktop the mouse moving over it, which now takes a pane back from the phone. The new `horde-open <url>` script (`assets/bin/horde-open`, for your dotfiles to install) labels its terminal `herdr.open_url`. Only the owner window opens the link, on its Mac, Linux desktop, iPad or iPhone, and then it answers. When no window answers, `horde-open` says so. Outside a herdr-core terminal it uses the machine's own opener.

- [#195](https://github.com/eli0shin/horde/pull/195) [`ccaf0f2`](https://github.com/eli0shin/horde/commit/ccaf0f2decbcfba903c924454403adecfc32581d) Thanks [@eli0shin](https://github.com/eli0shin)! - Links open on the device where you click them. On iPhone and iPad, a tap on a link opens it on the device, and the program never hears that tap, so Pi no longer opens it on the Mac. That covers Pi's links whether or not the program tracks the mouse, and URLs in the text when it doesn't. Cmd-click with an iPad keyboard and trackpad opens links too. On the desktop, a plain click on a Pi link in a terminal on another machine opens it on this computer instead of that one. A press that moves still drags and selects. Terminals on this computer work as before. On iOS, tap and hold on a link still selects.

## 0.7.0

### Minor Changes

- [#192](https://github.com/eli0shin/horde/pull/192) [`f6fd80b`](https://github.com/eli0shin/horde/commit/f6fd80ba163d783ee63b4ae66221bca069506fdb) Thanks [@eli0shin](https://github.com/eli0shin)! - Two more labels move a window for a program, so repos no longer calls `horde`. `herdr.focus_from=<terminal id>#<nonce>` set on a terminal that's already in a pane focuses that pane, its tab and its space, in a window whose shown tab holds the named terminal; a fresh nonce asks again. `herdr.close_to=<terminal id>` on a terminal in the shown tab sends the window to the named terminal when that tab closes or its space is removed, ahead of the usual close rules. `herdr.focus_from` on the shell of a new space shows the new space the same way. Only a window on the caller's terminal moves, on the desktop and on iPhone and iPad; windows elsewhere stay put.

- [#189](https://github.com/eli0shin/horde/pull/189) [`2035430`](https://github.com/eli0shin/horde/commit/203543067a2eb23509c85b7e4740eb87fdd71130) Thanks [@eli0shin](https://github.com/eli0shin)! - Review on another machine. On the review, `ctrl-g /` opens a "Review on" dropdown, drawn like the machine filter: This computer, then each machine the core has, with its status dot. Pick one with ↑/↓ or J/K and Enter, or a click, and the window shows that machine's review, starting one there if none runs (in the space you last showed on that machine, else its first space, else a new space in its home folder). `cmd-r` now opens the review of the machine you reviewed last instead of the shown space's machine, and remembers it across a restart. Off the review, `ctrl-g /` is still the machine filter.

## 0.6.0

### Minor Changes

- [#190](https://github.com/eli0shin/horde/pull/190) [`68f6da2`](https://github.com/eli0shin/horde/commit/68f6da2318b65f8fb74ed2a1d4d67fd9e7196520) Thanks [@eli0shin](https://github.com/eli0shin)! - A program can name and focus the tab it opens with two labels on the terminal it starts: `herdr.tab_name=<name>` names the new tab once, when it lands unnamed (a later rename wins), and `herdr.focus_from=<terminal id>` focuses the new tab only in a window whose shown tab holds that terminal. Every other window places the tab and stays where it is, on any machine, on the desktop and on iPhone and iPad. This works whichever window or Herdr app placed the tab, so review can open its Diff and Review tabs with one `hc run` instead of `horde ls` and `horde do`, and a window on another computer doesn't move unless it's on the Review Queue. When the tab's program quits, the window goes back to the tab it was opened from.

## 0.5.3

### Patch Changes

- [#182](https://github.com/eli0shin/horde/pull/182) [`8eb084b`](https://github.com/eli0shin/horde/commit/8eb084bc52635f404b1f563b60dc06573ad3da1a) Thanks [@eli0shin](https://github.com/eli0shin)! - `send:` bindings have readable names in the which-key popup, the keys help and the palette: `ctrl-g ctrl-l` is "Clear screen", `alt-left` / `alt-right` "Word back" / "Word forward", `alt-backspace` "Delete word", `cmd-left` / `cmd-right` "Line start" / "Line end", and `cmd-backspace` "Delete to line start". Any other `send:` text shows the keys that type it, such as "Send ctrl-k" or "Send esc d", instead of a Rust escape like `Send \u{c}`.

## 0.5.2

### Patch Changes

- [#181](https://github.com/eli0shin/horde/pull/181) [`3d6786b`](https://github.com/eli0shin/horde/commit/3d6786b06a673ede44a3052cfb72d70a381ef0f6) Thanks [@eli0shin](https://github.com/eli0shin)! - Restart to update checks for the latest release before it restarts. When a newer release came out after Horde downloaded the one it offered, it downloads the newer one and restarts onto that, so one click updates you to the latest release with one restart, not two. If the check fails or you're offline, it restarts onto the download it already has.

## 0.5.1

### Patch Changes

- [#179](https://github.com/eli0shin/horde/pull/179) [`3dfb885`](https://github.com/eli0shin/horde/commit/3dfb885ae77e72ae40d3d94feb2e2911bf1a5c2d) Thanks [@eli0shin](https://github.com/eli0shin)! - The which-key popup lists a run of keys that does one thing in turn as one row: the tab digits after the prefix and with Cmd are `1–9 ➜ Go to tab`, Ctrl's space digits are `1–9 ➜ Go to space`, the agent rows after the prefix are `!–) ➜ Go to agent row` (`1–9 · 0` with Shift on the iOS key bar), and H/J/K/L or the arrows bound to one pane action's four directions are one row, such as `h j k l ➜ Focus the pane (Neovim-aware)` with Ctrl or `← ↓ ↑ → ➜ Focus the pane` with Cmd+Alt. A key your `keys.json` binds to something else keeps its own row.

## 0.5.0

### Minor Changes

- [#177](https://github.com/eli0shin/horde/pull/177) [`b91d197`](https://github.com/eli0shin/horde/commit/b91d1978035792bdc91c502fb566f2f2309cc4d5) Thanks [@eli0shin](https://github.com/eli0shin)! - A which-key popup shows the keys you can press next, like which-key in Neovim, in the window's top right corner. Press the prefix (`ctrl-g`) and it lists every key that can follow, at once: press one to run it, Backspace to go back a level, or Esc to close. Hold Ctrl, Cmd or Alt on its own for a tenth of a second and it lists every key that goes with that modifier (with Shift held too, that combination's); let go and it closes. A quick tap or a Ctrl+C shows nothing, and Shift alone never does. Each row shows the key, the action's icon where Horde has one, and its name, the same name the keys help and palette use, so your `keys.json` changes show up there too. On iPhone and iPad, a modifier or ⌃G tapped on the key bar shows the popup at once, and a hardware keyboard's held modifiers work as on the Mac.

### Patch Changes

- [#176](https://github.com/eli0shin/horde/pull/176) [`01887f9`](https://github.com/eli0shin/horde/commit/01887f96d328dc12c4661e73c6b05acb0d82415f) Thanks [@eli0shin](https://github.com/eli0shin)! - A key that starts a sequence (`ctrl-g`) no longer gives up after a second: it waits for the next key however long you take, on the desktop and on iPhone and iPad. Esc cancels it, and the Esc doesn't reach the terminal.

## 0.4.1

### Patch Changes

- [#172](https://github.com/eli0shin/horde/pull/172) [`8846c2c`](https://github.com/eli0shin/horde/commit/8846c2cfac017c38a84d11aa6b04c199a096d9d5) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad the key bar has Shift and End, right before the arrow keys. Shift works like ctrl, opt and cmd: tap it once for the next key, or twice to keep it on until you tap it again. It sends real Shift to the terminal, the same as the desktop: Shift with the arrows, Shift+Tab, Shift+Return, Shift+End, capital letters and shifted symbols, and with ctrl, opt or cmd. End sends the End key. Capitals and symbols like `:` typed with the on-screen keyboard's own Shift now reach programs that use the kitty keyboard protocol as shifted keys, instead of as their lowercase key.
  
  The iPad key bar now works like the iPhone's. It stays under the terminal with the keyboard up or down, its keys, paste and share scroll sideways when they don't fit, and a keyboard button pinned on the right puts the keyboard away or brings it back. That button replaces the iPad's Hide key. While a hardware keyboard is connected, the key bar is hidden on iPhone and iPad and the terminal gets the space. It comes back when the keyboard disconnects, with the on-screen keyboard as it was.

- [#163](https://github.com/eli0shin/horde/pull/163) [`c313e02`](https://github.com/eli0shin/horde/commit/c313e02e4cdabc87ea7c176c764096b225f3f7d1) Thanks [@eli0shin](https://github.com/eli0shin)! - Horde no longer quits when the terminal or `hc exec` it was opened from ends. `open Horde.app` passes that terminal's environment to the app, and herdr-core ends every process that still carries an ended exec's `HC_SCOPE` token. The window now starts itself again without the terminal's variables (`HC_SCOPE`, `HC_TERMINAL_ID`, `HC_TERMINAL_SOCKET`, `OSC7577_TOKEN`) before anything else runs. The `horde` CLI keeps them, as before.

## 0.4.0

### Minor Changes

- [#159](https://github.com/eli0shin/horde/pull/159) [`2f19b47`](https://github.com/eli0shin/horde/commit/2f19b476f2ddd34d310fd85649d487710ba6b6a7) Thanks [@eli0shin](https://github.com/eli0shin)! - The app is now called Horde, with the bundle ID `com.eli0shin.horde` on macOS and iOS and as its app id on Linux. It installs as `~/Applications/Horde.app` (on Linux `~/.local/share/horde`, with a "Horde" desktop entry), and its window, menus, toasts and messages say Horde. The command is `horde`; `herdr-frontend` still works beside it, with the same subcommands. Config now lives in `~/.config/horde` and state in `~/.local/state/horde`, and `$HORDE_HOME` replaces `$HERDR_FRONTEND_HOME` (every `HERDR_FRONTEND_*` variable is now `HORDE_*`). Downloads are named `horde-<version>-…` and come from `eli0shin/horde`. herdr-frontend 0.3.6 can't update itself to Horde: install it once with the `curl … | bash` line from the README, quit herdr-frontend, and run `horde migrate`. That moves the old config and state folders over (it leaves a dotfiles-linked config folder alone) and removes the old `herdr-frontend.app`.

## 0.3.6

### Patch Changes

- [#156](https://github.com/eli0shin/herdr-frontend/pull/156) [`fef3a8d`](https://github.com/eli0shin/herdr-frontend/commit/fef3a8dfb905d43b989b35be2a5fe1d43a7deb84) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad the connection to a core holds up better on mobile networks: the SSH session is compressed, so a reconnect on a slow link takes a fraction of the time; a quick switch to another app and back keeps the connection, so the panes come back at once; and a move from Wi-Fi to cellular, or the network coming back, tests or replaces the connection straight away instead of after up to a minute.

- [#158](https://github.com/eli0shin/herdr-frontend/pull/158) [`e72f952`](https://github.com/eli0shin/herdr-frontend/commit/e72f952fa0b6f2afde4a772ce1c4a0c662b9180a) Thanks [@eli0shin](https://github.com/eli0shin)! - The terminal no longer comes out a sliver short of another row. When the space left above the panes' last whole row is close to a full row, the tab bar and the sidebar's top row give up up to 6 pt of their padding (the tabs keep their size) and the panes get the extra row, so rows round to the nearest count instead of down. It follows splits, zooming a pane, the zoom, the font and window resizes, in the same frame, on the desktop and on iOS.

## 0.3.5

### Patch Changes

- [#145](https://github.com/eli0shin/herdr-frontend/pull/145) [`7057c0b`](https://github.com/eli0shin/herdr-frontend/commit/7057c0b48d32ccbcf7cbf4fcb325f41230ba1937) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone the key bar's keys scroll sideways and a pinned keyboard button shows or hides the keyboard; paste and hide are icons; the terminal runs into the bottom inset with the keyboard down; a long-press selection keeps the keyboard up.

- [#151](https://github.com/eli0shin/herdr-frontend/pull/151) [`30e46b3`](https://github.com/eli0shin/herdr-frontend/commit/30e46b3584805836395de1024c76be96767012e3) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, pasting an image or files (a copied photo, files copied in Files) into a terminal sends them to the machine the terminal runs on and pastes their paths there; HEIC images go as JPEG, and an image over 8 MB is made smaller to fit.

- [#153](https://github.com/eli0shin/herdr-frontend/pull/153) [`1c9e608`](https://github.com/eli0shin/herdr-frontend/commit/1c9e608b77a030f5b36edf27c5dd29d92dd0ab61) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad the key bar has a share button: it offers Photos or Files, and what's picked is sent to the machine the terminal runs on, with its paths there pasted into the terminal.

- [#149](https://github.com/eli0shin/herdr-frontend/pull/149) [`98db7d7`](https://github.com/eli0shin/herdr-frontend/commit/98db7d75cbbc1a709c0eca60858493d974704a96) Thanks [@eli0shin](https://github.com/eli0shin)! - The iOS and iPadOS app is on TestFlight: every release uploads a build for the team's internal testers, and `just testflight` uploads one from a Mac.

- [#154](https://github.com/eli0shin/herdr-frontend/pull/154) [`0994d76`](https://github.com/eli0shin/herdr-frontend/commit/0994d76582c882b377909cda534d86a8173af507) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad the share button's Photos picker numbers photos as they're picked and sends them in that order.

- [#150](https://github.com/eli0shin/herdr-frontend/pull/150) [`3ab65df`](https://github.com/eli0shin/herdr-frontend/commit/3ab65df6b61e1636dba4c1ced7bb2134d01784b7) Thanks [@eli0shin](https://github.com/eli0shin)! - Files and images pasted or dropped into a terminal on another machine show a toast with how far the upload got while it takes a while, and a file that can't be sent (over 8 MB, unreadable, refused) says why instead of being left out silently.

- [#146](https://github.com/eli0shin/herdr-frontend/pull/146) [`80d379f`](https://github.com/eli0shin/herdr-frontend/commit/80d379f25de05cffa1a618e7f4c2a6bfb965357e) Thanks [@eli0shin](https://github.com/eli0shin)! - The tab strip scrolls sideways when its tabs don't fit, and they keep their width. On the desktop a trackpad's sideways swipe, Shift and the wheel, or the plain wheel scrolls it (one notch, one step, landing in its frame; the wheel no longer steps through tabs). On iPhone and iPad a finger's swipe across the tabs scrolls them, and the sidebar button stays put; a tab held for half a second drags to a new place when moved, or opens its menu when let go. Showing a tab by any means (a key, a click, the picker, a new tab) scrolls it into view at once.

## 0.3.4

### Patch Changes

- [#142](https://github.com/eli0shin/herdr-frontend/pull/142) [`f3627c6`](https://github.com/eli0shin/herdr-frontend/commit/f3627c651df7827a4ed746df4df9a3d378db6b9f) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, the Agents sidebar's header drops its "Agents" title and adds Spaces and Settings buttons. Settings are native: a floating window on iPad and full screen on iPhone, with the font (a page of its own, with fonts added from Files), the font size (a stepper), and Machines, where each machine connects with a tap and can be edited, deleted or added, beside the machines the connected core relays and this device's key to copy.

- [#141](https://github.com/eli0shin/herdr-frontend/pull/141) [`125f1f3`](https://github.com/eli0shin/herdr-frontend/commit/125f1f3141b443d5d0fc9fe3069ad531cf43aa91) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, a three-line button at the tab strip's start and a swipe in from the left edge open the Agents sidebar, and a swipe to the left across it closes it. On iPhone and in iPad portrait it's a drawer over the terminal, which keeps its size, closed by a tap or a swipe beside or across it or by opening an agent; iPad landscape keeps pushing the terminal aside. A short tap on a terminal clears a selection before its click, as the pointer's does, and `just ios-sim` and `just ios-install` take a name with spaces.

- [#140](https://github.com/eli0shin/herdr-frontend/pull/140) [`aebb7f8`](https://github.com/eli0shin/herdr-frontend/commit/aebb7f8a6a005d4b37f022bf77ff32abcb064694) Thanks [@eli0shin](https://github.com/eli0shin)! - The working spinners no longer stutter or jump back a step when a popup, menu, dialog, copy mode's bar or the peek opens or closes. Those now draw in a surface of their own above the spinners, so the spinners keep turning in their own layers the whole time instead of being handed to the window and back, and the window no longer redraws for each step while a popup with no spinner of its own is open. The spinners also read the same clock as everything else the window animates, so a spinner the window draws (the picker's) and the sidebar's always show the same step.

- [#143](https://github.com/eli0shin/herdr-frontend/pull/143) [`2a013ac`](https://github.com/eli0shin/herdr-frontend/commit/2a013ac722340d2290c1ce4e5cdaccac68d9247a) Thanks [@eli0shin](https://github.com/eli0shin)! - A narrow sidebar row (the iPhone's drawer) truncates its ticket instead of drawing it under the workers chip.

- [#136](https://github.com/eli0shin/herdr-frontend/pull/136) [`c73d505`](https://github.com/eli0shin/herdr-frontend/commit/c73d5053c4b14952aa283a981240df62956c5c20) Thanks [@eli0shin](https://github.com/eli0shin)! - The update check, `herdr-frontend update` and `install.sh` read the latest release with the GitHub CLI's token when `gh` is installed and logged in, so they get GitHub's 5000 requests an hour instead of the 60 an address gets without one. The token goes to `curl` on its stdin, never in its arguments or on disk; without `gh`, or logged out, the check works as before.

## 0.3.3

### Patch Changes

- [#134](https://github.com/eli0shin/herdr-frontend/pull/134) [`24eacb6`](https://github.com/eli0shin/herdr-frontend/commit/24eacb63d25b1eb62c6a39324a87797ff67880c6) Thanks [@eli0shin](https://github.com/eli0shin)! - The app checks for a new release every hour instead of every 6 hours, and `update_check_minutes` in `settings.json` sets how often (at least 5 minutes; an edit applies without a restart). It also checks right after the machine wakes from sleep or the network comes back.

## 0.3.2

### Patch Changes

- [#132](https://github.com/eli0shin/herdr-frontend/pull/132) [`a5a664d`](https://github.com/eli0shin/herdr-frontend/commit/a5a664d06f1669d0bf5f0ad5e375e946d96f35f5) Thanks [@eli0shin](https://github.com/eli0shin)! - A machine whose core refuses its layout ("needs update" or "needs login") right after announcing a change is no longer read again and again in a tight loop. It's read again on the next change, a reconnect or a resync.

- [#122](https://github.com/eli0shin/herdr-frontend/pull/122) [`4745a4c`](https://github.com/eli0shin/herdr-frontend/commit/4745a4c017fe3f23636191799ade911046bad004) Thanks [@eli0shin](https://github.com/eli0shin)! - On macOS, right-clicking herdr-frontend's Dock icon shows its menu, with its window and Quit, instead of "Application Not Responding".

- [#127](https://github.com/eli0shin/herdr-frontend/pull/127) [`c4ade1c`](https://github.com/eli0shin/herdr-frontend/commit/c4ade1cc21617148ffdfa625569f5e5871b81e28) Thanks [@eli0shin](https://github.com/eli0shin)! - The frontend selection file, which tells Eli's tools whether to drive herdr-frontend or Herdr app, moved to herdr-frontend's own config folder: `~/.config/herdr-frontend/frontend` (or `$XDG_CONFIG_HOME/herdr-frontend/frontend`). The herdr TUI's `~/.config/herdr/frontend` is no longer read.

- [#128](https://github.com/eli0shin/herdr-frontend/pull/128) [`5834d41`](https://github.com/eli0shin/herdr-frontend/commit/5834d418650fbb0f544e78575698c79b819ef0fa) Thanks [@eli0shin](https://github.com/eli0shin)! - On Linux, Nerd Font icons, emoji, wide characters and characters the terminal font lacks are drawn as Ghostty draws them there. The prompt's icons showed as empty boxes before.

- [#120](https://github.com/eli0shin/herdr-frontend/pull/120) [`86cf491`](https://github.com/eli0shin/herdr-frontend/commit/86cf49143cca039d6c2ccc83f005553068010321) Thanks [@eli0shin](https://github.com/eli0shin)! - On Linux under Wayland, the working spinners turn in small surfaces of their own, so a spinner's step no longer redraws the window: with two agents working, the GPU is about 6% busy instead of 15%.

- [#131](https://github.com/eli0shin/herdr-frontend/pull/131) [`32785ef`](https://github.com/eli0shin/herdr-frontend/commit/32785ef9523ace23a429126c15f790c29223487b) Thanks [@eli0shin](https://github.com/eli0shin)! - The "Layout changed elsewhere" and "Layout kept changing elsewhere; edits were not saved" toasts are gone: when another screen's change to the layout overtakes an edit made here, the window just shows that layout. "Layout unavailable" now shows only when an edit, new tab, new space or split can't be made, never on its own from a background layout read.

- [#123](https://github.com/eli0shin/herdr-frontend/pull/123) [`18bd3e9`](https://github.com/eli0shin/herdr-frontend/commit/18bd3e925ad2403fd4b0c8baf343027aeb1a3c93) Thanks [@eli0shin](https://github.com/eli0shin)! - J and K move the selection in every popup without a text field: the settings dialog, the Machines dialog and a machine's menu, the machine filter, the sort menu, and the tab and terminal menus. H and L do what that popup's ← and → do. Popups with a field still type the letters.

- [#130](https://github.com/eli0shin/herdr-frontend/pull/130) [`a5cc25b`](https://github.com/eli0shin/herdr-frontend/commit/a5cc25ba3683a3d5f053f6447827c50e3ed37da6) Thanks [@eli0shin](https://github.com/eli0shin)! - Closing a tab that review opened (a Diff or Review tab) goes back to the Review Queue however it closes: its program quitting, or closing its tab or pane from herdr-frontend. Closing it from herdr-frontend used to show the tab to its left instead. Any tab a program opens from the shown tab goes back there when you close it.

- [#133](https://github.com/eli0shin/herdr-frontend/pull/133) [`fbeca53`](https://github.com/eli0shin/herdr-frontend/commit/fbeca53ca57cc302bf0f910b8358f3d1cef95101) Thanks [@eli0shin](https://github.com/eli0shin)! - Scrolling goes to the pane under the pointer, as in Herdr app, without focusing it. That includes a pane beside the focused one, and the window while another app is in front. Before, the wheel did nothing over a pane whose program takes the mouse or is on the alternate screen, such as an agent's chat, unless that pane was focused and the window was in front.

## 0.3.1

### Patch Changes

- [#118](https://github.com/eli0shin/herdr-frontend/pull/118) [`f28b675`](https://github.com/eli0shin/herdr-frontend/commit/f28b675af5d6df8e6ae299c90cbb91deb9c3d187) Thanks [@eli0shin](https://github.com/eli0shin)! - Releases build their Linux download. 0.3.0 has none: libghostty-vt's build took the release's tag for a Ghostty release of its own and stopped.

## 0.3.0

### Minor Changes

- [#107](https://github.com/eli0shin/herdr-frontend/pull/107) [`75636dd`](https://github.com/eli0shin/herdr-frontend/commit/75636dd84007ef44131d87771ef14155bf251ca8) Thanks [@eli0shin](https://github.com/eli0shin)! - herdr-frontend builds for iPhone and iPad (`docs/ios.md`): a UIKit host draws the app through Rune, connected to herdr-core on a machine over SSH with the app's own key, with the desktop's keymap on a hardware keyboard (held keys repeat), a key bar with Escape, latching modifiers and paste over the on-screen keyboard, which resizes the terminal, touch scrolling with iOS momentum, iOS-style touch selection with Copy and Paste, trackpad scrolling on iPad, the desktop's icon, and SF Mono or a font picked in Files. `just ios-sim` opens it in the simulator and `just ios-install` installs it on paired devices. Its screens come next.

### Patch Changes

- [#103](https://github.com/eli0shin/herdr-frontend/pull/103) [`778bb8c`](https://github.com/eli0shin/herdr-frontend/commit/778bb8c3b487dd5350db3fd05f89ab326c9c5653) Thanks [@eli0shin](https://github.com/eli0shin)! - The app icon fills its whole shape in the Dock and Finder on macOS 26 and later, with no gray tile around it. It's now an Icon Composer icon in an asset catalog; older macOS shows the same design.

- [#99](https://github.com/eli0shin/herdr-frontend/pull/99) [`0a99a56`](https://github.com/eli0shin/herdr-frontend/commit/0a99a56487cd4525fd80535075a2ad442998bdc5) Thanks [@eli0shin](https://github.com/eli0shin)! - On macOS, a window that quit unexpectedly no longer looks like it's still running. A program the window started just as it opened its control socket could keep that socket answering after the window was gone. The next launch then opened no window.

- [#114](https://github.com/eli0shin/herdr-frontend/pull/114) [`b31013f`](https://github.com/eli0shin/herdr-frontend/commit/b31013fe638ab8003dd7fac3d031fe493f6e5c4a) Thanks [@eli0shin](https://github.com/eli0shin)! - On macOS, `install.sh`, `herdr-frontend update` and the window's own update always install herdr-frontend into `~/Applications` and link the `herdr-frontend` command to it, so installing never needs sudo or admin rights. An older install's copy in `/Applications` moves there: it's removed where that needs no sudo, and otherwise left in place with one line saying so. A window restarts from the new copy.

- [#110](https://github.com/eli0shin/herdr-frontend/pull/110) [`eceeafe`](https://github.com/eli0shin/herdr-frontend/commit/eceeafe1138aa67f75bbd38d9b125250b7ec6d9a) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, a touch selection's handles stand on the highlight's edges instead of about a character and a half to their left.

- [#111](https://github.com/eli0shin/herdr-frontend/pull/111) [`a26c75b`](https://github.com/eli0shin/herdr-frontend/commit/a26c75b4ff40aeef71d185961bdef73d7ce4d736) Thanks [@eli0shin](https://github.com/eli0shin)! - On iPhone and iPad, a short tap on a terminal reaches a program that takes the mouse as a click at that cell, so taps open Pi's message groups; it still brings up the keyboard.

- [#94](https://github.com/eli0shin/herdr-frontend/pull/94) [`c3be2e7`](https://github.com/eli0shin/herdr-frontend/commit/c3be2e76072d3a7338bf05eeb0fe099bde57bf21) Thanks [@eli0shin](https://github.com/eli0shin)! - On Linux, Ctrl chords work: the keymap reads `ctrl-g` sequences and `ctrl-h/j/k/l` as Ctrl, and Ctrl+C, Ctrl+D and the rest reach the terminal. Before, Rune's report of Ctrl as its primary key made every one a Cmd chord.

- [#101](https://github.com/eli0shin/herdr-frontend/pull/101) [`4eba2e6`](https://github.com/eli0shin/herdr-frontend/commit/4eba2e66896f69d570c85771eb8e68df1d632f3b) Thanks [@eli0shin](https://github.com/eli0shin)! - On Linux, the terminal font is found among the installed fonts through fontconfig, as Ghostty finds it, so Operator Mono draws Book and its own Bold by style name instead of the bundled JetBrains Mono.

- [#105](https://github.com/eli0shin/herdr-frontend/pull/105) [`f651a66`](https://github.com/eli0shin/herdr-frontend/commit/f651a66df6928ece68ca8a753c0ec9d193449df3) Thanks [@eli0shin](https://github.com/eli0shin)! - On Linux (x86_64), `install.sh` installs herdr-frontend into `~/.local/share` with its desktop entry and icon and links the `herdr-frontend` command, and the app updates itself from releases there as on macOS: "Restart to update" in the window, or `herdr-frontend update`.

- [#100](https://github.com/eli0shin/herdr-frontend/pull/100) [`5776aea`](https://github.com/eli0shin/herdr-frontend/commit/5776aea0c218265ca438d712fa22051399f0992f) Thanks [@eli0shin](https://github.com/eli0shin)! - On Linux, `cmd` in `keys.json` is Super, and the default keys add Ghostty's Linux keys for what Omarchy's Super chords keep from the window: Ctrl+Shift+T/W for tabs, Ctrl+Shift+O/E to split, Ctrl+Alt+arrows to move between panes, Ctrl+Shift+Enter to zoom a pane, Ctrl+Shift+P for the palette, Ctrl+, for settings, Ctrl+= / Ctrl+- / Ctrl+0 to zoom, Ctrl+Shift+F to search, and Ctrl+Insert or Ctrl+Shift+C to copy.

- [#104](https://github.com/eli0shin/herdr-frontend/pull/104) [`9961067`](https://github.com/eli0shin/herdr-frontend/commit/9961067e56f7aa4107b25aff8a910871802e7c8e) Thanks [@eli0shin](https://github.com/eli0shin)! - Releases can build a Linux download: `herdr-frontend-<version>-linux-x86_64.tar.gz`, with the binary, its desktop entry and icon, and the license files.

- [#112](https://github.com/eli0shin/herdr-frontend/pull/112) [`889d0f8`](https://github.com/eli0shin/herdr-frontend/commit/889d0f84daf9265a8fd468eeaa8ac084521cfe29) Thanks [@eli0shin](https://github.com/eli0shin)! - On Linux, terminal text is closer to Ghostty's there: hinted like FreeType's light hinting, glyphs centered by whole pixels, and the cell sized from FreeType's whole-pixel font size, so Operator Mono at 20.4 pt gets Ghostty's cell. JetBrains Mono matches Ghostty's pixels; Operator Mono's hinting doesn't yet.

- [#98](https://github.com/eli0shin/herdr-frontend/pull/98) [`7c7c562`](https://github.com/eli0shin/herdr-frontend/commit/7c7c562861e9c9105275454fb0587b5ffe94a8cd) Thanks [@eli0shin](https://github.com/eli0shin)! - On Linux, the window has the app id `dev.herdr.frontend` for Hyprland's window rules, leaves its place and size to the compositor, and shows folders with `xdg-open`. The README's "With Hyprland" has Omarchy's rules.

## 0.2.1

### Patch Changes

- [#92](https://github.com/eli0shin/herdr-frontend/pull/92) [`1804bea`](https://github.com/eli0shin/herdr-frontend/commit/1804beae71860761eb79b2b9d59a23a38bd82c7a) Thanks [@eli0shin](https://github.com/eli0shin)! - What you type shows up about 15 ms sooner (the median, on a 60 Hz display). The frame that sends a key, an input method's commit or a click waits up to 4 ms for the program's echo and draws it. An echo that comes later draws in an urgent frame that doesn't wait for the display's next refresh. Output you didn't type, a flood included, keeps the display's pace and costs the GPU what it did.

- [#91](https://github.com/eli0shin/herdr-frontend/pull/91) [`36a4eee`](https://github.com/eli0shin/herdr-frontend/commit/36a4eeed6aeaab6c1a5b585df34c3aa5d67ba5fb) Thanks [@eli0shin](https://github.com/eli0shin)! - Terminal text in an installed font now sits centered in its cells where Ghostty draws it, within a fiftieth of a pixel. Before, every glyph was up to a quarter of a pixel off, to the left at some zooms and to the right at others, so narrow letters and icons in a column looked slightly out of line. The centered copies of the font are made the first time each size is drawn and kept in the state folder (`fonts/centered/`). Until they're ready, text draws as it did before.

- [#89](https://github.com/eli0shin/herdr-frontend/pull/89) [`b309bd9`](https://github.com/eli0shin/herdr-frontend/commit/b309bd97e64c8c27bc9eb72a9dc7c7883d24d75b) Thanks [@eli0shin](https://github.com/eli0shin)! - Resizing the window or zooming in or out now lays the panes out in the same frame. Before, panes stayed at their old size for one frame. Working spinners also move with their row in the same refresh every time. Before, a spinner could trail its row by one refresh, for example just after a window resize ended.

## 0.2.0

### Minor Changes

- [#79](https://github.com/eli0shin/herdr-frontend/pull/79) [`3bda7e3`](https://github.com/eli0shin/herdr-frontend/commit/3bda7e31d89829293d12bf17ed0e9e20445985c5) Thanks [@eli0shin](https://github.com/eli0shin)! - herdr-frontend installs with `curl -fsSL https://raw.githubusercontent.com/eli0shin/herdr-frontend/main/install.sh | bash` and keeps itself up to date: it downloads each new release in the background, says "herdr-frontend <version> is ready" at the bottom of the sidebar, and one click on Restart to update (or `herdr-frontend update` in a shell) swaps it in and restarts, with your terminals still running.

### Patch Changes

- [#82](https://github.com/eli0shin/herdr-frontend/pull/82) [`1656e05`](https://github.com/eli0shin/herdr-frontend/commit/1656e0573287e78f48703c9bad787d0e222fb5aa) Thanks [@eli0shin](https://github.com/eli0shin)! - The "herdr-frontend <version> is ready" notice now appears reliably: the update check and download no longer stall when the window connects to herdr-core at the same moment, and Restart to update no longer gets stuck on "Checking…" or "Restarting…". `herdr-frontend update` no longer says a window that's slow to answer is too old to restart.

## 0.1.4

### Patch Changes

- [#73](https://github.com/eli0shin/herdr-frontend/pull/73) [`96afb71`](https://github.com/eli0shin/herdr-frontend/commit/96afb7123eb438b561b954b5ea69512ad365e7d2) Thanks [@eli0shin](https://github.com/eli0shin)! - herdr-frontend uses far less GPU. A spinner step now redraws only the spinner instead of the whole window (Rune's macOS damage redraw). Each frame paints the window's background once, from the frame's clear, instead of filling it again under the tab area and every pane. And the window has no shadow anymore: macOS redrew it for every frame, which cost more than drawing the frame. Without it, the light line macOS drew along the window's edges is gone too, so tiled under SketchyBar the terminal background runs right up to the bar. Full screen on a 5K display, with agents working the GPU goes from 67% to 13% busy, and with a terminal streaming output from 70% to 25%.

- [#77](https://github.com/eli0shin/herdr-frontend/pull/77) [`38e07f6`](https://github.com/eli0shin/herdr-frontend/commit/38e07f6ca748121f369e222dc221a374dbf079c8) Thanks [@eli0shin](https://github.com/eli0shin)! - Working spinners no longer cost the GPU anything you'd notice. Each one turns in a small layer of its own, so a step redraws only that spinner and the rest of the window stays untouched. They also step 12 times a turn instead of 36, still once every 0.9 s. Full screen on a 5K display with an agent working, herdr-frontend goes from about 13% GPU busy to under 1%, about what it costs with no agent working. While a popup, menu, dialog or the peek is open, spinners turn the way they did before, so nothing draws over it.

## 0.1.3

### Patch Changes

- [#61](https://github.com/eli0shin/herdr-frontend/pull/61) [`33a378e`](https://github.com/eli0shin/herdr-frontend/commit/33a378e4847689eaa45db5e0650b1f3d1764bf9b) Thanks [@eli0shin](https://github.com/eli0shin)! - Keys, typed text and clicks a program tracks go out to the program in the frame that handled them, instead of sometimes waiting for the next one. `HERDR_FRONTEND_LATENCY=<file>` traces where each key's and click's time goes on its way to the screen, and `just latency` measures it on an isolated core (`docs/latency.md`).

- [#71](https://github.com/eli0shin/herdr-frontend/pull/71) [`5a62a27`](https://github.com/eli0shin/herdr-frontend/commit/5a62a27a7eb76df161e392040c3a0dd9a63cb390) Thanks [@eli0shin](https://github.com/eli0shin)! - Neovim started in the focused pane keeps herdr-frontend's grid with Herdr app open on the same core: when a program there turns on in-band size reports, herdr-frontend tells it its size again a moment later, after Herdr app has answered, so Neovim no longer lays out at Herdr app's grid.

- [#70](https://github.com/eli0shin/herdr-frontend/pull/70) [`f825c43`](https://github.com/eli0shin/herdr-frontend/commit/f825c4379127b3fb88afb9d7dbe94c068e9a9884) Thanks [@eli0shin](https://github.com/eli0shin)! - Neovim keeps herdr-frontend's grid with Herdr app open on the same core: a new pane's terminal starts at that pane's grid, and focusing a pane tells the program herdr-frontend's size again, so its first frame no longer comes out cut up and wrapped.

## 0.1.2

### Patch Changes

- [#63](https://github.com/eli0shin/herdr-frontend/pull/63) [`ce7f5d9`](https://github.com/eli0shin/herdr-frontend/commit/ce7f5d9641aa31ff96297e78618572c0a8093895) Thanks [@eli0shin](https://github.com/eli0shin)! - The app never writes its config folder (`~/.config/herdr-frontend`) any more, so `settings.json`, `keys.json`, themes and programs can live in dotfiles without diffs. Everything it writes now goes in `~/.local/state/herdr-frontend`: the window's place, the view, the sidebar's shared state, the Agents list's times, `keys.error`, the control socket, and the zoom. The zoom keys no longer change `settings.json`. Its `zoom` is the starting value, and editing it still changes the zoom. State files left in the config folder by older versions are moved over at the first launch.

- [#54](https://github.com/eli0shin/herdr-frontend/pull/54) [`efc7e6d`](https://github.com/eli0shin/herdr-frontend/commit/efc7e6d2868f33e6222eff5f9f41892573ac0b4a) Thanks [@eli0shin](https://github.com/eli0shin)! - Terminal text stays on its cells at every zoom. When zoomed (1.1 by default), each glyph sat a fraction of a pixel further off its column than the last. By the end of a long line the cursor, the selection and copy mode's cursor covered the wrong letters, and text crowded the Nerd Font icons beside it. Each glyph now sits on its own cell across the whole line, under the cursor and selection that mark it.

- [#62](https://github.com/eli0shin/herdr-frontend/pull/62) [`ca8be95`](https://github.com/eli0shin/herdr-frontend/commit/ca8be95672243b3389a97a855b13d43d97296aad) Thanks [@eli0shin](https://github.com/eli0shin)! - No more animations. Every change now shows in the frame that draws it: the sidebar opening and closing, panes splitting and resizing, popups, menus and the palette opening and closing, the palette's list moving, toasts, selections and hover highlights, and a mouse wheel's notch scrolling the sidebar, a popup list, the keys help or the tab strip. The only motion left is the working spinner, and every spinner on screen now points the same way at the same moment, as in Herdr app.

- [#58](https://github.com/eli0shin/herdr-frontend/pull/58) [`dc76e5e`](https://github.com/eli0shin/herdr-frontend/commit/dc76e5e5605c2c753a772f5a214ba98f854ad80f) Thanks [@eli0shin](https://github.com/eli0shin)! - In the Agents list, an orchestrator's colored left border follows the section it sits in: an idle orchestrator lifted to Working by a working worker gets the working border, and the same holds for Needs you and Done. Workers nested under an orchestrator have no border; their spinner or dot stays. Other rows are unchanged.

- [#56](https://github.com/eli0shin/herdr-frontend/pull/56) [`3730fa8`](https://github.com/eli0shin/herdr-frontend/commit/3730fa867eb3da95161cf5b95639812241591fad) Thanks [@eli0shin](https://github.com/eli0shin)! - The sidebar and chrome text draws in Operator Mono Medium, which gives it the weight of Herdr app's labels (Herdr app thickens its Book face with font smoothing). Terminals stay in Book. Tab pills and Agents rows are now as wide and tall as Herdr app's at the same zoom. Program icons in the Agents list, the PR finder and the peek take the program's color, as the tab bar's do, so Pi's is purple.

- [#60](https://github.com/eli0shin/herdr-frontend/pull/60) [`dc31c26`](https://github.com/eli0shin/herdr-frontend/commit/dc31c261355ad9d1ac9baa9d2fc8a0efb4ad53e3) Thanks [@eli0shin](https://github.com/eli0shin)! - Every pane shown in the window in front now keeps its terminal at the pane's size, not just the focused one. After a split, a close, a divider drag, a sidebar toggle, a window resize or a zoom, each pane redraws at its new size at once, without a click. Split panes are sized in whole terminal cells, so each terminal's grid reaches the divider. Divider drags snap to cell boundaries, and the resize keys (`alt-shift-h/j/k/l`) move a divider 5 columns across or 2 rows down per press. A grid that doesn't fill its pane's height sits at the pane's bottom, with the leftover above it. Space a pane hasn't filled yet shows the terminal's background, not the grey split-gap color.

- [#55](https://github.com/eli0shin/herdr-frontend/pull/55) [`a647043`](https://github.com/eli0shin/herdr-frontend/commit/a6470430cbecb1c75f00351811f7da4b7a3c8f7f) Thanks [@eli0shin](https://github.com/eli0shin)! - Popup lists (the command palette, the pickers, the settings and machine dialogs) are one flat list that the mouse wheel and trackpad scroll, leaving the selection where it is. A list that fits doesn't scroll, and the palette keeps its height as you move through it. Key hints in the palette, menus and keys help show your prefix key when a command has one (`ctrl-g t` for New tab, `ctrl-g shift-q` for Close tab), and another key only when it has none. The palette no longer offers "Reset to the default keys", and the tab strip no longer shows a `ctrl-g …` indicator while a prefix is pending.

- [#64](https://github.com/eli0shin/herdr-frontend/pull/64) [`b5b7860`](https://github.com/eli0shin/herdr-frontend/commit/b5b7860044777ccdfd8250ab5e758008cdfa6a3d) Thanks [@eli0shin](https://github.com/eli0shin)! - A program that redraws when its pane changes size (Pi, Neovim without in-band size reports, any full-screen program) no longer ends up torn, wrapped or shifted after the sidebar closes, a zoom, a window resize or a new pane taking its size. A shown pane now resizes its terminal as it sends its new size, so the program's redraw is read at the right grid.

- [#65](https://github.com/eli0shin/herdr-frontend/pull/65) [`a7b735b`](https://github.com/eli0shin/herdr-frontend/commit/a7b735b9a8e4463364400a44686b6c568e6f2bd6) Thanks [@eli0shin](https://github.com/eli0shin)! - A trackpad (and its momentum) or a free-spinning wheel scrolls a terminal's scrollback smoothly, by the pixel, instead of a line at a time. Distances are the same as before and the same as Herdr app's: a line per cell height of travel, times `terminal_scroll_speed`. The screen moves in the frame the scroll arrives, rather than after the terminal's worker answers. A notched mouse wheel still moves three whole lines a notch, and programs that track the mouse still get whole wheel events.

- [#57](https://github.com/eli0shin/herdr-frontend/pull/57) [`9242760`](https://github.com/eli0shin/herdr-frontend/commit/924276092be1cd69a2a7e794231f7acbc8ef9edb) Thanks [@eli0shin](https://github.com/eli0shin)! - The window no longer fights a tiling window manager. It saves its size and position only when it closes or quits, not on every resize, so it no longer records the corner AeroSpace parks hidden windows in or a frame AeroSpace gave it, and a saved place that's mostly off every display reopens centered. It never reopens zoomed or full screen. A double click on the tab strip or the sidebar's top row no longer zooms the window over the whole display and under AeroSpace's bar. Resizing no longer briefly gives the borderless window a title bar on every size change, which used up about half the UI thread while AeroSpace resized it.

## 0.1.1

### Patch Changes

- [#52](https://github.com/eli0shin/herdr-frontend/pull/52) [`af9a6cf`](https://github.com/eli0shin/herdr-frontend/commit/af9a6cff185006e92ec4412aa71114d8f77f3b9c) Thanks [@eli0shin](https://github.com/eli0shin)! - The macOS download is for Apple silicon only: the app is arm64, with no Intel build. Notarized releases now staple the notary ticket to the app rather than its zip, so the release job no longer fails after notarization.

## 0.1.0

### Minor Changes

- [#51](https://github.com/eli0shin/herdr-frontend/pull/51) [`378f17c`](https://github.com/eli0shin/herdr-frontend/commit/378f17c88a02cb7ad0e2b6c4002c3bb58c295fb4) Thanks [@eli0shin](https://github.com/eli0shin)! - Each release has a herdr-frontend .dmg for Apple silicon and Intel with its SHA-256, signed and notarized once the release secrets are set, and the app carries its license and third-party notices.

- [#49](https://github.com/eli0shin/herdr-frontend/pull/49) [`cbc2e1d`](https://github.com/eli0shin/herdr-frontend/commit/cbc2e1dcccf23b19e68eb024ca1de33739de41f5) Thanks [@eli0shin](https://github.com/eli0shin)! - Versioned releases: each release is tagged and published as a GitHub Release with its changelog, and `herdr-frontend --version` and the app bundle show the released version.
