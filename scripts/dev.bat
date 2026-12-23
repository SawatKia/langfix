@echo off
rem Runs LangFix from source, for development. Close it from its tray icon.
rem It uses the same settings file as the installed LangFix.
setlocal
call "%~dp0_common.bat" setup || goto :fail

echo [1/2] Building
cargo build -p lf-app || goto :fail
call "%~dp0_common.bat" stop "target\debug\langfix.exe"

echo [2/2] LangFix is running. Look for its icon in the tray. This window waits until it quits.
"target\debug\langfix.exe"
if errorlevel 1 goto :fail
exit /b 0

:fail
echo [error] LangFix did not run. See the messages above.
call "%~dp0_common.bat" pause "%~nx0"
exit /b 1
