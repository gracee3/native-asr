# Tromso caption companion handoff

Updated: 2026-09-01. Starting SHA:
`b5b08cb5ee69998d349ba217048005ea53a5fa4e`. Branch:
`feature/tromso-caption-companion`.

## Accepted packages

WP0 and WP1 are independently accepted. WP1 acceptance was completed after
supervisory review and repair; the exact commit is recorded after commit below.

## Current state

The clone was clean and matched `origin/main`; no pre-existing work was
present. The retained Qwen vLLM container was healthy. SSH Git authentication
was unavailable, so the repository was cloned through the already configured
GitHub CLI HTTPS authentication without reading or copying credential values.

Applicable `AGENTS.md`, README, CONTRIBUTING, architecture, cascade, model,
benchmark, reproducibility, licensing, roadmap, release/history material,
verification script, Rust workspace, PipeWire enumeration, protocol validator,
session manager, application reducer, UI, and tests were inspected.

Baseline results and architecture are recorded in the plan. Notable existing
failure: host `ffmpeg` is absent. One unmodified temporary-executable test hit
`ETXTBSY` once and passed on focused and full rerun; the WP1 repair below
addresses that at the spawn path (retry only `ETXTBSY`, which on Linux occurs
when the executable is open for writing) and adds a deterministic regression
test that induces the condition rather than hoping for the race.

## WP1 — capture and event contract (accepted)

Assessment: the headless runtime produces only canonical JSONL plus stderr
diagnostics. It does not emit structured source-invalid/format/gap/reset
events, so none were invented. The existing pipeline already preserves explicit
identity revalidation, callback-free host subprocess capture, canonical
sequence/segment/revision/commit ordering, and graceful/cancel lifecycle. The
missing companion-ready slice was the **unbounded UI-facing message queue** and
the absence of deterministic tests for several failure semantics.

Changes (all in `tui/src`):

- `session.rs`: the UI-facing channel is now a single finite
  `sync_channel<Message>(MAX_QUEUED_MESSAGES = 1024)`. Both readers use
  `try_send`; on canonical stdout saturation the stdout reader signals
  `Control::Overflow` to the manager, which cancels the process group and then
  delivers one overflow `ProtocolError` and the terminal `Exited` with a
  blocking send so the terminal notification cannot be lost behind saturation.
  A `spawn_with_binary_capacity` seam lets tests exercise real saturation at
  capacity 1 without changing production behavior.
- `session.rs`: the spawn path now retries only an `ETXTBSY` (raw OS error 26)
  from `execve` through `spawn_with_etxtbsy_retry`, a small fixed number of
  attempts (`SPAWN_ETXTBSY_ATTEMPTS = 3`) with a short fixed delay
  (`SPAWN_ETXTBSY_DELAY = 25ms`); every other spawn error fails immediately.
  `ETXTBSY` here is caused by the executable being open for writing, not by
  any unsupported kernel/page-cache settling. This replaces the prior
  test-side `fake_script` `sync_all` + 50ms sleep workaround, which is removed.
- `session.rs` tests: `saturating_stdout_signals_overflow_and_still_exits`
  drives the real spawn path at capacity 1, lags the consumer, and asserts a
  single overflow error plus a delivered `Exited`;
  `spawn_retry_recovers_from_transient_etxtbsy` deterministically induces
  `ETXTBSY` by holding the freshly written executable open for writing (a
  helper thread drops the handle after a delay shorter than the total retry
  window) and asserts the spawn recovers with exit 0;
  `spawn_retry_fails_immediately_on_other_errors` covers the immediate-failure
  path.
- `protocol.rs` test: `rejects_stale_and_skipped_revisions` covers skipped,
  repeated, and noncanonical-commit revision rejection.
- `app.rs` tests: `capture_failure_with_nonzero_exit_fails_the_session`,
  `clean_exit_after_ready_completes_without_failure`, and
  `diagnostics_interleave_with_jsonl_without_breaking_order`.

Session isolation (a new session must not admit an old session's events) is
already enforced by `App::start` resetting the `Validator` and `Transcript` per
session; a fresh `Validator` cannot know an external `session_id` is stale, so
no validator-level test was added for that.

Validation: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D
warnings`, and `cargo test --locked` (24 unit + 1 PTY) pass; the suite was run
three times to confirm the `ETXTBSY` fixture race no longer reproduces. `just
check` passes all Rust/clippy/fmt and the early shell smoke suites, then fails
at `tests/usability-smoke` with `MISSING tool ffmpeg` — the documented host
baseline (ffmpeg absent), unchanged from the pre-WP1 baseline.

Remaining risk: the overflow path cancels the process group on saturation, so
a lagging UI now fails the session rather than buffering indefinitely; this is
the intended companion-ready backpressure semantics but is a behavior change
from the prior unbounded queue. Live PipeWire/model gates remain separate and
were not run.

## WP2 — live companion controls (acceptance-ready, uncommitted)

Scope: bounded snapshot projection and keyboard-oriented pause/resume,
deliberate clear, pinning, selected-text copy, and visible reset/degraded
states. Pause is a graceful stop that retains the session `Handle` and
receiver, drains the wrapper's final canonical events, and transitions to
`Paused` only after a clean `Exited`; it never sends `Cancel`. Resume
revalidates the selected PipeWire identity and starts a new session
generation, resetting the `Validator` and `Transcript` so the new session's
canonical stream is the only source of truth. The pin is a UI projection that
survives clears and session boundaries. Clipboard failures remain visible.

Changes (all in `tui/src`):

- `app.rs`: new `State::Pausing` and `State::Paused`. `pause()` sets
  `pause_requested` and `State::Pausing`, then calls `handle.graceful_stop()`
  (never `cancel`). The `Exited` handler transitions to `Paused` (retaining
  the transcript) when `pause_requested` is set and the exit is clean,
  otherwise to `Completed`. `resume()` is only valid from `Paused` and calls
  `start()`, which resets the validator/transcript. `clear_transcript()`,
  `pin_candidate()`, and `copy_selected()` are only offered while `Paused`.
  New `PinnedSegment` and `CopyStatus` types. `copy_selected()` prefers the
  pin, falls back to the newest committed segment, and always surfaces the
  outcome (copied character count or a visible failure). When the selected
  source disappears or changes during `start()` revalidation, the app
  transitions to `Idle` via `source_invalidated()` (retaining the pin,
  setting an explicit error, clearing `pause_requested`) so the source
  selector is visible and the user can pick a replacement. `reset_to_idle()`
  also clears `pause_requested` to prevent a stale pause intent from
  converting an unrelated future exit into a Paused state.
- `clipboard.rs` (new): injectable `Clipboard` trait. `HostClipboard` shells
  out to a fixed utility chain (`wl-copy`, `xclip`, `xsel`, `pbcopy`); the
  transcript text is written to the utility's piped stdin (never a process
  argument) in a bounded writer thread so a non-reading child cannot block
  the UI beyond the shared deadline. The writer thread's `JoinHandle` is
  retained and joined deterministically on every path (success, write error,
  or deadline timeout) so no detached writer survives. Each utility is
  spawned in its own Unix process group (`process_group(0)`). On timeout, a
  stdin write failure, or a wait failure the whole group is terminated
  (SIGTERM → fixed 50ms grace → SIGKILL) and the leader reaped with a
  blocking `child.wait()` (stderr ownership does not affect `wait()`). On
  normal leader exit, the still-existing process group is signaled
  (SIGTERM/SIGKILL) before joining the stderr drainer, so a forked
  descendant holding the pipe open cannot make the join block. The stderr
  drainer is joined directly (deterministic, no abandoned threads) after the
  group was signaled/terminated before the join. The fallback loop checks the
  shared deadline before spawning each utility and breaks immediately if it
  has passed, so a
  wedged utility cannot restart the budget. `with_utilities` lets tests point
  at deterministic fake scripts without a desktop session.
- `spawn.rs` (new): shared `spawn_with_etxtbsy_retry` helper. The WP1
  `ETXTBSY` (raw OS error 26) retry — which occurs when the executable is
  open for writing — is extracted from `session.rs` into one place and reused
  by both the session spawn path and the clipboard utility spawn path, so the
  retry policy is defined exactly once. This fixes a parallel-suite flake
  where a freshly written fake clipboard executable was spawned while another
  test thread still held it open for writing.
- `session.rs`: the local `spawn_with_etxtbsy_retry` and its constants are
  removed in favor of the shared `crate::spawn` helper; behavior is unchanged.
- `ui.rs`: renders the pinned segment (with a degraded marker), the copy
  status (copied character count or a visible failure), and the paused
  control hints. New snapshot test
  `snapshots_paused_pin_copy_and_clear_states`.

Test repairs (WP2 tree): the `model_final_event` helper now takes separate
contiguous `sequence` and `segment` arguments so the validator's contiguous
sequence and contiguous segment invariants both hold. `pause_isolates_late_
events_from_the_old_session` resets the `Validator` when installing the new
session's receiver (matching `start()`), so the new session's sequence-0
event is admitted. `clear_is_deliberate_and_only_while_paused` drives the
real `Pausing` → clean `Exited` → `Paused` transition rather than assuming an
instant pause. The clipboard `writes_exact_text_to_stdin_and_succeeds` fake
restores a single `cat > out` (the prior two-`cat` form consumed the piped
stdin on the first `cat` and left the second with no input). The UI snapshot
clears the pin before asserting the "Waiting for speech…" line, since a live
pin is always rendered and would otherwise suppress the waiting line.

Validation: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D
warnings`, and `cargo test --locked` (42 unit + 1 PTY) pass. `git diff
--check` is clean. `just check` passes all Rust/clippy/fmt and the early
shell smoke suites, then fails at `tests/usability-smoke` with `MISSING tool
ffmpeg` — the documented host baseline (ffmpeg absent), unchanged from the
pre-WP1 baseline.

Clipboard regression tests (8 total): `writes_exact_text_to_stdin_and_
succeeds`, `passes_fixed_args_and_reports_nonzero_failure`,
`surfaces_stderr_on_failure`, `kills_a_wedged_utility_at_the_deadline`
(replaced the prior `sleep 30` form with `sleep 2` so no long-lived process
survives), `total_fallback_chain_respects_single_deadline` (two wedged
utilities; the deadline check prevents the second from spawning, so total
time is ~one 500ms budget + cleanup, asserted < 900ms),
`no_surviving_descendant_after_timeout` (records the forked descendant PID
to a file and asserts `kill(pid, 0)` yields ESRCH after the group kill),
`leader_exit_with_descendant_holding_stderr_is_bounded` (leader exits 0
while a background `sleep 2` holds stderr; the group is signaled before
joining the drainer and copy returns Ok in bounded time), and
`large_input_to_nonreader_is_bounded_by_deadline` (256 KiB input to a
non-reading child; the bounded writer thread hits the deadline, the group
is terminated, and the writer is joined before returning).

Remaining risk: pause is a graceful stop, so a wedged wrapper that never
reaches a clean exit keeps the app in `Pausing` until the user hard-cancels
(`x`) or quits; this is the intended no-cancel-on-pause semantics but means a
stuck pause is not auto-recovered. Live PipeWire/model gates remain separate
and were not run.

## Next action

WP2 is accepted at `9cb779c` and WP3 (correction/durable journal) is accepted
at `f06a6270372c9bb7965ff3f87f702c5acaf2a4c5` on
`feature/tromso-caption-companion`.

WP4 (profile and review) is implemented in the working tree, uncommitted,
pending commit.
`tui/src/profile.rs` parses and validates the shipped
`tui/profiles/tromso-v1.json`, which carries the newly required
`cutoff_marker`, `uncertainty_open`/`uncertainty_close`, `written_locale`,
`sound_boundary_ms` (200), and `spoken_punctuation`/`spoken_punctuation_
exceptions` data. Profile validation enforces nonempty source and new fields,
the exact 200 ms sound boundary, the guide's exact six roles / ten sound tags
/ nine canonical backchannels, nonempty descriptions, and alias
uniqueness/collision; malformed-profile tests cover each rejection.
`tui/src/review.rs` applies the profile rules (period/comma warnings,
spelled-letter exception, profile-driven uncertainty delimiters with balanced
syntax, prohibited placeholders, cutoff-marker assistance that does not assert
genuineness, and en-US written-form capitalization / terminal punctuation /
contextual small-number suggestions — all suggestions, never rewrites) with
revision-ordered `upsert_committed` and human-draft preservation. `apply_
revision` now takes a single `Evidence` value (no lint allows). The paused
surface is a split transcript + review: pins and the transcript remain on the
left, and the review pane labels raw evidence versus spoken/written drafts and
shows session/segment/revision/model/timing/degraded, human ownership and
acceptance, and rule messages. Controls retain `p`, `n`, `c`, `m` plus the
review keys. Five Codex review repairs applied: (1) `scan_uncertainty`
rewritten as an earliest-delimiter state machine rejecting unmatched close
before/between/after opens and nested opens; (2) profile validation now
enforces trimmed-nonempty for all source/delimiter/locale/speaker/other_tag
fields and descriptions, plus case-insensitive alias-vs-canonical collision
(including "MHM" vs "mhm"); (3) `is_period_in_spelled_sequence` requires a
multi-letter sequence so "I." warns while "c. i. t." remains allowed;
(4) `contains_standalone_small_digit` detects `$` currency before
normalization so "$3" is exempt, and the suggestion message no longer claims
a date exemption the code cannot recognize; (5) spoken punctuation is now
fully data-driven in the profile (`["'", "-", "?"]`) with the
`spoken_question_mark` bool removed, and `check_rules` consumes the profile
set without hardcoded punctuation. Validation: `cargo fmt --all --check`,
`cargo check --all-targets --locked`, `cargo test --all-targets --locked`
(130 unit + 1 PTY), `cargo clippy --all-targets --all-features --locked --
-D warnings`, and `git diff --check` all pass. WP4 closure re-verified
2026-09-01: all five gates pass; 13 padded-field regression tests (whitespace-
only source/delimiter/locale/speaker/other_tag fields, sound-tag and
backchannel descriptions, role/alias padding) and the prohibited-placeholder
detection test pass in isolation; no compiler or test defects found.

WP3 behavior: `scripts/models provenance` emits the strict versioned
contract (header plus one 7-field record per alias) only after every alias
verifies; `scripts/cascade` binds audited sessions to it and the cascade
validates it before any audit staging, failing closed with no published
destination and no private staging left behind. Audits are private (700/600),
atomic, and no-overwrite. Graceful failures and cancellation remove the
staging directory; an abrupt SIGKILL of the supervisor's process group can
leave exactly one private staging directory behind as recoverable evidence,
never a published audit. `tests/cascade-smoke` covers the crash path with a
failure-safe scoped EXIT trap that kills/reaps/closes and cleans the workspace
itself, restoring the original workspace-only trap after the assertions.

Focused gates: `tests/cascade-smoke`, `tests/cascade-wrapper-smoke`,
`tests/models-provenance-unit`, and `git diff --check` all pass.

The untracked user guide `docs/Project-Tromso-Bootcamp-Guide.md` was read in
full and preserved untouched; it governs WP4.

## WP5 — closure (independently accepted at `ed8557ac7dec43b8dfe7ffe46087ea5ac54582dc`)

A comprehensive deterministic in-crate app/state-machine scenario using
existing injected source/session/clipboard seams. The test
`wp5_full_scenario_revalidation_revision_correction_drafts_pin_clipboard_
degraded` in `tui/src/app.rs` drives the real `Validator`, `Transcript`,
`ReviewState`, and `Clipboard` through eight phases. The scenario does not
drive the session spawn path; existing `session.rs` tests cover that seam.

1. **Selected-source revalidation**: two synthetic sources constructed;
   selected source revalidated (present → `Some(0)`); source removed,
   revalidation fails (`None`); `source_invalidated` transitions to
   `Idle` with visible error and cleared selection.
2. **Provisional → newer replacement → correction-pending → committed
   correction**: four canonical JSONL events (provisional Nemotron rev 0,
   model_final Nemotron rev 1, model_final Parakeet rev 2, committed
   Parakeet rev 2) driven through `handle_message`, exercising the real
   validator's contiguous sequence/segment/revision invariants and the
   transcript's provisional/pending/committed projection.
3. **Committed evidence creates separate Tromso spoken/written drafts**:
   the committed event is mirrored into `ReviewState` via
   `upsert_committed`; `spoken_draft` and `written_draft` are distinct
   fields initialized from the evidence text. The rule engine produces
   an explainable terminal-punctuation suggestion for the written form.
4. **Keyboard editor draft separation**: `e` opens the review editor;
   typing `!` and pressing Enter appends to the spoken draft only
   (`spoken_draft` = "hello world!", `written_draft` unchanged);
   `spoken_edited` is set, `written_edited` is not; `human_revision`
   increments to 1.
5. **Pin**: the committed segment is pinned via `n`; the pin carries the
   segment id and text.
6. **Exact RecordingClipboard field payloads + parsed structured JSON**:
   spoken field (`y`), written field (`W`), and structured complete-segment
   serialization (`Y`) are each copied through the injected
   `RecordingClipboard`; the payload log is asserted to contain exactly
   three entries: the spoken text, the written text, and a JSON object
   whose fields (`session_id`, `segment_id`, `spoken`, `written`, `model`,
   `revision`, `degraded`, `human_revision`, `accepted`) are each
   individually asserted.
7. **Visible degraded state**: a second segment commits as degraded
   (Nemotron fallback, reason "timeout"); transcript `degraded_count`
   and `last_degradation_reason` are set; the review candidate's
   evidence carries the degradation.
8. **Visible reset**: `Esc` from `Completed` resets to `Idle`, clearing
   error and copy status while retaining the pin (a human review
   choice, not a runtime fact).

**Journal durability boundary**: this in-crate test does not fake a
journal inside the TUI. Journal durability evidence is composed with the
existing `tests/cascade-smoke` (real cascade binary: private 700/600
staging, atomic no-overwrite publication, SIGKILL crash path, graceful
cancel cleanup). The TUI owns no persistence; the headless cascade is the
authoritative journal.

**Simulated-vs-hardware boundary**: all events are synthetic canonical
JSONL. No PipeWire source is opened, no model is loaded, no audio is
processed, no network access occurs. The PTY test covers the real binary
seam (terminal restoration, alternate screen, Ctrl-C) and is not
duplicated here. Live PipeWire/model gates remain separate and were not
run.

**Privacy/retention/deletion**: no private audio, transcripts, model
weights, tokens, or source identities are committed. Synthetic text only.
No new retention or deletion surface is introduced.

**Limitations**: the scenario exercises the app state machine in
isolation with synthetic sources; it does not cover the session spawn
path (real process group, PipeWire enumeration, cascade wrapper). Those
are covered by existing `session.rs` tests and `tests/cascade-smoke`.

**Campaigns 2–4 deferred**: replay consensus; speaker continuity/overlap
assistance; optional separately authorized SuperAnnotate integration.

Validation (2026-09-01 closure): `cargo fmt --all --check`, `cargo
check --all-targets --locked`, `cargo test --all-targets --locked`
(131 unit + 1 PTY), `cargo clippy --all-targets --all-features --locked
-- -D warnings`, `git diff --check` all pass. `just check` passes end
to end: `repository checks: ok`.

Codex independently reran the focused scenario, 131+1 Rust gates,
Clippy/fmt/check/diff, and root `just check` before acceptance.

No credentials, production audio/transcripts, model weights, or private audit
artifacts have been added. Nothing has been pushed or merged.

## Repository summary

WP0–WP5 are independently accepted. Publication (push, PR) remains.
