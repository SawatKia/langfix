# CI only: installs LangFix twice and updates it on a throwaway machine, and checks the result.
# Don't run it on your own PC. It replaces your installed LangFix and its settings.
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for CI machines only.' }

$exe = "$env:LOCALAPPDATA\Programs\LangFix\langfix.exe"
$config = "$env:APPDATA\LangFix\config.toml"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

function Check($what, $ok) {
    if (-not $ok) { throw "FAILED: $what" }
    Write-Host "ok: $what"
}
function Run-Script($path) {
    cmd /c "call $path"
    if ($LASTEXITCODE -ne 0) { throw "$path returned $LASTEXITCODE" }
    Start-Sleep 3
}
function Running { @(Get-Process langfix -ErrorAction SilentlyContinue) }

Run-Script 'scripts\install.bat'
Check 'one LangFix runs, from the user folder' ((Running).Count -eq 1 -and (Running)[0].Path -eq $exe)
Check 'default settings are written' (Test-Path $config)
Check 'there is a Start menu shortcut' (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\LangFix.lnk")

# Choosing a start time in the settings file reaches Windows.
(Get-Content $config -Raw).Replace('when = "off"', 'when = "logon"') | Set-Content $config -NoNewline
Start-Sleep 5
Check 'starts at sign-in' ((Get-ItemProperty $run).LangFix -eq "`"$exe`" --scheduled")
(Get-Content $config -Raw).Replace('when = "logon"', 'when = "daily"') | Set-Content $config -NoNewline
Start-Sleep 5
Check 'starts daily' ((schtasks /Query /TN LangFix /XML | Out-String).Contains('T08:30:00'))
Check 'no longer at sign-in' (-not (Get-ItemProperty $run).LangFix)

# The task itself works, and a second copy leaves quietly.
$first = (Running)[0].Id
schtasks /Run /TN LangFix | Out-Null
Start-Sleep 4
Check 'the task does not start a second one' ((Running).Count -eq 1 -and (Running)[0].Id -eq $first)
Start-Process $exe '--quit' -Wait
Check '--quit closes it' ((Running).Count -eq 0)
schtasks /Run /TN LangFix | Out-Null
Start-Sleep 4
Check 'the task starts it' ((Running).Count -eq 1)

# update.bat in a clone, one commit behind.
$env:CARGO_TARGET_DIR = "$PWD\target"
$bare = "$env:RUNNER_TEMP\langfix.git"
$clone = "$env:RUNNER_TEMP\langfix clone"
git clone -q --bare . $bare
git -C $bare update-ref refs/heads/ci HEAD
git clone -q -b ci $bare $clone
New-Item -ItemType Junction -Path "$clone\target" -Target "$PWD\target" | Out-Null
$work = "$env:RUNNER_TEMP\langfix work"
git clone -q -b ci $bare $work
Add-Content "$work\README.md" "`nci"
git -C $work -c user.name=ci -c user.email=ci@example.invalid commit -qam ci
git -C $work push -q
$before = Get-Content $config -Raw
Push-Location $clone
Run-Script '"scripts\update.bat"'
Check 'the newest source is there' ((Get-Content README.md -Raw).TrimEnd().EndsWith('ci'))
Pop-Location
Check 'updated and running' ((Running).Count -eq 1 -and (Running)[0].Path -eq $exe)
Check 'settings are kept' ((Get-Content $config -Raw) -eq $before)
schtasks /Query /TN LangFix | Out-Null
Check 'the schedule is kept' ($LASTEXITCODE -eq 0)

# A fresh install starts over.
Run-Script 'scripts\install.bat'
Check 'old settings are set aside' ((Get-Content "$env:APPDATA\LangFix\config.old.toml" -Raw) -eq $before)
Check 'settings are the defaults again' ((Get-Content $config -Raw).Contains('when = "off"'))
schtasks /Query /TN LangFix 2>$null | Out-Null
Check 'the schedule is gone' ($LASTEXITCODE -ne 0)
Start-Process $exe '--quit' -Wait
exit 0
