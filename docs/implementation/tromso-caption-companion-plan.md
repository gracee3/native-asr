# Tromso caption companion implementation plan

Baseline: `b5b08cb5ee69998d349ba217048005ea53a5fa4e` on `main`, clean and equal
to `origin/main` at discovery on 2026-09-01. Feature branch:
`feature/tromso-caption-companion`.

## Actual architecture

The headless cascade is authoritative. It captures an explicitly named
PipeWire source only after both local workers are ready, normalizes to 16 kHz
mono float PCM, and emits canonical JSONL with contiguous session sequence,
segment-local revision, timing, model, and degradation provenance. Its bounded
correction scheduler admits one active and one queued phrase; overload,
timeout, empty correction, or failure produces an explicit degraded Nemotron
commit. Optional audits are private, atomic, no-overwrite, and contain events,
result metadata, and committed text but no audio.

The Rust `native-asr-tui` enumerates and revalidates exact PipeWire identity,
spawns the wrapper in a process group, reads JSONL and diagnostics on threads,
validates transitions, and projects committed, correction-pending, and
provisional state. It owns no capture or inference. This campaign deliberately
extends the previously documented live-only/non-editing TUI boundary because
the product request explicitly adds a local human review surface; the native
runtime and canonical protocol remain authoritative.

## Baseline verification

- `just check`: failed after 16/17 Rust unit tests. The temporary-executable
  shutdown test hit `ETXTBSY`; this occurred on the unmodified SHA.
- `cargo test --manifest-path tui/Cargo.toml --locked
  session::tests::escalates_stubborn_process_group_without_orphans -- --exact`:
  passed (1 test) on immediate rerun.
- second `just check`: Rust unit tests passed (17), PTY passed (1), and early
  shell smoke suites passed; it stopped in `tests/usability-smoke` because host
  `ffmpeg` is missing. No live capture, model fetch, audio processing, image
  build, or Docker inference was run.

## Work packages

### WP1 — capture and event contract

Accept and narrowly extend the existing pipeline: preserve explicit identity
revalidation and callback-free host subprocess capture; add companion-visible
gap/reset/source-invalid/format/cancellation semantics only where the existing
wrapper can truthfully expose them. Add deterministic fake-process fixtures
for ordering, queue/backpressure, stale revisions, disappearance, and shutdown.
Do not build a second capture/event pipeline.

### WP2 — live companion controls

Add bounded snapshot projection and keyboard-oriented pause/resume, deliberate
clear semantics, pinning, selected-text copy, and visible reset/degraded states.
Pause must stop/flush the current native session safely; resume creates a new
session boundary and cannot admit old events. UI code must not own devices,
inference, persistence, or audio-rate data. Clipboard failures remain visible.

### WP3 — correction and journal

Retain the established two-worker correction scheduler and fail-closed model
provenance. Add a private local companion journal for canonical evidence and
review state with safe session boundaries, atomic/crash-tolerant writes,
documented retention/deletion, no audio, and no content-bearing diagnostics.
Model paths, hashes, backend/provider, and relevant configuration come from
verified runtime/audit provenance; missing provenance cannot silently pass.

### WP4 — profile and review

Add a versioned data-driven profile plus typed candidate/review state. Keep raw
recognition evidence, spoken draft, written draft, alternatives/uncertainty,
speaker/role/sound proposals, provenance, and human ownership distinct. Apply
deterministic validators as explainable suggestions; never silently rewrite or
overwrite accepted human text. Add per-field and deterministic structured
complete-segment clipboard serialization. Malformed profile data must fail
clearly, not panic or invent policy.

### WP5 — closure

Use fake canonical events and synthetic/public text/audio metadata to exercise
selection, partial/revision/pending/commit, drafts, a validation suggestion,
pin/copy, journal, and degraded/reset behavior. Update architecture, README,
roadmap, changelog, and handoff. Run repository-native gates plus focused
tests; separate unavailable live PipeWire/model gates.

Status: implemented in `tui/src/app.rs` as
`wp5_full_scenario_revalidation_revision_correction_drafts_pin_clipboard_
degraded`. Journal durability is composed with `tests/cascade-smoke`
(real cascade binary: private staging, atomic no-overwrite, crash path),
not faked in the TUI. All events are synthetic canonical JSONL; no live
hardware, model, audio, or network actions. Campaigns 2–4 deferred.

## Review gates and risks

Each package gets a focused commit only after supervising Codex inspects its
complete diff, unsafe/FFI boundaries, allocation/blocking, queue bounds,
cancellation, session/revision ordering, journal privacy/durability, provenance,
tests, documentation, and exact status/SHA. Qwen may not weaken gates or expand
into later campaigns.

Primary risks are conflating pause with process cancellation, late events from
an old session, human edits overwritten by corrections, clipboard ambiguity,
journal content retention, and profile rules being mistaken for official
policy. The repository currently lacks host `ffmpeg`, so the full ordinary gate
has an environmental baseline failure until that prerequisite is available.
