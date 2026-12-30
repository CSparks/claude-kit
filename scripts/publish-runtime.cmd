@echo off
rem What the npm scripts publish:runtime, publish:back, publish:followup and service:restart start, always for this checkout.
rem Runs `kit publish` of the published kit, and refuses when that holds none. CLAUDE_KIT_PUBLISH=node runs this checkout's
rem scripts instead, the way back and the way in on a machine without a published kit (KIT-T2574).
setlocal
set "kit_scripts=%~dp0"
set "kit_home=%CLAUDE_HOME%"
if not defined kit_home set "kit_home=%USERPROFILE%\.claude"
set "kit_runtime=%CLAUDE_KIT_RUNTIME%"
if not defined kit_runtime set "kit_runtime=%kit_home%\claude-kit-runtime"
set "kit_run="
if exist "%kit_runtime%\current\rust\crates\kit-publish" if exist "%kit_runtime%\current\bin\kit.exe" set "kit_run="%kit_runtime%\current\bin\kit.exe" publish --repo "%kit_scripts%..""
if "%CLAUDE_KIT_PUBLISH%"=="node" set "kit_run=node "%kit_scripts%runtime-publish.mjs""
if "%CLAUDE_KIT_PUBLISH%"=="node" if "%~1"=="--restart-service" set "kit_run=node "%kit_scripts%publish-service.mjs""
if not defined kit_run echo publish-runtime: "%kit_runtime%\current" holds no publisher; nothing was done. CLAUDE_KIT_PUBLISH=node runs the one of this checkout 1>&2 & exit /b 1
%kit_run% %*
