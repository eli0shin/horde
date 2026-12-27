---
"herdr-frontend": patch
---

Horde recovers in seconds when a connection or a terminal stops answering. It connects again beside the old connection and keeps whichever answers first. A terminal that doesn't answer is tried again for as long as it exists. What you type meanwhile is kept and sent in order once there's an answer.
