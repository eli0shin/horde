---
"herdr-frontend": patch
---
Your `keys.json` now sits on top of the default keys instead of replacing them. A key it binds still does what it says, and every default key it leaves out works too. An old copy of the defaults, like the one an iPhone or iPad got on its first launch, or a file you edited, now gets keys added since, such as `ctrl-g a` for the questions popup, on the next start, and the file is never changed. `ctrl-alt-shift-escape` no longer resets your keys or moves `keys.json` aside: Horde never rewrites or moves your key file.
