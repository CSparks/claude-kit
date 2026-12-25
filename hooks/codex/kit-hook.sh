#!/bin/sh
# kit-hook.sh <event>: runs the program of the published kit on this machine (npm run publish:runtime puts it there). The plugin
# Codex installs from GitHub holds no program; without a published kit nothing judges, and the start of a session says so.
program="${CLAUDE_KIT_RUNTIME:-${CLAUDE_HOME:-$HOME/.claude}/claude-kit-runtime}/current/bin/kit-hook"
[ -x "$program" ] && exec "$program" "$1"
[ "$1" = SessionStart ] && cat "$(dirname "$0")/no-program.json"
exit 0
