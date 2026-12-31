@if not exist "%~dp0..\kit-build.exe" goto node
@"%~dp0..\kit-build.exe" --shim cargo-nextest %*
@exit /b %errorlevel%
:node
@node "%~dp0..\..\scripts\broker\build-run.mjs" cargo-nextest %*
