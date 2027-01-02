# Tromso caption companion: Campaign 1

Status: active. Campaign owner: supervising Codex. Implementation author:
Qwen Code. Baseline date: 2026-09-01.

## Outcome

Extend the existing local Nemotron-to-Parakeet live TUI into a human-controlled
annotation companion. It must retain explicit PipeWire selection, canonical
revision-safe events, local inference, and fail-closed provenance while adding
pause/resume, clear, pin, review drafts, validation assistance, explicit
clipboard transfer, and private durable session evidence.

The human remains authoritative for boundaries, wording, uncertainty, speaker
number and role, sound tags, and final SuperAnnotate entry. The companion does
not inspect or automate SuperAnnotate, identify speakers definitively, upload
content, or submit annotations.

## Evidence and unresolved policy

The initial profile is derived from a UI walkthrough, not official project
guidelines. It may encode observed spoken/written separation, American-English
written formatting, `mm-hmm`/`uh-huh`, cutoff hyphens, double-parentheses
uncertainty, and decision assistance for roles and sound tags. Role vocabulary,
sound-tag requirements, and any incomplete rule remain configurable and marked
unresolved. No production audio or transcript is permitted in development
artifacts.

## Acceptance

WP0 through WP5 must be independently reviewed and validated at an exact pushed
commit and PR. Deterministic tests must cover success and degraded paths without
PipeWire, models, or private audio. Hardware/model-dependent demonstrations are
reported separately and cannot be fabricated.

WP5 closure: the in-crate scenario test proves revalidation, revision/correction
ordering, spoken/written draft separation, rule suggestions, pin, field and
structured-segment clipboard, degraded, and reset. Journal durability is
composed with `tests/cascade-smoke` (real cascade binary), not faked in the
TUI. All events are synthetic; no live hardware, model, audio, or network
actions. Campaigns 2–4 remain deferred.

Campaigns 2–4 are deferred: replay consensus; speaker continuity/overlap
assistance; and optional, separately authorized SuperAnnotate integration.
