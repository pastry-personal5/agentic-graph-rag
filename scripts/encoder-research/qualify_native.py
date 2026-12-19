"""Measure native preprocessing parity or score a fresh labeled corpus."""

import argparse
import ast
import itertools
import json
import math
import random
import statistics
import struct
import zipfile
from pathlib import Path


def dot(left, right):
    return sum(a * b for a, b in zip(left, right, strict=True))


def load_native(path):
    vectors = [json.loads(line) for line in path.read_text().splitlines()]
    if not vectors or any(len(vector) != 384 or
                          not math.isclose(dot(vector, vector), 1.0, abs_tol=1e-5)
                          for vector in vectors):
        raise ValueError("expected finite unit-length native embeddings")
    return vectors


def load_reference(path):
    with zipfile.ZipFile(path) as archive:
        data = archive.read("embeddings.npy")
    if data[:8] != b"\x93NUMPY\x01\x00":
        raise ValueError("expected a NumPy v1 reference matrix")
    offset = struct.unpack_from("<H", data, 8)[0] + 10
    header = ast.literal_eval(data[10:offset].decode())
    rows, columns = header["shape"]
    if columns != 384 or header["descr"] != "<f4" or header["fortran_order"]:
        raise ValueError("expected row-major float32 reference vectors")
    values = struct.unpack_from(f"<{rows * columns}f", data, offset)
    return [values[i:i + columns] for i in range(0, len(values), columns)]


def similarities(vectors):
    n = len(vectors)
    scores = [[1.0] * n for _ in range(n)]
    for i, j in itertools.combinations(range(n), 2):
        scores[i][j] = scores[j][i] = dot(vectors[i], vectors[j])
    return scores


def top(scores, anchor, candidates):
    return sorted((i for i in candidates if i != anchor),
                  key=lambda i: (-scores[anchor][i], i))[:10]


def parity(native, reference):
    if len(native) != len(reference):
        raise ValueError("native and reference counts differ")
    native_scores = similarities(native)
    reference_scores = similarities(reference)
    candidates = range(len(native))
    return {
        "count": len(native),
        "minimum_same_image_cosine": min(dot(a, b) for a, b in zip(native, reference)),
        "mean_top_ten_overlap": statistics.mean(
            len(set(top(native_scores, i, candidates)) & set(top(reference_scores, i, candidates)))
            / min(10, len(native) - 1) for i in candidates
        ),
    }


def quality(vectors, manifest):
    if len(vectors) != len(manifest):
        raise ValueError("manifest and embedding counts differ")
    scores = similarities(vectors)

    def originals(split):
        return [i for i, row in enumerate(manifest)
                if row["split"] == split and row["variant"] == "original"]

    def negatives(anchor, candidates):
        return [i for i in candidates if manifest[i]["category"] != manifest[anchor]["category"]]

    tune = originals("tune")
    heldout = originals("heldout")
    tuning_families = {manifest[i]["source"] for i in tune}
    if tuning_families & {manifest[i]["source"] for i in heldout}:
        raise ValueError("source-photo families overlap across splits")

    # Choose a threshold based solely on tuning queries. With this small
    # tuning set, aim for at most 5% false matches to leave headroom.
    tune_maxima = sorted(max(scores[i][j] for j in negatives(i, tune)) for i in tune)
    allowed = len(tune_maxima) // 20
    cutoff = math.nextafter(tune_maxima[-1 - allowed], math.inf)
    near_recalls, near_at_cutoff, broad_precision, display_broad = [], [], [], []
    no_match_rates = {12: [], 30: [], 60: []}
    heldout_all = [i for i, row in enumerate(manifest) if row["split"] == "heldout"]
    for anchor in heldout:
        row = manifest[anchor]
        near = {i for i in heldout_all if i != anchor and manifest[i]["source"] == row["source"]}
        if near:
            ranked = set(top(scores, anchor, heldout_all)) & near
            near_recalls.append(len(ranked) / len(near))
            near_at_cutoff.append(sum(scores[anchor][i] >= cutoff for i in ranked) / len(near))
        broad = [i for i in top(scores, anchor, heldout)
                 if manifest[i]["category"] == row["category"]]
        broad_precision.append(len(broad) / 10)
        display_broad.append(sum(scores[anchor][i] >= cutoff for i in broad) / 10)
        distractors = negatives(anchor, heldout)
        random.Random(1812 + anchor).shuffle(distractors)
        for size, flags in no_match_rates.items():
            flags.append(any(scores[anchor][i] >= cutoff for i in distractors[:size]))
    return {
        "holdout_originals": len(heldout),
        "holdout_copy_anchors": len(near_recalls),
        "cutoff": cutoff,
        "near_recall_at_10": statistics.mean(near_recalls),
        "near_recall_at_10_at_cutoff": statistics.mean(near_at_cutoff),
        "broad_precision_at_10": statistics.mean(broad_precision),
        "broad_precision_at_10_at_cutoff": statistics.mean(display_broad),
        "negative_only_false_match_rate": {size: statistics.mean(flags) for size, flags in no_match_rates.items()},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("native", type=Path)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--reference", type=Path)
    source.add_argument("--manifest", type=Path)
    args = parser.parse_args()
    native = load_native(args.native)
    if args.reference:
        result = parity(native, load_reference(args.reference))
    else:
        result = quality(native, json.loads(args.manifest.read_text()))
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
