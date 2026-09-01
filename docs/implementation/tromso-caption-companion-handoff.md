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

## Next action

Assign WP2 only: live companion controls and bounded snapshot projection. The
accepted WP1 queue, cancellation, protocol, and PipeWire authority boundaries
must not be reopened without concrete regression evidence.

No credentials, production audio/transcripts, model weights, or private audit
artifacts have been added. Nothing has been pushed or merged.
