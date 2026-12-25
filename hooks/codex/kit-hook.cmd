@echo off
rem kit-hook.cmd (event) (PowerShell edition): runs the program of the published kit on this PC (npm run publish:runtime puts it there). The plugin
rem Codex installs from GitHub holds no program; without a published kit nothing judges, and the start of a session says so. A published kit
rem that has lost its program refuses every call.
setlocal
set "KIT_RUNTIME=%CLAUDE_KIT_RUNTIME%"
if not defined KIT_RUNTIME if defined CLAUDE_HOME set "KIT_RUNTIME=%CLAUDE_HOME%\claude-kit-runtime"
if not defined KIT_RUNTIME if defined USERPROFILE set "KIT_RUNTIME=%USERPROFILE%\.claude\claude-kit-runtime"
if not defined KIT_RUNTIME goto lost
set "KIT_PROGRAM=%KIT_RUNTIME%\current\bin\kit-hook.exe"
if exist "%KIT_PROGRAM%" goto run
if exist "%KIT_RUNTIME%\current\hooks\codex\kit-hook.cmd" goto again
rem A copy from before the program is no loss.
if exist "%KIT_RUNTIME%\current\" goto none
rem A name with a dot is a copy that a publish still makes.
for /d %%d in ("%KIT_RUNTIME%\*") do for /f "delims=." %%n in ("%%~nxd") do if "%%n"=="%%~nxd" if exist "%%d\bin\kit-hook.exe" goto again
:none
if "%1"=="SessionStart" type "%~dp0no-program.json"
exit /b 0
:again
rem A publish between two such copies takes the link away for a moment.
"%SystemRoot%\System32\ping.exe" -n 2 127.0.0.1 >nul 2>nul <nul
if not exist "%KIT_PROGRAM%" goto lost
:run
"%KIT_PROGRAM%" %1 %2
exit /b %ERRORLEVEL%
:lost
if "%1"=="SessionStart" type "%~dp0lost-program.json"
if "%1"=="PreToolUse" type "%~dp0lost-program-call.json"
exit /b 0
