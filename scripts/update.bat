@echo off
rem Gets the newest source, builds it and replaces the installed LangFix. Keeps your settings
rem and how it starts by itself. If anything fails before the swap, the old version keeps running.
setlocal
call "%~dp0_common.bat" setup || goto :fail
set "TARGET=%LOCALAPPDATA%\Programs\LangFix"
if not exist "%TARGET%\langfix.exe" (
    echo [error] LangFix is not installed yet. Run install.bat first.
    goto :fail
)

if "%~1"=="pulled" goto :build
rem In one block, because the pull can change this very file while it runs. Then start it anew.
echo [1/3] Getting the newest source
(
    git pull --ff-only
    if errorlevel 1 goto :fail
    call "%~f0" pulled
    exit /b
)

:build
echo [2/3] Building
cargo build --release --locked -p lf-app || goto :fail

echo [3/3] Replacing the installed version
call "%~dp0_common.bat" stop "target\release\langfix.exe"
copy /y "target\release\langfix.exe" "%TARGET%\langfix.exe" >nul || goto :fail
start "" "%TARGET%\langfix.exe"
echo [ok] LangFix is up to date and running.
call "%~dp0_common.bat" pause "%~nx0"
exit /b 0

:fail
echo [error] LangFix was not updated. See the messages above.
call "%~dp0_common.bat" pause "%~nx0"
exit /b 1
