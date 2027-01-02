# Measuring, handing off, and running programs
before: A benchmark, a hand-off for him to try, a game run or a device

## device-away
- **An unreachable device is a maintainer action, announced at once (KIT-D094).** A Deck,
  phone or host that does not answer gets one line to the maintainer ("Deck unreachable —
  wake it and connect Wi-Fi") the moment it is seen. Never a background wait, poll loop or
  watcher on it: the kit's deploy scripts exit at once, and so does the orchestrator.
