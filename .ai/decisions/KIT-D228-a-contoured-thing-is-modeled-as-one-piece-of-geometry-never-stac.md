---
id: KIT-D228
title: A contoured thing is modeled as one piece of geometry, never stacked from blocks
summary: Chris 2026-12-25 - never stack geometry where something has a contour; it is modeled, and a door with carved inserts is one piece of geometry.
date: 2026-12-26
supersedes: 
source: Chris 2026-12-25, road-generator realism session
implemented_by: 
no_work: the kit agent carries it with KIT-D227 the same turn
---


**Maintainer:** "And we should NEVER stacked geometry when something has a contour. It should be modeled. Like a door with carved inserts. that should be a door with one piece of geometry, not multiple rectangels slapped together."

**Decision:** anything with a contour (a carved panel, a moulding, a pressed or turned form) is modeled as one connected, closed surface. A door leaf with carved panels is one mesh: its panels, mouldings and edges are cut or shaped into it. Laying or stacking blocks to suggest a contour is a defect.

**Claude's reading, not his words:** things that are separate objects in life stay separate pieces: a knob, a hinge, glass, the frame a door hangs in. The measure: each such object is one connected closed surface with no block laid on it or sunk into it.

**Why:** stacked blocks read as "a bunch of rectangles", with sharp seams where a real contour runs on.

**Relates:** KIT-D227; road-generator RDG-D323.
