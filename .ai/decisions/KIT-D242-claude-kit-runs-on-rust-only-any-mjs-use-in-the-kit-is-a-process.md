---
id: KIT-D242
title: Claude Kit runs on Rust only; any .mjs use in the kit is a process failure
summary: 
date: 2026-12-29
supersedes: 
source: 
implemented_by: 
no_work: 
---


**Maintainer:** "If you're using .mjs instead of rust for anything in Claude Kit, that's a process failure."
Earlier the same day: "was that .mjs stuff Claude it, because it shouldn't be using that shit anymore."

**Decision:** Nothing in Claude Kit runs as .mjs under Node: hooks, the q, t and cap commands, scripts, broker and services are Rust. Running an .mjs from the kit is a process failure.

**Why:** the kit is meant to run on Rust; node .mjs use is a process failure in his words.
