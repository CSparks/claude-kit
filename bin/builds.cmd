@echo off
rem Runs the published kit runtime's copy of the script; CLAUDE_KIT_LIVE=1 runs this checkout's copy (KIT-T1633).
setlocal
set "kit_script=scripts\broker\build-status.mjs"
set "kit_target=%~dp0..\%kit_script%"
set "kit_home=%CLAUDE_HOME%"
if not defined kit_home set "kit_home=%USERPROFILE%\.claude"
set "kit_runtime=%CLAUDE_KIT_RUNTIME%"
if not defined kit_runtime set "kit_runtime=%kit_home%\claude-kit-runtime"
if not "%CLAUDE_KIT_LIVE%"=="1" if exist "%kit_runtime%\current\%kit_script%" set "kit_target=%kit_runtime%\current\%kit_script%"
node "%kit_target%" %*
