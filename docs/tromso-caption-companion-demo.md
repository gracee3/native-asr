# Tromso caption companion: reproducible demo

This is a non-production, deterministic demonstration. It uses synthetic
canonical JSONL events and a fake clipboard; no PipeWire source is opened,
no model is loaded, no audio is processed, and no network access occurs.

## Commands

```bash
# Focused WP5 in-crate scenario (8 phases: revalidation, revision,
# correction, drafts, editor, pin, clipboard, degraded, reset).
cargo test --manifest-path tui/Cargo.toml --locked \
  app::tests::wp5_full_scenario_revalidation_revision_correction_drafts_pin_clipboard_degraded \
  -- --exact

# Journal durability evidence (real cascade binary: private staging,
# atomic no-overwrite, SIGKILL crash path, graceful cancel cleanup).
./tests/cascade-smoke
```

## Composed boundaries

- **In-crate scenario** (`tui/src/app.rs`): proves the app state machine
  with synthetic events. It does not fake a journal inside the TUI.
- **Journal durability** (`tests/cascade-smoke`): exercises the real
  cascade binary's audit staging. The TUI owns no persistence; the
  headless cascade is the authoritative journal.

## Synthetic vs live scope

All events in the WP5 test are synthetic canonical JSONL with fixed
session/segment/revision/model values. The PTY test
(`tui/tests/pty.rs`) covers the real binary seam (terminal restoration,
alternate screen, Ctrl-C). Live PipeWire/model gates remain separate and
are not run by this demo.

## Audit retention and deletion

- No audit is created by default. The user must explicitly select an
  audit path.
- Audit content (events, result metadata, committed text) is sensitive
  and local. It is never committed to Git.
- There is no automatic TTL or deletion. When retention policy permits,
  the human deletes the exact chosen audit directory. This demo does not
  execute deletion.
