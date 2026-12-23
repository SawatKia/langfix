@echo off
rem Fresh install: builds LangFix, puts it in your user folder with default settings, starts it.
rem Your old settings are kept beside the new ones as config.old.toml. No administrator needed.
rem To keep your settings, use update.bat instead.
setlocal
call "%~dp0_common.bat" setup || goto :fail
set "TARGET=%LOCALAPPDATA%\Programs\LangFix"
set "CONFIG=%APPDATA%\LangFix\config.toml"

echo [1/4] Building
cargo build --release --locked -p lf-app || goto :fail

echo [2/4] Removing the old version
call "%~dp0_common.bat" stop "target\release\langfix.exe"
rem Forget how the old one was started by itself. Missing entries are fine.
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v LangFix /f >nul 2>nul
schtasks /Delete /TN LangFix /F >nul 2>nul
if exist "%CONFIG%" move /y "%CONFIG%" "%APPDATA%\LangFix\config.old.toml" >nul || goto :fail

echo [3/4] Installing
if not exist "%TARGET%" mkdir "%TARGET%" || goto :fail
copy /y "target\release\langfix.exe" "%TARGET%\langfix.exe" >nul || goto :fail
powershell -NoProfile -Command "$s = (New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath('Programs') + '\LangFix.lnk'); $s.TargetPath = $env:TARGET + '\langfix.exe'; $s.Save()"
if errorlevel 1 echo [note] No Start menu shortcut was made. LangFix works without it.

echo [4/4] Starting
start "" "%TARGET%\langfix.exe"
echo [ok] LangFix is installed in %TARGET%
echo      Right-click its tray icon to choose a hotkey, or when it starts by itself.
call "%~dp0_common.bat" pause "%~nx0"
exit /b 0

:fail
echo [error] LangFix was not installed. See the messages above.
call "%~dp0_common.bat" pause "%~nx0"
exit /b 1
