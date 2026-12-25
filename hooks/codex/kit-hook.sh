#!/bin/sh
# kit-hook.sh <event>: runs the program of the published kit on this machine (npm run publish:runtime puts it there). The plugin
# Codex installs from GitHub holds no program; without a published kit nothing judges, and the start of a session says so. A
# published kit that has lost its program refuses every call.
say() { cat "$(dirname "$0")/$1"; }
lost() {
  [ "$1" = SessionStart ] && say lost-program.json
  [ "$1" = PreToolUse ] && say lost-program-call.json
  exit 0
}
home="${CLAUDE_HOME:-${HOME:+$HOME/.claude}}"
runtime="${CLAUDE_KIT_RUNTIME:-${home:+$home/claude-kit-runtime}}"
[ -n "$runtime" ] || lost "$1"
program="$runtime/current/bin/kit-hook"
[ -x "$program" ] && exec "$program" "$1"
had=
if [ -e "$runtime/current/hooks/codex/kit-hook.sh" ]; then
  had=1
elif [ ! -d "$runtime/current" ]; then
  # A copy that a publish still makes begins with a dot, which the pattern passes over.
  for copy in "$runtime"/*/bin/kit-hook; do [ -x "$copy" ] && had=1; done
fi
if [ -n "$had" ]; then
  sleep 1
  [ -x "$program" ] && exec "$program" "$1"
  lost "$1"
fi
[ "$1" = SessionStart ] && say no-program.json
exit 0
