# Interactive Nemotron to Parakeet cascade

This document is the authoritative design and acceptance contract for the
interactive `native-asr` path. The sole current development and acceptance host
is the ThinkPad T14 with an Intel Core i5-1145G7, 15 GiB of RAM, and CPU-only
inference. Measurements from the earlier i7-1185G7 host remain reproducible
historical snapshots; they are not acceptance evidence for this cascade.

## Status

Implemented and accepted on the T14 on 2026-08-10/11. The native C ABI worker,
streaming adaptation, correction supervisor, canonical JSONL interface,
default terminal viewer, opt-in audit bundle, host live/file commands, and
streaming-first Rust TUI are complete. Both PipeWire-loopback 100-utterance
acceptance fixtures passed every gate through the real live-capture path. The
pinned NeMo CLI's separate streaming-file adapter still emits no genuine
partials; only the cascade worker's callback stream is acceptance evidence.

## Product boundary

The English interactive path is a two-pass cascade:

1. `nemo:nemotron-streaming-en` stays resident, consumes 16 kHz mono float PCM,
   and emits provisional hypotheses plus endpointed phrase finals.
2. Each finalized phrase is sent to a resident `nemo:parakeet-tdt-v3` worker.
   A successful correction received before its deadline is authoritative.
3. Nemotron text commits with `degraded=true` when Parakeet fails, returns empty
   text, is unavailable because the queue is full, or misses the 2.5 second
   correction deadline.

The deterministic three-model recorded-audio ensemble remains a separate
offline feature. It is not called from the interactive critical path.
Model candidates can be evaluated independently on public fixtures. Cohere
Nano is currently available through the
[phrase benchmark](benchmarking.md#cohere-nano-phrase-evaluation). GPU execution
and additional full-corpus benchmarking remain outside the current release.

## Runtime shape

The existing `asr-nemo-speech` image packages the pinned stable NeMo-Speech.cpp
C ABI, a small native model worker, and a native supervisor. The final image
remains non-root, model-free, compiler-free, source-free, and Python-free. Model
trees are host-managed and mounted at `/models:ro`; every run uses
`--network none`.

The supervisor owns two child processes. Nemotron is persistent for the session.
Parakeet is persistent when healthy and restartable after a crash or protocol
failure. Microphone capture remains a host concern: no container receives
PortAudio or PipeWire device access. The default live command selects a
PipeWire source on the host and pipes normalized samples over standard input.
The deterministic file command uses the same input protocol with optional
real-time pacing. Neither path saves raw microphone or normalized PCM.

The supervisor emits the stable `cascade: ready` diagnostic on stderr only
after both model workers report that their weights are loaded. Host capture or
file conversion starts after this signal. Failure or timeout before readiness
therefore cannot consume microphone audio or silently drop the beginning of a
session.

Nemotron uses 160 ms right context, word timing, genuine incremental results,
and token-silence endpointing. The endpoint silence threshold defaults to
800 ms and is configurable. End-of-input flushes any nonempty final region.

## Correction scheduling

At most one Parakeet correction is active and one finalized phrase is waiting.
Nemotron continues accepting audio while corrections run. A third finalized
phrase cannot enter the correction queue and therefore commits from Nemotron
with degradation reason `queue_overload`.

Commits always advance in segment order. Later corrections may finish early but
wait behind earlier segments. A timeout, worker failure, empty result, or queue
overload releases the affected segment with Nemotron text. Results arriving
after timeout or cancellation are discarded and can never revise committed
text. The 2.5 second deadline is measured from phrase finalization, not from the
time the Parakeet worker becomes available.

## Event protocol

The machine interface is newline-delimited JSON. Each canonical event contains:

- `sequence`: contiguous, session-global integer starting at zero;
- `monotonic_ms`: milliseconds from the session monotonic origin;
- `session_id`, `track_id`, and integer `segment_id`;
- `revision`: segment-local integer that increases on replacement;
- `state`: `provisional`, `model_final`, or `committed`;
- `audio_start_ms` and `audio_end_ms`;
- `model`: runtime-qualified provenance for the text;
- `latency_ms`: nonnegative latency from the represented audio boundary;
- `text`;
- `degraded` and `degradation_reason`.

Provisional events belong to Nemotron. A Nemotron `model_final` closes the
audio region and creates a correction job. A successful Parakeet
`model_final` replaces that revision. Exactly one `committed` event follows for
each finalized segment. The default terminal viewer renders replacement in
place; `--jsonl` prints only canonical JSONL and diagnostics stay on stderr.

Cancellation stops capture and workers, flushes no invented text, and exits
nonzero unless normal end-of-input had already completed. Capture failure is a
session failure. No event may claim a Parakeet commit without a nonempty,
on-time Parakeet result.

## Rust TUI

`native-asr-tui` is a live-only client around the canonical JSONL interface. It
parses `pw-dump` directly, lists `Audio/Source` and subordinate source classes,
and displays the exact node name, description, physical/virtual classification,
and serial. Selection is always explicit and is revalidated before Start; the
client never substitutes the default source.

The client invokes `scripts/cascade live --control-stdin --jsonl` in its own
Unix process group. Closing the control pipe requests graceful stop. Before
readiness, that exits zero without starting capture or publishing an audit.
During capture, it interrupts only `pw-record`, closes the audio FIFO, and lets
the supervisor flush endpoint text, finish pending corrections, publish any
requested audit, and return its own status. Hard cancellation signals the
wrapper; if cleanup has not completed after three seconds, the client kills the
isolated process group. `INT`/`TERM` still return 130 with no successful audit.

The TUI treats the documented stream as protocol v1. Unknown fields are
ignored, while missing or invalid fields, lines larger than 1 MiB,
noncontiguous sequences, changing sessions, noninteractive tracks, invalid
revision transitions, and unordered or duplicate commits fail the session.
Committed scrollback, finalized text awaiting commit, and the active
provisional segment are maintained separately; only canonical replacement and
commit events can change finalized text.

Controls are:

- arrows or `j`/`k`: select a source while idle;
- `r`: refresh sources while idle;
- `a`: edit an explicit audit destination; blank disables persistence;
- `Enter` or `s`: start;
- `s`: gracefully stop while listening;
- `x`: confirm hard cancellation and return to idle;
- `q`: exit while idle, or gracefully stop and then exit while active;
- `Ctrl-C`: hard-cancel and exit 130;
- `Esc`: dismiss editing, confirmation, or a completed/failed session.

Labels accompany every color: `… correcting`, `~ provisional`, and
`! degraded`. `NO_COLOR` disables color, and terminals smaller than 60×15 show
a resize message. `NATIVE_ASR_CASCADE_BIN` and `PW_DUMP_BIN` may override the
two child executables for tests or nonstandard repository layouts. The TUI
does not embed ASR, edit transcripts, save raw audio, browse files, or replay
recordings.

## Optional audit bundle

Persistence is disabled by default. `--audit DIR` requires that `DIR` not exist.
The implementation stages a sibling directory with mode `0700`, writes private
files, fsyncs completed content, and publishes by same-filesystem rename only
after a successful session. It never overwrites an existing path.

A successful audit contains:

- `events.jsonl`, the exact canonical event stream;
- `result.json`, session configuration, provenance, outcome, and aggregate
  metrics;
- `transcript.txt`, text from successful `committed` events in segment order.

Raw audio, normalized PCM, and microphone material are never included. Failed
or cancelled sessions do not publish a successful audit directory.

## Commands

The intended user interface is:

```bash
scripts/cascade live [--source PIPEWIRE_NODE] [OPTIONS]
scripts/cascade live --source PIPEWIRE_NODE --control-stdin --jsonl
scripts/cascade file AUDIO [OPTIONS]
just tui
just cascade-live
just cascade-file AUDIO
just cascade-loopback librispeech-test-clean
```

Ordinary repository checks never invoke live capture. Automated release
acceptance uses a uniquely named isolated PipeWire virtual source and public
audio, never the default source or a physical microphone. Fixtures include at
least one second of silence between utterances and one second of boundary
silence.

`scripts/cascade-benchmark` defaults to the reproducible `phrase` selection:
complete utterances ranked by distance from three seconds, with SHA-256 of the
utterance ID as the stable tie-breaker. This keeps the acceptance corpus aligned
with endpointed interactive phrases while retaining 31 `test-clean` speakers
and 28 `test-other` speakers. `--selection hash` retains the broader
SHA-256-ranked stress sample; it is deliberately not interchangeable with the
accepted phrase fixture.

`scripts/cascade-benchmark --transport pipewire-loopback DATASET` is the release
transport. It creates autoconnect-disabled mono virtual nodes, records their
exact graph identities, rejects a link to any physical/unknown endpoint, and
always addresses the virtual source and sink by their unique names. Capture is
bounded to the fixture plus a teardown margin and never writes PCM. Ordinary
file replay remains the default and does not claim loopback acceptance.

## Acceptance gates

Repository tests cover event ordering, revision replacement, authoritative
commit ordering, endpoint flush, cancellation, capture failure, Parakeet
failure, empty output, timeout, overload, late-result rejection, audit modes,
and no-overwrite behavior.

The final image must again pass the non-root, model-free, compiler/source/Python-
free, resolved-library, read-only-model, and network-disabled inspections. Real
T14 sessions must show one load per model in a healthy run, continuing Nemotron
decode while Parakeet corrects, and no swap growth attributable to peak resident
memory.

Both deterministic 100-utterance LibriSpeech subsets must use at least one
second of silence between utterances and report Nemotron WER, committed WER,
correction rate, transcript churn, degradation count, partial lag, correction
lag, RTF, CPU, peak RSS, and thermals. Acceptance requires contiguous events,
ordered commits, zero runtime failures or degraded segments, exactly one load
per model, no swap growth, p95 partial lag at most 750 ms, every correction
committed within 2.5 seconds, committed WER no worse than Nemotron, and RTF from
0.98 through 1.10 on either subset. PipeWire acceptance additionally requires
no physical-device links and complete playback, capture, process, and virtual-
node cleanup.

## Accepted T14 results

The release image was
`sha256:a170c7810eb41f5d5f3ec5fb7022709aa3bf6276a04964473c98a76665217250`.
Both runs used PipeWire 1.0.5, the default 800 ms endpoint, 160 ms right context,
880 ms token-to-acoustic shift, 320 ms acoustic tail, and a 2.5 second correction
deadline. They ran from clean revision `8f6ef4e`, loaded each model once, and
caused no swap growth.

| Fixture | Nemotron WER | Committed WER | Correction rate | Churn | Degraded | Partial p95 | Correction p95 / max | RTF | Peak RSS KiB | Package peak |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `test-clean`, 100 utterances | 4.87% | 4.35% | 27.88% | 4.77% | 0 | 142 ms | 635 / 847 ms | 1.00076 | 1,735,916 | 100 C |
| `test-other`, 100 utterances | 7.65% | 6.17% | 43.40% | 9.15% | 0 | 138 ms | 614 / 1,002 ms | 1.00081 | 1,736,400 | 98 C |

Every graph inspection found only the exact virtual source, virtual sink,
`pw-play`, and `pw-record` links. Both playback and bounded capture completed,
and cleanup verified that the uniquely named virtual nodes were absent. The
earlier file-transport paced and unpaced runs remain regression and CPU-pressure
evidence, not release acceptance. Raw events, transcripts, generated fixtures,
and local audit bundles remain outside Git. Reviewed configuration and aggregate
run identifiers are recorded in `docs/reproducibility-report.md`.
