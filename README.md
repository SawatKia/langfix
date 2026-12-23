# LangFix

Fixes text typed with the wrong keyboard language, Thai (Kedmanee) and English (US), on Windows.

You type `l;ylfu`, press the hotkey, and it becomes `สวัสดี`. Press again to get it back.

**Status:** manual mode only, not yet tried with real apps or a Thai keyboard. Automatic conversion comes
later, see [CHECKLIST.md](CHECKLIST.md).

## What it does now

- Converts the last word you typed, or the text you selected, when you press the hotkey.
- Switches the keyboard to the language of the converted text, so you can keep typing.
- Leaves the key press to the app when there is nothing to convert.
- Lets you pick the hotkey from the tray menu, or record your own.

## Install on Windows

Needs [Rust](https://rustup.rs) and Git. No administrator needed. Double-click or run:

| Script | What it does |
|---|---|
| `scripts\install.bat` | Fresh install: builds LangFix, installs it for your user with default settings, starts it |
| `scripts\update.bat` | Gets the newest source and replaces the installed version. Keeps your settings |
| `scripts\build.bat` | Only builds, into `target\release` |
| `scripts\dev.bat` | Runs LangFix from source |
| `scripts\test.bat` | Format check, lints and tests. `test.bat full` adds the tests that take over the keyboard |

A fresh install sets your old settings aside as `config.old.toml`.

LangFix has no window, only a tray icon. Right-click it for the menu. To check that Windows and
LangFix agree on your keyboards, run `cargo run -p lf-cli -- diagnose`.

## Starting by itself

Tray menu, "Start by itself": when you sign in to Windows, every day at a time, or once on a date
and time. LangFix must stay where it is for this to work, so install it first. If the PC was off or
you were signed out at that time, Windows starts LangFix at the next chance.

## Hotkey

The default is `Shift+Enter`. Chat apps use that for a new line, and in manual mode LangFix can't
tell which one you mean: right after typing a word, it converts the word. If you write many lines
in LINE or Slack, pick another hotkey, or change it for that app only.

Settings are in `%APPDATA%\LangFix\config.toml` (tray menu, "Open settings file"). LangFix reloads
the file when you save it. The comments in it explain every setting.

## Known limits

- Windows that run as administrator can't be edited, because Windows blocks it.
- Programs that send key presses themselves, such as key remappers, make LangFix forget the
  current word. Set `accept_injected_keys = true` if you use one.
- Some apps ignore Thai letters that can't follow each other, so part of an English word typed on the
  Thai keyboard never arrives. LangFix handles this in standard Windows text boxes. In an app that
  draws its own text and does the same, it could remove a few characters too many. Undo with Ctrl+Z.
- Thai Pattachote and English layouts other than QWERTY are ignored.

## Privacy

Nothing leaves your PC and nothing you type is stored. Details: [docs/PRIVACY.md](docs/PRIVACY.md).

## Tests

`scripts\test.bat`, or `cargo test --workspace` on any OS. `test.bat full` also runs the real program
against a real text box. It takes over the keyboard and clipboard for about 30 seconds, so don't
type meanwhile.

## Donations

To be added.

## Licence

MIT or Apache-2.0, as you prefer.
