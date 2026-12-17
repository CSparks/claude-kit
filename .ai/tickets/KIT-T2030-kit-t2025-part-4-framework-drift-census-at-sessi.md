---
id: KIT-T2030
title: KIT-T2025 part 4: framework drift census at session start and a Stop gate for framework work a session made and left uncommitted or unpushed
type: feature
status: todo
priority: medium
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:11:34Z
updated: 2026-12-17T19:11:34Z
parent: KIT-T2025
---

## Description
Part of KIT-T2025. Session-start orient lists every framework checkout on the machine (every <dev>/*/rapid-game plus registered ones) that holds uncommitted, unpushed or stashed work with its age, read-only (git --no-optional-locks). A Stop gate blocks a session ending while framework files it wrote sit uncommitted, or its checkout holds commits not on origin/main.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] Session-start orientation lists every framework checkout on the machine holding uncommitted, unpushed or stashed work with its age, read only, reusing a census under five minutes old
- [x] A Stop gate blocks a session ending while a framework file it wrote is uncommitted or its framework checkout holds commits not on origin/main, once per distinct set, and never holds a session that wrote no framework file

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2025, KIT-T2028

## History
- [2026-12-17 19:11] (created) feature — KIT-T2025 part 4: framework drift census at session start and a Stop gate for framework work a session made and left uncommitted or unpushed
- [2026-12-17 19:32] (comment) criterion added: Session-start orientation lists every framework checkout on the machine holding uncommitted, unpushed or stashed work with its age, read only, reusing a census under five minutes old
- [2026-12-17 19:32] (comment) criterion added: A Stop gate blocks a session ending while a framework file it wrote is uncommitted or its framework checkout holds commits not on origin/main, once per distinct set, and never holds a session that wrote no framework file
- [2026-12-17 19:32] (comment) ticked: Session-start orientation lists every framework checkout on the machine holding uncommitted, unpushed or stashed work with its age, read only, reusing a census under five minutes old
- [2026-12-17 19:32] (comment) ticked: A Stop gate blocks a session ending while a framework file it wrote is uncommitted or its framework checkout holds commits not on origin/main, once per distinct set, and never holds a session that wrote no framework file
