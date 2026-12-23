# Privacy

LangFix sees every key you press, because that is the only way to fix the last word. This is what
it does with them.

**Kept in memory only:** the keys typed since the caret last moved, 1,000 at most. They are
forgotten when you click, press Enter, Tab, Esc or an arrow key, switch windows, or quit.

**Stored on disk:** `%APPDATA%\LangFix\config.toml`, which holds your settings and nothing you
typed. If you choose that LangFix starts by itself, Windows also stores where `langfix.exe` is.

**Sent anywhere:** nothing. LangFix has no network code, no telemetry and no update check.

**Logged:** nothing. There is no log file, and code that prints or logs key presses is not
accepted.

**Password fields:** classic Windows password boxes are skipped. Password fields in browsers and
in apps that draw their own controls are not recognised yet (planned as P6.2). What you type there
is treated like any other text: kept in memory only and forgotten as described above.

**Clipboard:** to convert selected text, LangFix copies it with Ctrl+C, reads it, and puts back what
was on the clipboard. It marks what it puts there so that Windows leaves it out of clipboard history
and cloud sync. The copy made by the app itself can still show up in clipboard history. LangFix
never does this in terminals.
