---
"herdr-frontend": patch
---
An agent's time in the Agents list is now when it actually changed state, not when this device first noticed. If an agent finished at 1 PM, every device, including a phone or another computer you open at 2 PM, shows one hour. Agents within a section sort by that time too, and it survives herdr-core restarts.
