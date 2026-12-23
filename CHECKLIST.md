# LangFix — Progress Checklist

Single source of truth for progress. IDs match `IMPLEMENTATION_PLAN.md`.

## Resume protocol (agents: read this first)

1. Read `PROJECT.md` → `IMPLEMENTATION_PLAN.md` (current phase section only) → this file.
2. Check **Current position** below. If a task is `[~]`, inspect `git log` / `git status` for its partial work before continuing.
3. Work the first `[ ]` or `[~]` task in the current phase. Do not skip ahead across phases unless the plan says the task is independent.
4. After finishing a task: mark it `[x]`, update **Current position**, add one line to the **Progress log**, and commit together with the code (`<ID>: <summary>`).
5. Hitting a **[FORK]**: mark the task `[?]`, write the question in **Blocked / forks**, and continue with any other unblocked task in the phase. If nothing is unblocked, stop.
6. A phase is done only when its **Done when** item is ticked.

Legend: `[ ]` todo · `[~]` in progress · `[x]` done · `[?]` blocked on a fork · `[-]` dropped (say why in the log)

## Current position

- Phase: P2
- Next task: P2.9, on a real Windows PC. Nothing else in P2 is left to write.
- Last updated: 2026-12-23

## Blocked / forks

| Task | Question | Status |
|---|---|---|
| P2.6 | Default hotkeys | decided: default `Shift+Enter`; presets + custom recording of any combo/tap/double-tap |
| F-TIER | Tiering model | decided 2026-12-01: open core (A) |
| D8 | Rules visibility | decided 2026-12-01: rules.toml + rule manager, open to free users |
| PL.8 | Payment + licence-key provider | open (tied to D4) |
| P3.6 | Core dictionary sources after licence check | open |
| P7.3 | Domain pack sources + licences | open |
| P7.6 | Settings UI tech | open |
| P8.1 | Product name / handle | open |
| P8.3 | Distribution + signing route (D4) | open |

---

## P0 — Repo and scaffolding
- [x] P0.1 Cargo workspace + stub crates
- [x] P0.2 Dual licence + README skeleton (no personal real name)
- [x] P0.3 CI: Linux (pure crates) + Windows (all)
- [x] P0.4 Python `tools/` uv project + pytest + ruff
- [x] P0.5 docs/PRIVACY.md
- [x] **Done when:** CI green on both OSes

## P1 — Layout engine
- [x] P1.1 Layout data model by physical key
- [x] P1.2 EN-US + TH Kedmanee tables in TOML, build.rs codegen
- [x] P1.3 `convert()`
- [x] P1.4 `detect_layout_of()`
- [x] P1.5 Proptest round-trip + golden cases
- [x] P1.6 `lf-cli convert`
- [x] **Done when:** 10k round-trip cases + golden file pass

## P2 — Manual mode MVP (Windows)
- [x] P2.1 Low-level hook thread, drop injected events
- [x] P2.2 Rolling buffer, reset on focus/mouse
- [x] P2.3 Read current input layout of foreground thread
- [x] P2.4 Inject: SendInput unicode + clipboard strategy (restore clipboard)
- [x] P2.5 Switch input layout after convert
- [x] P2.6 Hotkey engine in hook: Combo / ModTap / DoubleTap / SingleKey, pass-through, string grammar, per-app override
- [x] P2.6b Hotkey picker: presets + Record mode + conflict warnings
- [x] P2.7 Tray + optional toast
- [x] P2.8 Foreground exe + elevated-window skip
- [~] P2.9 Smoke matrix (fill below)
- [ ] **Done when:** one day of daily use, no stuck keys, no lost clipboard

P2.9 matrix (strategy that works / notes):

| App | Last word | Selection | Notes |
|---|---|---|---|
| Notepad | | | |
| Word | | | |
| Excel cell | | | |
| Chrome textarea | | | |
| VS Code | | | |
| Windows Terminal | | | |
| LINE desktop | | | |
| Outlook | | | |

How to fill it, with Thai and English both installed:

1. Run `lf-cli diagnose` first. It should say that all keys match for both keyboards.
2. Last word: in English, type `l;ylfu` and press the hotkey. It must become `สวัสดี`, and the next
   key must type Thai. Press again: it must go back.
3. Word most of all: on the Thai keyboard, type `ok hello` and press the hotkey. Windows text boxes
   ignore Thai letters that can't follow each other. If the app does too, `ok` loses letters.
4. Selection: select a few words and press the hotkey. Afterwards paste: the old clipboard must
   still be there, also after copying a picture or Excel cells first.
5. Hotkey with nothing typed: the app must do what it normally does with that key.
6. Then hold and release Shift, Ctrl and Alt and type a little. Nothing may be stuck.

Also try once: the grave key as language switch, Caps Lock on while typing Thai, each preset.

## P3 — Dictionary pipeline
- [ ] P3.1 docs/PACK_FORMAT.md
- [ ] P3.2 `lf-dict` Pack + PackStack + negative list
- [ ] P3.3 Shared normalisation spec + golden tests (Rust + Python)
- [ ] P3.4 `lf-cli pack build` / `pack inspect`
- [ ] P3.5 `build_pack.py` from source manifests
- [ ] P3.6 Core TH/EN sources + licences recorded **[FORK]**
- [ ] P3.7 Benchmarks (lookup < 1 µs, load < 50 ms)
- [ ] **Done when:** core packs build reproducibly with one command

## P4 — Thai segmentation and orthography
- [ ] P4.1 Thai orthography legality checker
- [ ] P4.2 English plausibility (generated bigram table)
- [ ] P4.3 newmm-style segmenter + coverage
- [ ] P4.4 `parity.py` vs PyThaiNLP
- [ ] P4.5 Tune: mismatch < 1%, 30-char chunk < 200 µs
- [ ] **Done when:** parity report committed and meets target

## P5 — Detector and evaluation
- [ ] P5.1 `decide()` API
- [ ] P5.2 Skip rules
- [ ] P5.3 Scoring + margin (constants in config)
- [ ] P5.4 OOV policy
- [ ] P5.5 `gen_testset.py` (wrong-layout via `lf-cli convert`)
- [ ] P5.6 `lf-cli eval`
- [ ] P5.7 CI gate (FP ≤ 0.1%, recall ≥ 95%)
- [ ] **Done when:** core + it-dev eval sets meet targets

## P6 — Auto mode
- [ ] P6.1 Buffer v2: boundaries + idle timeout
- [ ] P6.2 Password field / secure desktop / per-app rules
- [ ] P6.3 Auto pipeline wired
- [ ] P6.4 Revert via main hotkey within window (+ optional Backspace)
- [ ] P6.5 `lf-rules`: rules.toml parse/precedence/lookup/hot reload + toast "never convert" / "always convert to…" + personal dictionary
- [ ] P6.5a Rule manager v1 (open file + preview table)
- [ ] P6.5b `Learner` trait → RuleChange + REJECT/MISS/ACCEPT events + NoopLearner
- [ ] P6.6 Per-app injection overrides
- [ ] P6.7 Latency + idle-CPU instrumentation (no content)
- [ ] P6.8 One-week dogfood, regressions into eval
- [ ] **Done when:** no unrecoverable FP in one week; regressions pass

## PL — Learning engine (Pro)
- [ ] PL.1 Private repo `lf-learn-pro` + `pro` feature wiring
- [ ] PL.2 Pattern key (same canonical form as rules) + normalisation tests
- [ ] PL.3 SQLite counter store (background writer)
- [ ] PL.4 Promotion logic: >N, flip, reset, per-app split, decay, never touch user rules
- [ ] PL.5 ProLearner → RuleChange → rules.toml (`source = "learned"`)
- [ ] PL.6 "Learned" toast + Undo
- [ ] PL.7 Pro rule-manager extras: counters, hits, clear learned data
- [ ] PL.8 Offline licence key **[FORK]**
- [ ] PL.9 Replay eval (mistakes per pattern ≤ N+1)
- [ ] PL.10 Free / Pro build matrix
- [ ] **Done when:** replay eval passes + dogfood shows no repeat FPs

## P7 — Profiles and domain packs
- [ ] P7.1 Profile config schema
- [ ] P7.2 Auto-profile by exe + tray override
- [ ] P7.3 Domain pack sources **[FORK]**
  - [ ] it-dev
  - [ ] medical
  - [ ] engineering
  - [ ] finance-accounting
  - [ ] legal
  - [ ] academic
  - [ ] digital-marketing
- [ ] P7.4 Per-domain eval sets + CI gates
- [ ] P7.5 User word-list import
- [ ] P7.6 Settings UI (hotkey picker + full rule manager) **[FORK]**
- [ ] **Done when:** ≥ 3 domain profiles pass the gates

## P8 — Packaging, release, donations
- [ ] P8.1 Name / repo / handle **[FORK]**
- [~] P8.2 Portable zip + installer + autostart
- [ ] P8.3 Signing route + SHA-256 hashes **[FORK]**
- [ ] P8.4 Update check (notify only)
- [ ] P8.5 README: install, privacy, AV FAQ, donations, pack guide
- [ ] P8.6 winget manifest (optional)
- [ ] P8.7 Release v0.1.0

---

## Progress log

Format: `YYYY-MM-DD | task | result | note`

- 2026-11-30 | — | plan created | PROJECT.md, IMPLEMENTATION_PLAN.md, CHECKLIST.md; implementation not started
- 2026-12-01 | — | plan updated | auto/manual/revert hotkey (D5), learning engine (D6, phase PL), Free/Pro tiering fork F-TIER (D7)
- 2026-12-01 | — | plan updated | F-TIER = open core; rules.toml + rule manager open to all (D8); hotkey presets + custom recording (P2.6/P2.6b)
- 2026-12-23 | P0.1-P0.5 | done except a CI run | 12 crates, the later ones as stubs. CI green on both OSes the same day
- 2026-12-23 | P1.1-P1.6 | done | Thai table also compared with the XKB Thai layout of Linux: all 47 keys agree. Two examples in the plan were wrong and are fixed: `what` is `ไ้ฟะ`, and `eft` is `ำดะ`
- 2026-12-23 | P2.1-P2.8 | written, tested in Wine only | `langfix.exe` passes `crates/lf-app/tests/end_to_end.rs` in Wine 9 with an English keyboard. No real Windows app tried
- 2026-12-23 | P2.2 | differs from plan | window changes are noticed by comparing the front window at each key press, not with a WinEvent. That event arrives late and could wipe the first letters typed
- 2026-12-23 | P2.6 | differs from plan | LangFix sends Ctrl+C to look for a selection only after a drag, double click, Shift+arrow or Ctrl+A, and never in terminals, where Ctrl+C stops the running program. Double taps of keys that type text are refused. "Toggle auto mode" waits for P6, when there is an auto mode
- 2026-12-23 | P2.7 | differs from plan | tray, menu and notifications use Win32 directly, without `tray-icon` and `muda`. Fewer dependencies in a program that sees every key
- 2026-12-23 | P2.2 | added | Thai Windows often switches language with the grave key, which then types nothing. LangFix reads that setting, so it does not delete one character too many
- 2026-12-23 | P2.6 | question for the maintainer | `Shift+Enter` right after a word converts it, also when a new line was meant (LINE, Slack). Unavoidable in manual mode. Keep it as the default?
- 2026-12-23 | P8.2 | part done early, asked by the maintainer | tray menu "Start by itself": at sign-in (Run entry), daily or once (scheduled task). `scripts\` has dev, test, build, install and update for Windows. Zip, MSI and uninstall are still open
- 2026-12-23 | P2.1-P2.8 | pass on real Windows in CI | also Thai typing, language switching and Caps Lock, with the Thai keyboard of Windows. All 96 characters of the table agree with it
- 2026-12-23 | P2.4 | bug found and fixed | Windows text boxes drop illegal Thai sequences: `hello` on the Thai keyboard shows `สสน`. LangFix counted the dropped letters and removed too much. It now reads the text box before removing. Word and other apps with their own text engine are not covered, see P2.9
