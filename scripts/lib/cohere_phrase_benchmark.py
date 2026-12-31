"""Evaluate Cohere on cached short public LibriSpeech utterances."""
from __future__ import annotations

import argparse
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import platform
import resource
import subprocess
import time

from batch_adapter import run_batch
from benchmark_set import CACHE, ENGINE, MODELS, ROOT, model_record
from cascade_benchmark import percentile, selected_rows
from evaluation import NORMALIZATION_VERSION, errors

COHERE = "onnx:cohere-transcribe-2-nano"
PARAKEET = "nemo:parakeet-tdt-v3"


def verify(alias: str) -> dict[str, str]:
    subprocess.run([ROOT / "scripts/verify-models", alias], check=True, stdout=subprocess.DEVNULL)
    return model_record(alias)


def score(rows: list[dict], hypotheses: dict[str, str]) -> dict:
    counts = [
        errors(row["reference"], hypotheses[row["utterance_id"]])
        for row in rows
    ]
    edits = sum(count["errors"] for count in counts)
    words = sum(count["reference_words"] for count in counts)
    return {
        "errors": edits,
        "reference_words": words,
        "wer": edits / words,
        "empty": sum(not text.strip() for text in hypotheses.values()),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dataset", choices=("librispeech-test-clean", "librispeech-test-other"))
    parser.add_argument("--limit", type=int, default=30)
    parser.add_argument("--threads", type=int, default=2)
    parser.add_argument("--compare-parakeet", action="store_true",
                        help="run the existing local NeMo container on the identical inputs")
    args = parser.parse_args()
    if args.limit <= 0 or args.threads <= 0:
        parser.error("--limit and --threads must be positive")

    os.environ["HF_HUB_OFFLINE"] = "1"
    try:
        import onnx_asr
        import onnxruntime
    except ImportError:
        parser.exit(2, "error: install the Cohere evaluation runtime documented in docs/benchmarking.md\n")

    manifest, rows = selected_rows(args.dataset, args.limit, "phrase")
    model = verify(COHERE)
    baseline = verify(PARAKEET) if args.compare_parakeet else None
    if baseline:
        image = subprocess.check_output(
            [ENGINE, "image", "inspect", "asr-nemo-speech", "--format", "{{.Id}}"], text=True
        ).strip()
    audio_seconds = sum(row["duration_seconds"] for row in rows)
    options = onnxruntime.SessionOptions()
    options.intra_op_num_threads = args.threads
    options.inter_op_num_threads = 1
    started = time.perf_counter()
    recognizer = onnx_asr.load_model(
        "cohere-transcribe-2", MODELS / model["destination"], quantization="int8",
        providers=["CPUExecutionProvider"], sess_options=options,
    )
    load_seconds = time.perf_counter() - started

    hypotheses = {}
    timings = []
    for row in rows:
        started = time.perf_counter()
        hypotheses[row["utterance_id"]] = recognizer.recognize(
            Path(row["prepared_path"]), language="en", verbatim=True
        )
        timings.append(time.perf_counter() - started)

    report = {
        "dataset": args.dataset,
        "manifest_sha256": hashlib.sha256(manifest.read_bytes()).hexdigest(),
        "selection": "nearest 3 seconds, then SHA-256 of utterance ID",
        "utterances": len(rows),
        "audio_seconds": audio_seconds,
        "normalization": NORMALIZATION_VERSION,
        "architecture": platform.machine(),
        "cohere": {
            **score(rows, hypotheses),
            "revision": model["revision"],
            "onnx_asr": importlib.metadata.version("onnx-asr"),
            "onnxruntime": onnxruntime.__version__,
            "intra_op_threads": args.threads,
            "load_seconds": load_seconds,
            "decode_rtf": sum(timings) / audio_seconds,
            "p95_decode_ms": 1000 * percentile(timings, 0.95),
            "max_decode_ms": 1000 * max(timings),
            "above_2500_ms": sum(timing > 2.5 for timing in timings),
            "peak_rss_kib": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
        },
    }
    if baseline:
        del recognizer
        batch = run_batch(baseline, rows, MODELS, CACHE, args.threads, local_image=image)
        if batch.failures or len(batch.hypotheses) != len(rows):
            parser.exit(1, f"error: Parakeet failed on {len(batch.failures)} inputs; "
                        f"received {len(batch.hypotheses)}/{len(rows)} hypotheses\n")
        report["parakeet"] = {
            **score(rows, batch.hypotheses),
            "revision": baseline["revision"],
            "image_id": image,
            "batch_wall_rtf": batch.wall_seconds / audio_seconds,
            "peak_rss_kib": batch.peak_rss_kb,
        }
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
