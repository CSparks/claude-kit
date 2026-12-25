@echo off
rem kit-hook.cmd (event) (PowerShell edition): runs the program of the published kit on this PC (npm run publish:runtime puts it there). The plugin
rem Codex installs from GitHub holds no program; without a published kit nothing judges, and the start of a session says so.
setlocal
set "KIT_PROGRAM=%USERPROFILE%\.claude\claude-kit-runtime"
if defined CLAUDE_HOME set "KIT_PROGRAM=%CLAUDE_HOME%\claude-kit-runtime"
if defined CLAUDE_KIT_RUNTIME set "KIT_PROGRAM=%CLAUDE_KIT_RUNTIME%"
set "KIT_PROGRAM=%KIT_PROGRAM%\current\bin\kit-hook.exe"
if not exist "%KIT_PROGRAM%" goto none
"%KIT_PROGRAM%" %1 %2
exit /b %ERRORLEVEL%
:none
if "%1"=="SessionStart" type "%~dp0no-program.json"
exit /b 0
