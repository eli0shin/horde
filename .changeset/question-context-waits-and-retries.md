---
"herdr-frontend": patch
---
The questions popup now waits up to 30 seconds for a question's context, up from 5, so a busy machine still gets to show it. If it takes longer than that, the popup keeps saying the context is loading and tries again while it stays open, instead of showing "No context". Other lookups that run on a machine, such as a checkout's branch, now also get their full time limit, where before they gave up after 10 seconds.
