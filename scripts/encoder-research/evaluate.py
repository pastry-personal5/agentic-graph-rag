"""Evaluate near-duplicate and broad-subject retrieval separately on held-out photos."""
import argparse
import json
from pathlib import Path

import numpy as np


def ranking(scores, query, candidates):
    return sorted((i for i in candidates if i != query), key=lambda i: (-scores[query, i], i))


def dcg(relevance):
    return sum(value / np.log2(rank + 2) for rank, value in enumerate(relevance))


def evaluate(scores, manifest, split):
    indices = [i for i, row in enumerate(manifest) if row["split"] == split]
    originals = [i for i in indices if manifest[i]["variant"] == "original"]
    recall, broad_precision, ndcg, negative_max, classes = [], [], [], [], {}
    for query in originals:
        row = manifest[query]
        near = {i for i in indices if manifest[i]["source"] == row["source"] and i != query}
        if near:
            top = ranking(scores, query, indices)[:10]
            recall.append(len(set(top) & near) / len(near))
        top = ranking(scores, query, originals)[:10]
        matches = [int(manifest[i]["category"] == row["category"]) for i in top]
        precision = np.mean(matches)
        broad_precision.append(precision)
        relevant_count = sum(manifest[i]["category"] == row["category"] for i in originals if i != query)
        ndcg.append(dcg(matches) / dcg([1] * min(10, relevant_count)))
        classes.setdefault(row["category"], []).append(precision)
        negative_max.append(max(scores[query, i] for i in originals if manifest[i]["category"] != row["category"]))
    return {"near_recall_at_10": float(np.mean(recall)), "near_queries": len(recall),
            "broad_precision_at_10": float(np.mean(broad_precision)), "broad_ndcg_at_10": float(np.mean(ndcg)),
            "broad_queries": len(originals), "by_category": {name: float(np.mean(values)) for name, values in classes.items()},
            "no_match_max_median": float(np.median(negative_max)), "no_match_max_p95": float(np.percentile(negative_max, 95))}


def pairs(scores, manifest, split):
    indices = [i for i, row in enumerate(manifest) if row["split"] == split and row["variant"] == "original"]
    return np.asarray([(scores[i, j], int(manifest[i]["category"] == manifest[j]["category"]))
                       for i in indices for j in indices if i < j])


def threshold_metrics(data, threshold):
    predicted = data[:, 0] >= threshold
    positive = data[:, 1] == 1
    tp = int(np.sum(predicted & positive))
    fp = int(np.sum(predicted & ~positive))
    fn = int(np.sum(~predicted & positive))
    precision = tp / max(tp + fp, 1)
    recall = tp / max(tp + fn, 1)
    return {"precision": precision, "recall": recall, "f1": 2 * precision * recall / max(precision + recall, 1e-8),
            "negative_false_positive_rate": fp / max(int(np.sum(~positive)), 1)}


def threshold(scores, manifest):
    tuning = pairs(scores, manifest, "tune")
    cutoff = max(np.unique(tuning[:, 0]), key=lambda value: (threshold_metrics(tuning, value)["f1"], value))
    def originals(split):
        return [i for i, row in enumerate(manifest) if row["split"] == split and row["variant"] == "original"]

    def negative_maximums(indices):
        return np.asarray([max(scores[i, j] for j in indices if manifest[i]["category"] != manifest[j]["category"])
                           for i in indices])

    heldout_originals = originals("heldout")
    negative_only_maximums = negative_maximums(heldout_originals)
    near_scores = np.asarray([scores[i, j] for i in heldout_originals for j, row in enumerate(manifest)
                              if row["source"] == manifest[i]["source"] and row["variant"] != "original"])
    strict_cutoff = float(np.percentile(negative_maximums(originals("tune")), 90))
    return {"score_cutoff": float(cutoff), "tune": threshold_metrics(tuning, cutoff),
            "heldout": threshold_metrics(pairs(scores, manifest, "heldout"), cutoff),
            "negative_only_query_false_match_rate": float(np.mean(negative_only_maximums >= cutoff)),
            "near_variant_coverage": float(np.mean(near_scores >= cutoff)),
            "strict_cutoff": strict_cutoff,
            "strict_heldout": threshold_metrics(pairs(scores, manifest, "heldout"), strict_cutoff),
            "strict_negative_only_query_false_match_rate": float(np.mean(negative_only_maximums >= strict_cutoff)),
            "strict_near_variant_coverage": float(np.mean(near_scores >= strict_cutoff))}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    rows = json.loads((args.root / "manifest.json").read_text())
    results = {}
    for file in sorted((args.root / "results").glob("*.npz")):
        embeddings = np.load(file)["embeddings"]
        scores = embeddings @ embeddings.T
        results[file.stem] = {"heldout": evaluate(scores, rows, "heldout"), "threshold": threshold(scores, rows)}
    vision_file = args.root / "results/vision.json"
    if vision_file.exists():
        vision = json.loads(vision_file.read_text())
        vectors = np.asarray(vision["vectors"], dtype=np.float32)
        norms = np.linalg.norm(vectors, axis=1)
        embeddings = vectors / norms[:, None]
        cosine = embeddings @ embeddings.T
        distances = np.asarray(vision["distances"], dtype=np.float32)
        results["vision-cosine"] = {"heldout": evaluate(cosine, rows, "heldout"), "threshold": threshold(cosine, rows),
                                    "norm_min": float(min(norms)), "norm_max": float(max(norms)),
                                    "distance_squared_error_max": float(np.max(np.abs(distances ** 2 - (2 - 2 * cosine))))}
        results["vision-native-distance"] = {"heldout": evaluate(-distances, rows, "heldout"), "threshold": threshold(-distances, rows)}
    output = args.root / "results/quality.json"
    output.write_text(json.dumps(results, indent=2))
    for model, result in results.items():
        heldout = result["heldout"]
        cutoff = result["threshold"]
        print(f"{model}: near recall@10 {heldout['near_recall_at_10']:.3f}, broad P@10 {heldout['broad_precision_at_10']:.3f}, "
              f"nDCG@10 {heldout['broad_ndcg_at_10']:.3f}, cutoff {cutoff['score_cutoff']:.3f}, heldout F1 {cutoff['heldout']['f1']:.3f}")


if __name__ == "__main__":
    main()
