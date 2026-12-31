# Benchmarking contract

The benchmark harness preserves both performance measurements and raw model
output. Each JSONL record contains enough provenance to interpret it later:

- runtime name and pinned version or commit;
- image identity and size;
- model alias, artifact revision, SHA-256, quantization, and weight size;
- host CPU and thread count;
- original audio path or user-supplied identifier and duration;
- normalization and segmentation strategy;
- wall time, CPU user/system time, peak RSS, and exit status;
- transcript plus timestamp or segment availability;
- benchmark timestamp and tool schema version.

Real-time factor is defined as:

```text
RTF = wall_seconds / audio_seconds
x_realtime = audio_seconds / wall_seconds
```

An RTF of `0.5` is twice realtime; `0.1` is ten times realtime. Both values are
reported because the inverse is easier to scan while RTF is conventional.

## Comparison rules

Raw/native decoding and production long-form VAD/chunking are separate modes.
A result must name its mode and segmentation parameters. Runs are comparable
only when normalization and segmentation are equivalent or the difference is
made explicit.

Accuracy details retain both raw and normalized text. English normalization
policy `english-upper-apostrophe-v1` uppercases text, normalizes apostrophes,
replaces other punctuation with spaces, and collapses whitespace. Aggregate WER
stores substitutions, deletions, insertions, reference words, and failures.

## Measurement boundary

`scripts/benchmark` verifies the model checksum and inspects the image before
starting the clock. Its timed region then includes Docker startup, temporary
16 kHz mono PCM16 normalization, model loading, and inference. This is an
end-to-end user-visible measurement, not a kernel-only inference timer.

GNU `/usr/bin/time` runs inside the image and supplies recognizer CPU time and
peak RSS. Host nanosecond timestamps supply end-to-end elapsed time, including
container startup, and FFprobe supplies source duration. The script appends one
compact record under an exclusive `flock`, including failed runs and their exit
status. The default destination is `/data/benchmarks/native-asr/runs.jsonl`.

`scripts/run-full-benchmark` is the durable public runner for the reviewed
matrix. It executes the nine-alias smoke and subset gates, the eight full-split
finalist cells, the streaming matrix, validation after each phase, and a final
resume audit. It holds an exclusive ledger lock and requests a system sleep
inhibitor while active. `scripts/run-test-clean-pair` provides the narrower
two-model recovery run used during the original benchmark campaign. Both use
the shared external-path defaults and accept the documented `NATIVE_ASR_*`
overrides.

## Public evaluation sets

`scripts/datasets` locks, fetches, verifies, and prepares LibriSpeech
`test-clean`/`test-other` and AMI `ES2004a`. Official archives remain cached;
timed inputs are precomputed 16 kHz mono PCM16 files. JSONL manifests preserve
utterance ID, split, paths, raw reference, duration, speaker, and source digest.

`scripts/benchmark-set` ranks subset candidates by SHA-256 of utterance ID and
scores independent reference/hypothesis pairs with a fingerprinted
runtime-specific batching policy. Most runtimes use one container and one model
load for the set. Sherpa Parakeet uses bounded groups and the pinned Silero VAD
path for utterances over 20 seconds to avoid the upstream offline CLI's large
concurrent-stream and long-utterance failure modes. An exit-zero empty group is
recursively bisected; an affected singleton uses VAD, then balanced lossless
chunks of at most 10 seconds only if VAD is also empty. Retry processes are
included in timing, RSS, and model-load metrics, while nonzero exits remain
failures. Detail output is atomic and prior runs remain. Resume requires
identical image, model, dataset, preprocessing, adapter, and options. A separate
single-utterance cold calibration probe records startup, model load, and
first-inference wall time; it is not included in the batch RTF.

Streaming JSONL uses `stt_partial`, `stt_final`, `stt_error`, and `stt_metrics`
with ordered sequence, audio position, monotonic time, text, finality, and
latency. Sherpa and NeMo expose stateful file decoding but no incremental CLI
callback, so their adapters report zero partials instead of inventing them.
Streaming summaries retain image/model/audio/adapter fingerprints, CPU time,
peak RSS, RTF, failures, and event-order validation. Paced runs report partial
and finalization lag; unpaced AMI runs leave those latency fields null rather
than subtracting media time from throughput time.

The interactive cascade benchmark has two transports. `file` remains the
default deterministic regression path. `pipewire-loopback` creates one uniquely
named mono virtual sink/source pair with autoconnect disabled, starts live
capture against the exact source only after both models report readiness, and
plays the fixture to the exact sink. The fixture includes one second of leading
and trailing boundary silence in addition to inter-utterance silence. PipeWire
version, node IDs and serials, exact links, physical-device isolation checks,
playback/capture status, and teardown are recorded in the external summary.
Captured PCM is streamed directly to the cascade and is never saved.

Loopback release acceptance additionally requires one load per model, no swap
growth, RTF from 0.98 through 1.10, and complete process/node cleanup. It is
deliberately excluded from `scripts/check` because it needs the user PipeWire
session, real weights, the runtime image, and elapsed real time.

The latest engineering, deterministic subset, and initial full-split
validation, plus the boundary between completed and pending stages, are in
[`reproducibility-report.md`](reproducibility-report.md).

The exact records behind the nine-model 100-utterance comparison are versioned
in
[`benchmarks/published/2026-08-09-librispeech-100`](../benchmarks/published/2026-08-09-librispeech-100/README.md).
The initial two-model full `test-clean` records are versioned separately in
[`benchmarks/published/2026-08-09-librispeech-test-clean-pair`](../benchmarks/published/2026-08-09-librispeech-test-clean-pair/README.md).
Generated ledgers remain external by default; only reviewed snapshots derived
from public evaluation corpora belong in that directory.

## Cohere Nano phrase evaluation

The experimental evaluator takes prepared, cached public LibriSpeech audio
only. It selects the complete utterances nearest three seconds, using the
same ordering as the interactive fixture generator. It decodes each clip
individually with a persistent CPU session in English verbatim mode. It emits
aggregate JSON with WER, model load time, per-phrase latency summaries and
decode real-time factor. No transcript text or audio is written by the
evaluator.

```bash
just model onnx:cohere-transcribe-2-nano
python3 -m venv /data/native-asr-cohere/venv
/data/native-asr-cohere/venv/bin/pip install 'onnx-asr==0.14.0' 'onnxruntime==1.32.0' 'numpy==2.6.0'
NATIVE_ASR_COHERE_PYTHON=/data/native-asr-cohere/venv/bin/python \
  scripts/cohere-phrase-benchmark librispeech-test-clean --limit 30
```

The evaluator loads the exact local INT8 tree and requires a verified model.
With an existing local `asr-nemo-speech` image and verified Parakeet weights,
append `--compare-parakeet` to score the identical clips using the standard
native batch adapter. Its batch wall time includes container startup and model
loading, while Cohere decode time is measured after model loading. The WERs
use the same references and normalizer. For live acceptance, measure endpoint
timing, concurrent decode, correction queue behavior and degraded commits
through the cascade.
