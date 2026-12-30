@echo off
rem What the npm scripts publish:runtime, publish:back, publish:followup and service:restart start, always for this checkout.
rem Runs this checkout's scripts; CLAUDE_KIT_PUBLISH=rust runs the program of the published kit instead (KIT-T2574), and
rem refuses when the published kit does not hold it yet.
setlocal
set "kit_scripts=%~dp0"
set "kit_home=%CLAUDE_HOME%"
if not defined kit_home set "kit_home=%USERPROFILE%\.claude"
set "kit_runtime=%CLAUDE_KIT_RUNTIME%"
if not defined kit_runtime set "kit_runtime=%kit_home%\claude-kit-runtime"
set "kit_program="
if exist "%kit_runtime%\current\rust\crates\kit-publish" if exist "%kit_runtime%\current\bin\kit.exe" set "kit_program=%kit_runtime%\current\bin\kit.exe"
if "%CLAUDE_KIT_PUBLISH%"=="rust" if not defined kit_program echo publish-runtime: CLAUDE_KIT_PUBLISH=rust, but "%kit_runtime%\current" holds no publisher in Rust; nothing was done 1>&2 & exit /b 1
set "kit_run=node "%kit_scripts%runtime-publish.mjs""
if "%~1"=="--restart-service" set "kit_run=node "%kit_scripts%publish-service.mjs""
if "%CLAUDE_KIT_PUBLISH%"=="rust" set "kit_run="%kit_program%" publish --repo "%kit_scripts%..""
%kit_run% %*
