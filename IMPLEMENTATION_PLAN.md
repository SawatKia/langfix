# LangFix — Implementation Plan

Read `PROJECT.md` first (what and why). This file is the how. Progress lives in `CHECKLIST.md`.
Task IDs (e.g. `P2.4`) match between this file and CHECKLIST.md.

## 0. Conventions for agents

- One task = one commit (or a small PR). Commit message prefix: the task ID, e.g. `P2.4: SendInput replace-last-N`.
- After each task: tick it in CHECKLIST.md, append one line to the Progress Log there, and commit the checklist with the code.
- Never log keystroke or buffer content anywhere, including tests that print debug output. Use synthetic strings in tests.
- Windows-only code stays behind `#[cfg(windows)]`. Pure-logic crates (`lf-layout`, `lf-dict`, `lf-segment`, `lf-ortho`, `lf-detect`) must build and test on Linux CI.
- Data files are never hand-copied into Rust source. They are built by Python tooling from source lists, read programmatically.
- Stop and ask the maintainer only at the forks marked **[FORK]**.

## 1. Repo layout (target)

```
langfix/
  Cargo.toml                 # workspace
  crates/
    lf-layout/               # scan-code/char tables, convert()
    lf-ortho/                # Thai + English orthography validators
    lf-dict/                 # .lfpack loader, FST lookup, freq, stacking
    lf-segment/              # Thai newmm-style maximal matching on FST
    lf-detect/               # scoring + decision, pure
    lf-config/               # TOML config, profiles, app settings, hotkey grammar
    lf-rules/                # rules.toml engine: parse, precedence, lookup, hot reload (open core)
    lf-hook/                 # WH_KEYBOARD_LL, event normalisation (windows)
    lf-inject/               # SendInput / clipboard / UIA strategies (windows)
    lf-ctx/                  # foreground app, password field, elevation (windows)
    lf-app/                  # bin: daemon, tray, hotkeys, toasts (windows)
    lf-cli/                  # bin: pack build/inspect, eval, convert
  tools/                     # Python (uv project)
    pyproject.toml
    langfix_tools/
      build_pack.py          # sources -> word<TAB>freq -> handed to lf-cli pack build
      sources/               # source manifests (url, licence, filters), NOT raw data in git if licence forbids
      segment_corpus.py
      gen_testset.py
      parity.py              # Rust segmenter vs PyThaiNLP newmm
    tests/
  packs/
    src/                     # word<TAB>freq source lists (licence-permitting)
    manifest/                # per-pack manifest.toml (name, version, licence, sources)
  testdata/
    eval/                    # generated eval sets per domain (jsonl)
  docs/
    ARCHITECTURE.md
    PACK_FORMAT.md
    PRIVACY.md
  .github/workflows/ci.yml
  PROJECT.md  IMPLEMENTATION_PLAN.md  CHECKLIST.md
  LICENSE-MIT  LICENSE-APACHE  README.md
```

## 2. Key dependencies (verify current versions at P0)

Rust: `windows` (Win32 hooks, SendInput, UIA, toasts), `fst`, `memmap2`, `serde` + `toml`, `thiserror`, `anyhow` (bins only), `tracing` (content-free events only), `tray-icon` + `muda` (menu), `global-hotkey` or a raw `RegisterHotKey`, `criterion` (benches), `proptest`.
Python: `uv`, `pythainlp`, `pytest`, `orjson`.

---

## P0 — Repo and scaffolding

Goal: an empty but green workspace.

- P0.1 Create the workspace with all crates as stubs, edition 2021, a shared `[workspace.dependencies]`.
- P0.2 Add dual licence files, README skeleton (purpose, privacy promise, donation section placeholder, no personal real name).
- P0.3 CI: Linux job (fmt, clippy -D warnings, test for pure crates) plus a Windows job (build all, test all).
- P0.4 Python `tools/` uv project, pytest runs, ruff.
- P0.5 `docs/PRIVACY.md`: what is and isn't stored, a no-telemetry statement.

Done when: CI is green on both OSes and `cargo test` and `uv run pytest` pass.

## P1 — Layout engine (`lf-layout`)

Goal: a lossless, bidirectional conversion between TH Kedmanee and EN-US.

- P1.1 Data model: `Layout { id, map: [(KeyPos, Mod) -> char] }` and a `KeyPos` enum by physical key (not by VK, so tables are layout-agnostic).
- P1.2 Tables for EN-US and TH Kedmanee including Shift. The tables live in `layouts/*.toml` and are loaded via `include_str!` and parsed at build time with `build.rs` (no hand-written match arms).
- P1.3 `convert(s, from, to) -> String`, char by char through the physical key. Unmapped chars pass through unchanged.
- P1.4 `detect_layout_of(s) -> Option<LayoutId>` by script ranges (for selection conversion when the layout is unknown).
- P1.5 Tests: the round-trip property (`convert(convert(s,a,b),b,a)==s` for mappable s) with proptest; golden cases (`l;ylfu` ↔ `สวัสดี`, `้ําพะ` ↔ `what`); Thai digit row; quotes and brackets.
- P1.6 `lf-cli convert --from en --to th "text"`.

Done when: the round-trip proptest passes 10k cases and the golden file passes.

## P2 — Manual mode MVP (Windows)

Goal: daily-usable hotkey converter. No dictionaries yet.

- P2.1 `lf-hook`: WH_KEYBOARD_LL on a dedicated thread with a message loop. Normalise to `KeyEvent { vk, scan, down, injected, time }`. Drop `LLKHF_INJECTED` events (prevents feedback loops).
- P2.2 Minimal rolling buffer: chars since the last boundary plus the last completed word, reset on focus change (WinEvent `EVENT_SYSTEM_FOREGROUND`) and on mouse click.
- P2.3 Current input layout: `GetKeyboardLayout(GetWindowThreadProcessId(fg))`, mapped to a LayoutId.
- P2.4 `lf-inject` strategy A: send N backspaces then `KEYEVENTF_UNICODE` text. Strategy B: clipboard paste (save, set, Ctrl+V, restore the original clipboard, including non-text formats where possible).
- P2.5 After a conversion, switch the target window's input layout (`PostMessage WM_INPUTLANGCHANGEREQUEST` or `ActivateKeyboardLayout`) so the user keeps typing in the right language.
- P2.6 Hotkey engine (in the low-level hook, not `RegisterHotKey`), spec in PROJECT.md §6a:
  - `Trigger` enum: `Combo { mods (L/R distinguished), key }`, `ModTap { mods }` (fires on release if no other key went down, max 400 ms), `DoubleTap { key, within_ms = 350 }`, `SingleKey { key }` (incl. Caps Lock repurpose).
  - The hook swallows a matched trigger only when the action does something; otherwise it **re-emits the original keys** (pass-through), so `Shift+Enter` still makes a newline in chat apps.
  - Actions: **main** (revert → selection → last chunk, toggle on repeat; revert is a no-op until P6), convert line buffer (secondary, unbound), toggle auto mode.
  - Config: `[hotkeys] main = "Shift+Enter"` string grammar (`Ctrl+Alt:tap`, `RShift:double`, `CapsLock`, `LCtrl+;`), parsed by a unit-tested parser; per-app overrides `[apps."LINE.exe"] main = "off" | "<trigger>"`.
- P2.6b Hotkey picker: preset list (PROJECT.md §6a table) + "Record" mode that captures the next trigger of any kind, shows it in readable form, runs the conflict check (OS input-switch keys, the grave key, known app shortcut list in `data/known_shortcuts.toml`) and warns without blocking. v1 may live in the tray menu (presets) + config file (custom) until the settings UI (P7.6).
- P2.7 Tray icon: enable/disable, auto mode toggle, open config, quit. Toast on conversion (optional, off by default in manual mode).
- P2.8 `lf-ctx` basic: foreground exe name, elevated-window check (skip with toast "can't edit admin windows").
- P2.9 Manual smoke test matrix (document results in CHECKLIST): Notepad, Word, Excel cell, Chrome textarea, VS Code, Windows Terminal, LINE desktop, Outlook.

Done when: the maintainer uses it for a day with no stuck keys, no lost clipboard, and the matrix is filled.

## P3 — Dictionary pipeline

Goal: reproducible packs and fast lookup.

- P3.1 `docs/PACK_FORMAT.md`: `.lfpack` = header (magic, version, lang, pack id, licence string, build hash) + FST (word -> u64 packed freq/flags) + optional bigram FST. Little-endian, mmap-friendly.
- P3.2 `lf-dict`: `Pack::open(path)` (mmap), `contains`, `freq`, `prefix_exists`, `iter_prefix`; `PackStack` merges core + domain + personal with priority, plus a separate negative list.
- P3.3 Normalisation shared by Python and Rust (spec in PACK_FORMAT.md): NFC, lowercase for EN, Thai: strip zero-width chars and normalise `ำ` vs `ํา`. Golden tests on both sides.
- P3.4 `lf-cli pack build <word_tsv> --manifest <toml> -o <pack>` and `pack inspect`.
- P3.5 Python `build_pack.py`: read the source manifest, fetch or read sources, filter (length, script purity, profanity optional), compute frequencies, emit `word\tfreq` and call `lf-cli pack build`.
- P3.6 Core sources **[FORK: confirm source list after licence check]**. Candidates to evaluate: the PyThaiNLP word list and frequency data (TH), SCOWL / Hunspell en_US (EN), wordfreq-style frequency lists. Record the licence of each in the manifest. Skip any source whose licence is incompatible with redistribution.
- P3.7 Benchmarks: lookup < 1 µs median; pack load < 50 ms.

Done when: `core-th` and `core-en` build reproducibly from a clean checkout with a single command.

## P4 — Thai segmentation and orthography

Goal: judge "is this plausible Thai/English" without Python at runtime.

- P4.1 `lf-ortho` Thai: rule-based legality check of TIS-620 character classes (consonant, leading vowel, following vowel, above/below vowel, tone, thanthakhat, digits). Rules: a tone or above/below vowel must follow a consonant (or a consonant plus above/below vowel); no double tone; a leading vowel must be followed by a consonant; no mark at string start. Return `Legality { legal: bool, violations: u8 }`.
- P4.2 `lf-ortho` English: cheap plausibility (vowel presence, max consonant run, illegal bigram table generated from the EN word list by Python, not hand-written).
- P4.3 `lf-segment`: newmm-style maximal matching over `PackStack` with TCC (Thai Character Cluster) boundaries. Output segments plus `coverage = known_chars / total_chars`, and the longest unknown run.
- P4.4 Python `parity.py`: segment N sentences with PyThaiNLP newmm and with `lf-cli segment`, report the mismatch rate and the worst diffs.
- P4.5 Tune until mismatch < 1% on the default test corpus. Benchmarks: 30-char chunk < 200 µs.

Done when: the parity report is committed to `testdata/` and meets the target.

## P5 — Detector and evaluation harness

Goal: a measurable, conservative decision function before any auto-typing exists.

- P5.1 `lf-detect` API (pure):
  ```rust
  pub struct Chunk<'a> { text: &'a str, layout: LayoutId, prev_langs: &'a [Lang] }
  pub enum Decision { Keep, Convert { to: String, confidence: f32 }, Skip(Reason) }
  pub fn decide(chunk: &Chunk, ctx: &DetectCtx) -> Decision  // DetectCtx = packs + thresholds + negative list
  ```
- P5.2 Skip rules: URL/email/path regexes, code-like tokens (`_`, `::`, `->`, camelCase, `0x`, `.ext`), all-caps ≤ 5, digits-only, length < min.
- P5.3 Scoring as in PROJECT.md §6: validity(w) gate first → candidate score from dictionary/coverage, orthography, frequency, context prior → margin vs profile threshold. Every constant lives in config with documented defaults.
- P5.4 OOV policy: if `w` is unknown but orthographically legal in its layout, Keep unless the candidate passes the strict bar (dictionary hit, length ≥ 4, legal, margin ≥ strict threshold).
- P5.5 Python `gen_testset.py`: build jsonl eval sets per domain:
  - correct TH, correct EN, mixed TH/EN sentences with domain jargon (sourced from domain word lists in sentence templates plus real corpora where licensable)
  - wrong-layout versions both directions (generated by the Rust converter through `lf-cli convert`, never by a re-implemented Python table)
  - short ambiguous words, abbreviations, code snippets, URLs
- P5.6 `lf-cli eval --set <jsonl> --profile <name>`: confusion table, false-positive rate, recall, worst false positives listed by chunk.
- P5.7 CI gate: fail if FP rate > 0.1% on any domain set or recall < 95% on the wrong-layout set.

Done when: the eval meets the targets on core + `it-dev` sets (other domains come in P7).

## P6 — Auto mode

Goal: wire the detector into live typing with safe undo.

- P6.1 Buffer v2: track chunk boundaries (space, Enter, Tab, punctuation per layout), and an idle timeout (default 700 ms) for long Thai chunks with no spaces.
- P6.2 `lf-ctx` extended: password field detection (UIA `IsPassword`, edit `ES_PASSWORD`), secure desktop, per-app enable/disable/manual-only from config.
- P6.3 Auto pipeline: boundary → `decide` → inject (the strategy chosen per app from config, default SendInput) → switch the input layout → re-emit the boundary char.
- P6.4 Revert: the main hotkey inside the revert window (default 5 s, cancelled by caret move / click / focus change) restores the original text and layout. Backspace immediately after conversion also reverts (optional, config).
- P6.5 Rules engine (open core, crate `lf-rules`), spec PROJECT.md §6c:
  - parse/serialise `rules.toml` (keys + typed layout canonical form, keep/convert/to, apps, source, match kinds exact/prefix/regex), preserving comments on round-trip (`toml_edit`)
  - precedence: per-app > global; exact > prefix > regex; user > learned
  - hot reload via file watcher; on an invalid file keep the last good set and toast the line number
  - the detector calls `rules.lookup()` before any scoring
  - toast buttons: "Never convert this" (after revert) and "Always convert to…" (after a manual convert) each write one `source = "user"` rule
  - "Add word to personal dictionary" from tray/toast; the personal pack is rebuilt incrementally (plain TSV plus an in-memory set, compacted to FST on idle)
- P6.5a Rule manager v1: tray → "Open rules" opens `rules.toml` in the default editor plus a read-only preview table in a small window (full editable UI in P7.6).
- P6.5b Event bus: emit `REJECT` / `MISS` / `ACCEPT` events (PROJECT.md §6b) to a `Learner` trait. The free build wires `NoopLearner`. This is the only coupling point to the Pro learner.
  ```rust
  pub trait Learner: Send {
      // REJECT / MISS / ACCEPT with pattern key, app. Returns rule changes to write.
      fn on_event(&mut self, ev: LearnEvent) -> Vec<RuleChange>;
  }
  ```
  The learner never applies rules itself: it returns `RuleChange`s, which `lf-rules` writes into `rules.toml` as `source = "learned"`. Lookup always goes through the open rules engine.
- P6.6 Per-app injection overrides for known problem apps found in the P2.9 matrix.
- P6.7 Latency instrumentation (timings only, no content) and an idle-CPU check.
- P6.8 One-week dogfood by the maintainer; log FP incidents manually into `testdata/eval/regressions.jsonl` (with synthetic, non-private text reproducing the case).

Done when: one week of dogfood has no unrecoverable FP, and regressions are added to eval and pass.

## PL — Learning engine (Pro tier; after P6, can run in parallel with P7)

Goal: the same mistake never happens more than N+1 times. Spec: PROJECT.md §6b. Tiering decided: open core, private repo/crate `lf-learn-pro`.

- PL.1 Private repo `lf-learn-pro` depending on the public workspace crates by git tag; feature `pro` in `lf-app` links it.
- PL.2 Pattern key = the same canonical form as rules (EN-QWERTY key sequence + typed layout, shared normaliser from P3.3) + optional app scope. Unit tests for normalisation collisions.
- PL.3 Counter store: local SQLite (`rusqlite`, bundled) in `%APPDATA%\LangFix\learn.db`, table `counters(key, typed, app, kind, target, count, last_seen)`. Rules are **not** stored here; they live in `rules.toml`. WAL mode, background writer thread, never block the hook thread.
- PL.4 Promotion logic (pure, fully unit-tested): threshold `> N` (default 3), flip on opposite signal, counter reset on promote/flip, per-app split on conflicting apps, 90-day halving decay, never touches `source = "user"` rules (proposes a flip with a toast instead).
- PL.5 `ProLearner` implements `Learner`, emitting `RuleChange`s to `lf-rules`.
- PL.6 Toasts: "Learned: …" with Undo (removes the rule and resets its counters).
- PL.7 Pro extras in the rule manager: hit counts and counters per pattern, "clear all learned data", filter by source.
- PL.8 Licence check in the Pro binary only (offline key verification, signed key, no phone-home) **[FORK: payment/key provider, tied to D4]**.
- PL.9 Eval: a replay harness feeding a synthetic correction stream (`testdata/eval/learning/*.jsonl`) and asserting the mistake count per pattern ≤ N+1 and zero rule flips without opposite signals.
- PL.10 Build matrix: `cargo build -p lf-app` (free, NoopLearner) and `cargo build -p lf-app --features pro` (links lf-learn-pro). CI for the free build is public; the Pro build runs in the private repo's CI.

Done when: the replay eval passes and the maintainer's one-week dogfood shows learned rules eliminating repeat false positives.

## P7 — Profiles and domain packs (jargon focus)

Goal: high-switch professions work out of the box.

- P7.1 Config schema: `[profiles.<name>] packs, thresholds, apps.{exe} = on|off|manual, inject = sendinput|clipboard|uia`.
- P7.2 Auto-profile by foreground exe, with a manual override from the tray.
- P7.3 Domain pack sources **[FORK: confirm each source and licence]** in priority order: `it-dev`, `medical`, `engineering`, `finance-accounting`, `legal`, `academic`, `digital-marketing`. Each pack has an EN term list and a TH term list, including Thai transliterations of English terms.
- P7.4 Per-domain eval sets (P5.5 generator) and CI gates for each shipped pack.
- P7.5 User import: `lf-cli pack build` from TXT/CSV, plus a tray "Import word list".
- P7.6 Settings UI **[FORK: native Win32 dialog vs small web view (tauri/wry) vs config-file-only for v1]**. Must include: hotkey picker with Record mode (P2.6b), and a full rule manager (add/edit/delete rows, both key renderings, apps picker, source filter, import/export), writing to the same `rules.toml`.

Done when: at least 3 domain profiles pass the eval gates.

## P8 — Packaging, release, donations

- P8.1 Final name, repo and handle **[FORK: name]**.
- P8.2 Portable zip plus an installer (MSI via WiX or Inno Setup) with an autostart option, and an uninstall that removes the autostart.
- P8.3 Code signing **[FORK: distribution/signing route, e.g. an OSS signing programme vs self-signed vs unsigned + hashes]**. Publish SHA-256 for every artifact.
- P8.4 Update check: GitHub Releases API, notify only, no auto-download (it can be revisited later).
- P8.5 README: install, privacy, antivirus FAQ, donation links (Sponsors / Ko-fi / PromptPay QR), contribute-a-pack guide.
- P8.6 winget manifest (optional).
- P8.7 Release v0.1.0.

## P9 — Later (not scheduled)

Python async sidecar, Pattachote and other layouts, macOS spike, community pack registry, per-user frequency adaptation (explicit opt-in only).
