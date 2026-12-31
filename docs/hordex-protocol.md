# How Horde and Hordex talk

[Hordex](https://github.com/eli0shin/hordex) is Eli's iPhone and iPad keyboard. With text selected in a terminal, two
thumbs on it move the ends of that selection (ticket 211). A keyboard can't change an app's selection, so the two apps
talk: Horde by the content type of its text box, Hordex by typing short messages that Horde catches.

`crates/mobile/src/hordex-protocol-v1.json` has examples of both, and Hordex has the same file
(`ios/HEXMobileTests/Fixtures/hordex-protocol-v1.json`). Its tests write each message and Horde's read them.

## Horde to Hordex: the text box's content type

| In the text box | Nothing selected in the terminal | Text selected in the terminal |
| --- | --- | --- |
| Pi's prompt, or the answer to a question | `com.eli0shin.horde.prompt` | `com.eli0shin.horde.prompt.selection` |
| A shell or another program | none | `com.eli0shin.horde.selection` |

- While a popup covers the terminal, its selection isn't named. The answer to a question is in one.
- What's selected is never said, nor how much of it or where.
- Horde tells iOS the text changed when the name does. Otherwise a keyboard gets the name one change late.

## Hordex to Horde: messages

A message is inserted as text (`insertText`), in one piece:

```
U+10FFFD 1;drag;thumbs;startX;startY;endX;endY U+10FFFC
```

without the spaces. Between the marks it's ASCII.

| Field | Value |
| --- | --- |
| `1` | The version |
| `drag` | 0 to 9999. Random when the keyboard loads, one more for each drag, and 0 after 9999. |
| `thumbs` | `3` both are down, `1` only the left, `2` only the right, `0` neither: the drag is over |
| `startX`, `startY` | How far the start of the selection has been moved since the drag began |
| `endX`, `endY` | The same for the end |

- Distances are whole tenths of a point, from -999999 to 999999. Right and down are positive.
- The start is the left thumb's end for the whole drag, also once the ends have crossed.
- Each message has the totals, so a lost one costs nothing. At most one is sent a frame, and none when nothing changed.
- Hordex checks the name before each message and stops once it doesn't say `selection`.

Hordex decides which thumb has which end, how long both are held first, and how much further a fast slide goes. A thumb
sliding along drifts up or down a little, and Hordex leaves that out. Horde decides what a distance is in characters and
lines, what happens at the edges, and all that shows.

## What Horde does with them

- It catches messages at all times, so none reaches a terminal or a prompt.
- iOS can join messages to each other and to letters. Horde takes them in order and types what's outside the marks.
- A message it can't read is dropped whole. A start mark with no end drops the rest of that insert, and an end mark with
  no start drops what's before it.
- A drag is over at `thumbs` 0, and also when the selection goes, a handle is touched, the keyboard goes or is switched,
  or the app is left. Later messages with its number are ignored. So are those of a drag that came with nothing selected,
  so it can't take a later selection.
- iOS adds the messages to its own copy of the text. Horde tells it the text changed on the next frame after the drag.

## Changing it

- The name is words after `com.eli0shin.horde`, split by dots. Hordex ignores the ones it doesn't know, so Horde can add
  one.
- Version 1 and its examples never change. Another format gets the next number and its own examples, and Horde says that
  it takes it by adding a word, such as `v2`. An older Hordex keeps sending 1.
- A Hordex from before this protocol knows only the whole name `com.eli0shin.horde.prompt`. With any other, it shows its
  suggestion bar in Pi's prompt.
