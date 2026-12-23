# LangFix (working name) — Project Definition

Status: planned, not started. Target: Windows first.
Audience: Claude Code / Codex agents + maintainer.
Companion files: `IMPLEMENTATION_PLAN.md` (how), `CHECKLIST.md` (progress, resume point).

## 1. Goal and non-goals

**Goal.** Fix text typed with the wrong keyboard layout (TH Kedmanee <-> EN QWERTY), automatically or by hotkey, for white-collar users in **jargon-heavy fields where Thai/English switching is constant** (IT/dev, medical, engineering, finance/accounting, legal, academic/research, digital marketing).

**Hard rule (why RightLang failed).** Never touch a word that is already valid in the language being typed. A false positive is worse than a missed correction. When unsure, do nothing.

**Non-goals (v1).** Spell-check, translation, grammar, cloud sync, runtime AI/LLM, macOS/Linux, mobile.

## 2. Decisions (locked)

| # | Decision | Value |
|---|---|---|
| D1 | Language split | Rust runtime. Python (PyThaiNLP) only for build-time data tooling and as the reference oracle. Python is never in the keystroke hot path. |
| D2 | Licence / funding | Open source + donations. Code: `MIT OR Apache-2.0` (Rust ecosystem default). Data packs: per-source licence recorded in each pack manifest. Donations: GitHub Sponsors / Ko-fi / PromptPay QR in README. Publish under a project or handle name, not the maintainer's personal real name. |
| D3 | Audience focus | Jargon-heavy, high-switch fields. Domain packs and the OOV (out-of-vocabulary) policy are first-class, not add-ons. |
| D4 | Distribution | **Open.** Default until decided: free GitHub Releases (portable zip + installer). Revisit at P8 (winget, code-signing route). |
| D5 | Conversion modes | Both **automatic** and **manual**. One main hotkey does manual convert **and** fast revert of a wrong auto-conversion (toggle). The hotkey is user-selectable from one-hand presets near the typing position, or recorded freely as any key combo/tap (§6a). Default `Shift+Enter`. |
| D6 | Learning | Per-pattern counters. When the user corrects the same pattern **more than 3 times** (threshold configurable), a rule is saved: "never convert this" or "always convert this to X". |
| D7 | Tiering | **Open core (decided 2026-12-01).** Public repo = everything except automatic learning. Automatic learning = private crate `lf-learn-pro`, Pro binary only. |
| D8 | Rules | **Inspectable and editable by everyone.** One human-readable rules file + rule manager UI. Free users add rules by hand; Pro additionally writes learned rules into the same file, which the user can fix or delete (§6c). |

## 3. Why jargon-heavy users are the hard case

1. Correct English jargon is often **not in a general English dictionary** (`kubectl`, `pneumothorax`, `EBITDA`, `amortization`, `HbA1c`). A naive detector sees "not valid English", converts it, and produces garbage Thai. This is the RightLang failure mode.
2. Switches happen mid-sentence, every few words. Context priors must be short (1–3 words) and weak.
3. Thai transliterated jargon (`เซิร์ฟเวอร์`, `อินซูลิน`) must be in the Thai side.

Mitigations, all in the plan:
- **Domain packs** make jargon count as valid in its own language.
- **Orthography validators**: a Thai string that breaks Thai spelling rules (tone mark with no consonant, a leading vowel in the wrong place, stacked marks) is near-certain evidence of the wrong layout. English-typed-on-Thai almost always produces illegal Thai, which gives a strong signal without needing a dictionary hit.
- **OOV policy**: a word unknown in the current layout is **left alone** unless the converted form is strongly valid (dictionary hit plus orthographically legal plus length ≥ N plus margin).

## 4. Language roles

| Layer | Language | Role |
|---|---|---|
| Runtime daemon | Rust | hook, buffer, detector, injector, tray, config, FST dictionary lookup, Thai newmm-style segmenter, orthography validators |
| Data tooling | Python (uv + PyThaiNLP) | build packs from word lists and corpora, word frequencies, test-set generation, segmenter parity oracle |
| Optional sidecar (later) | Python | async re-check of long Thai buffers over a named pipe; the daemon never waits on it |

## 5. Architecture

```
WH_KEYBOARD_LL hook -> Key Buffer -> Detector -> Injector (SendInput)
                          ^             ^
                  App Context Probe   Dictionary Runtime (mmap FST packs)
                                         ^
                  Config / Profiles / Personal dict / Negative list
Tray + Hotkeys + Toasts
```

Crates: `lf-layout`, `lf-dict`, `lf-segment`, `lf-ortho`, `lf-detect`, `lf-hook`, `lf-inject`, `lf-ctx`, `lf-config`, `lf-app` (bin: tray, wiring), `lf-cli` (bin: pack inspect, eval). Details are in IMPLEMENTATION_PLAN.md.

## 6. Detection policy (summary)

Runs on a word boundary or an idle timeout for long unbroken Thai chunks. It never runs per keystroke.

1. Skip: password fields, elevated windows, apps disabled by the profile, URLs/emails/paths, code-like tokens, short chunks.
2. If `w` is valid in its current layout (dictionary, domain packs, personal dictionary, or Thai segmentation coverage ≥ threshold), **stop**.
3. Score the converted candidate `c`: dictionary/coverage, orthography legality, frequency, context prior.
4. Convert only if `w` is invalid or orthographically illegal, **and** `c` is strongly valid, **and** the margin is ≥ the profile threshold.
5. Negative list and personal dictionary override everything.

Learned rules (§6b) and user exceptions are checked **before** step 2 and override the detector.

## 6a. Conversion modes and revert (D5)

| Mode | Trigger | Behaviour |
|---|---|---|
| Automatic | word boundary / idle timeout | detector decides; converts only on high confidence |
| Manual | main hotkey (default `Shift+Enter`) | selection exists → convert the selection; otherwise convert the last word/chunk |
| Revert | same hotkey, pressed right after an auto-conversion (within the revert window, default 5 s and before the user moves the caret elsewhere) | restore the original text and the original input layout |
| Toggle | same hotkey pressed again | flips back and forth (TH ↔ EN) on the same chunk |

Hotkey resolution order: (1) the last action was an auto-conversion still inside the revert window → **revert**; (2) a selection exists → **convert the selection**; (3) otherwise → **convert the last chunk**.

### Hotkey selection

Requirement: pressable **instantly with one hand without leaving the typing position**, because it is pressed right after noticing a wrong-layout word.

Presets offered in settings (all one-hand, near the home row):

| Preset | Kind | Notes |
|---|---|---|
| `Shift+Enter` (default) | combo | right hand; collides with "newline without send" in LINE/Slack/Teams/ChatGPT → pass-through when there is nothing to convert |
| `Shift+Backspace` | combo | right hand; RightLang's default |
| `Ctrl+Alt` (tap) | modifier-only tap | left hand; fires on release when no other key was pressed in between |
| `Right Alt` (tap) | modifier-only tap | right thumb |
| `Right Ctrl` (tap) | modifier-only tap | right pinky |
| `Shift` double-tap | double tap | either hand, within 350 ms |
| `Caps Lock` (tap) | repurposed key | left pinky; optional "keep Caps Lock behaviour on Shift+Caps" |
| `Shift+Space` | combo | thumb; some apps use it |

**Custom recording**: "Press the key(s) you want" captures any of:
- a combo (modifiers + one key), e.g. `Ctrl+;`
- a modifier-only tap (one or two modifiers, left/right distinguished)
- a double-tap of any single key
- a single non-modifier key (e.g. `Pause`, `` ` ``, F-keys)

Conflict check on save: warn (not block) when the choice collides with Windows/OS shortcuts (e.g. `Alt+Shift`, `Ctrl+Shift`, `Win+Space` input switching, the grave key `` ` `` that Thai Windows commonly uses to switch layout) or with a known app shortcut list. Per-app override: the hotkey can be disabled or replaced per app.

Implementation note: modifier-only taps, double-taps and Caps Lock can't be done with `RegisterHotKey`, so all hotkey detection runs in the low-level hook (P2.6).

## 6b. Learning engine (D6)

**Problem it solves.** RightLang repeats the same mistake forever. Every correction by the user is a labelled example, so the program should use it.

**Events (signals).** Each is keyed by a *pattern key* = normalised chunk text + source layout (+ optional app/profile scope).

| Event | Meaning | Counter |
|---|---|---|
| `REJECT` | auto converted `w → c`, the user reverted | `reject[w]++` |
| `MISS` | auto left `w` alone, the user manually converted `w → c` | `miss[w→c]++` |
| `ACCEPT` | auto converted, the user kept typing (no revert in the window) | `accept[w]++` (confidence only) |

**Promotion.** When `reject[w] > N` (default N = 3), save rule `KEEP(w)`: never convert. When `miss[w→c] > N`, save rule `CONVERT(w → c)`: always convert, even if the detector says keep.

**Conflict handling.** A rule is flipped only by the opposite signal exceeding N again after the rule exists (e.g. a `KEEP(w)` rule, then the user manually converts `w` more than 3 times → `CONVERT`). Counters for a pattern reset when its rule is promoted or flipped. Counters with no activity for 90 days decay (they are halved).

**Scope.** Rules are global by default. If the same pattern gets opposite signals in different apps, the rule is promoted per app instead (e.g. convert in Word, keep in VS Code).

**Visibility.** Every promoted rule triggers a toast ("Learned: won't convert `xxx` anymore — Undo"). Learned rules go into the same rules file as user rules (§6c), marked `source = "learned"`, so the user can fix what the system learned wrong.

**Privacy.** The learning store holds words the user typed. It is local-only, never synced unless a future opt-in exists, and never records anything from password fields or skipped apps. It has a "clear all learned data" action, and counters store only chunks that triggered a conversion or a manual hotkey, never general typing.

**Free vs Pro (D7 = open core).**

| Feature | Free (public repo) | Pro (`lf-learn-pro`) |
|---|---|---|
| Auto + manual + revert hotkey, custom hotkey recording | ✓ | ✓ |
| Core + domain packs, personal dictionary | ✓ | ✓ |
| Rules engine: KEEP / CONVERT, per-app scope (lookup + apply) | ✓ | ✓ |
| Rules file + rule manager (view, edit, add, delete, import/export) | ✓ | ✓ |
| "Never convert this" / "Always convert to…" buttons on toast (one rule per click) | ✓ | ✓ |
| Counters, automatic promotion after > N corrections, flip, decay, per-app auto-split | – | ✓ |
| Future: rule sync across PCs, premium packs | – | ✓ |

Rule: the rules **engine** is open; only the **learner** that writes rules automatically is closed. A free user gets the same correction power by adding rules by hand.

## 6c. Rules file (D8)

- Location: `%APPDATA%\LangFix\rules.toml`. Hot-reloaded on save (file watcher). Invalid edits are rejected with a toast pointing to the line; the last valid version stays active.
- The same data is shown in the rule manager UI (table: pattern, typed-as preview, result preview, action, apps, source, hits, created). The UI and a hand edit are equivalent.
- A pattern is stored as the **physical key sequence rendered in EN-QWERTY** plus the layout it was typed in, so every rule is readable regardless of direction. The UI shows both renderings.

```toml
# rules.toml — edit freely; reloaded on save. Order: per-app rules beat global rules.

[[rule]]
keys   = "ok"          # physical keys, written as EN-QWERTY
typed  = "en"          # layout active when typed
action = "keep"        # keep = never convert
apps   = ["*"]
source = "user"        # user | learned
note   = "ok typed in English is fine"

[[rule]]
keys   = "l;ylfu"      # = สวัสดี on Thai layout
typed  = "en"
action = "convert"     # always convert, even if detector says keep
to     = "สวัสดี"       # optional; default = layout conversion of keys
apps   = ["*"]
source = "learned"
learned_at = 2026-12-01
hits   = 4

[[rule]]
keys   = "eft"         # "ำดะ" on Thai layout vs "eft" in English
typed  = "en"
action = "keep"
apps   = ["Code.exe", "WindowsTerminal.exe"]
source = "user"
```

- Match kinds: `keys` = exact (default); `keys_prefix` = prefix; `keys_regex` = advanced regex. Exact beats prefix beats regex; per-app beats global; on a tie, `source = "user"` beats `"learned"`.
- The Pro learner never overwrites or deletes a `source = "user"` rule; it only proposes a flip with a toast.

## 7. Profiles and packs

- Core: `core-th`, `core-en`.
- Domain packs (priority order): `it-dev`, `medical`, `engineering`, `finance-accounting`, `legal`, `academic`, `digital-marketing`.
- Profile = packs + thresholds + app rules. Example: "Medical" (medical pack, HIS/EMR apps on) or "Developer" (it-dev pack; IDE and terminal manual-only).
- Per-app auto-profile by foreground exe.
- User import: TXT/CSV goes through `lf-cli pack build` to a personal pack.

## 8. Quality bar

- False positives < 0.1% of correctly typed words, measured **separately on jargon-heavy mixed text per domain**.
- Recall ≥ 95% on wrong-layout chunks of length ≥ 4.
- p99 decision latency < 5 ms; idle CPU ~0; RAM < 60 MB with the default packs.
- Rust segmenter vs PyThaiNLP newmm mismatch < 1%.

## 9. Privacy and security

Local only. No telemetry, no keystroke logs (tracing must never print buffer contents). The buffer lives in RAM and is cleared on word end and focus change. Password fields and the secure desktop are ignored. Only config, packs, the personal dictionary and the negative list are persisted. Antivirus heuristics on keyboard hooks are expected, so publish source plus hashes and pursue code signing (P8).

## 10. Risks

- IME/TSF and apps that ignore unicode `SendInput` need a per-app injection strategy (SendInput / clipboard paste / UIA).
- Elevated windows cannot be injected into without UIAccess, so skip them by default.
- Games and RDP/VM windows are default-off.
- Dictionary coverage drives the false-positive rate more than algorithm cleverness. Pack quality is the product.
- Data licensing for domain word lists (especially medical) must be checked per source.

## 11. Open decisions

- D4 distribution / signing route (P8).
- Final product name (before P8; also needed for the repo, Sponsors and donation pages).

## 12. Fork F-TIER: open source vs paid learning — **DECIDED: A (open core), 2026-12-01**

D2 (open source) and D7 (learning only in a paid version) conflicted: if the learning code is in a public repo, anyone can build Pro for free. Options that were considered:

| Option | How | Trade-off |
|---|---|---|
| A. Open core (recommended) | Public repo = everything free. The learning engine lives in a **private crate** `lf-learn-pro` implementing a public `Learner` trait; the official Pro binary links it. Free build ships `NoopLearner` + manual exceptions. | Honest and clean. Someone could write their own learner, which is acceptable. Needs a licence-key check in the Pro binary only. |
| B. All open + licence key | Learning code public, gated by a key check. | Trivial to patch out; works only on goodwill. |
| C. All open, Pro = services | Learning free; paid = signed builds, rule sync across PCs, premium domain packs, priority support. | Most OSS-friendly; weaker reason to pay. |
| D. Closed source | Drop D2. | Loses donations/community packs and the trust argument for a keyboard hook. |

Chosen: **A**. The rules engine and rules file are open (D8); only automatic learning is closed.
