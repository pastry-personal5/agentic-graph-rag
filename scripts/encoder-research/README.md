# M18 encoder qualification tools

Run these scripts from the repository root with an Apple silicon Mac and a local Python environment containing PyTorch, Transformers, Pillow and NumPy. Core ML conversion and Python prediction also use Core ML Tools. See the [milestone research note](../../docs/archive/phase-1/milestone-18-image-encoder-research.md) for the measured tool versions, pinned model and dataset revisions, and results. Use an isolated research environment with the approved tools.

Set `AGR_BENCH_PY` to that environment's Python executable. All downloaded images, weights, converted packages, intermediate files and detailed results belong in `target/m18-encoder-research/`.

1. Download `config.json`, `preprocessor_config.json`, and `model.safetensors` for the pinned `facebook/dinov2-small` and `google/siglip2-base-patch16-224` revisions into `models/dinov2/` and `models/siglip2/` under the benchmark directory. Record each revision in `revision.txt`. Download `annotations/instances_val2017.json` from the pinned `merve/coco` dataset revision and save it as `instances_val2017.json` in the benchmark directory. Write the dataset revision to `coco_revision.txt`.
2. Prepare 96 licensed COCO originals and transformed copies through the production media adapter. The script records source URLs and license information with the selected IDs.

   ```sh
   cargo build -p agr-media --example encoder_thumbnails
   "$AGR_BENCH_PY" scripts/encoder-research/prepare_photos.py target/m18-encoder-research \
       --native-tool target/debug/examples/encoder_thumbnails
   ```

3. Create the `results` directory under the benchmark root, then compile and run the Apple Vision baseline.

   ```sh
   mkdir -p target/m18-encoder-research/results
   xcrun swiftc -O scripts/encoder-research/vision.swift -o target/m18-encoder-research/vision
   target/m18-encoder-research/vision target/m18-encoder-research 10
   ```

4. Measure each candidate separately to avoid interference. Set `HF_HUB_OFFLINE=1` and `TRANSFORMERS_OFFLINE=1` during execution. The reference preprocessing reproduces the fixed image shape and normalization from the published processors. `fit` preserves the whole image in the input rectangle. The following example converts DINOv2 and benchmarks CPU, GPU and Core ML; repeat for SigLIP2 and compare both recipes.

   ```sh
   "$AGR_BENCH_PY" scripts/encoder-research/benchmark.py target/m18-encoder-research --model dinov2 --engine cpu --passes 3
   "$AGR_BENCH_PY" scripts/encoder-research/benchmark.py target/m18-encoder-research --model dinov2 --engine mps --passes 5
   "$AGR_BENCH_PY" scripts/encoder-research/benchmark.py target/m18-encoder-research --model dinov2 --convert
   "$AGR_BENCH_PY" scripts/encoder-research/benchmark.py target/m18-encoder-research --model dinov2 --engine coreml-all --passes 10
   "$AGR_BENCH_PY" scripts/encoder-research/evaluate.py target/m18-encoder-research
   ```

Each performance run stores structured timing metadata and the first-pass embeddings, then the evaluator computes held-out metrics. The images are grouped by their original source so transformed variants remain in the same tuning or held-out split. Record the measured results in the research note. Keep the downloaded photos, model artifacts and vector outputs out of Git.

## Neo4j retrieval pilot

After generating the DINOv2 reference CPU/GPU Core ML embedding matrix, run the isolated 100,000-vector pilot from the repository root with the existing Neo4j Community installation. This uses the standard Python library and the repository's disposable Neo4j harness. Native permissions may be needed to start the private loopback service.

```sh
python3 scripts/encoder-research/neo4j_retrieval_pilot.py
```

The script creates synthetic vectors around the existing 96 original photo embeddings, evaluates exact and approximate cosine retrieval for 30 warmed query anchors across five account scopes, and deletes the disposable service afterwards. Its data directories and ports are independent of the owner's service. Results and server logs go under `target/m18-encoder-research/`. See the [retrieval pilot](../../docs/archive/phase-1/milestone-18-photo-similarity-research.md#neo4j-retrieval-pilot--2026-12-19) for the measured results and limitations.

## Native parity and independent cutoff qualification

Build the production inference example with `cargo build -p agr-media --example encoder_vectors`. Feed it one absolute JPEG path per line, in manifest order, and pass the verified local `dinov2.mlpackage` path as its argument. Save stdout as JSONL under the ignored benchmark directory.

Use `python3 scripts/encoder-research/qualify_native.py vectors.jsonl --reference reference.npz` for parity. For fresh quality qualification, prepare a separate benchmark directory with the same licensed annotation source and call `prepare_photos.py` with `--exclude-manifest` pointing to the original study manifest, `--seed 1812`, `--categories car bed horse toilet elephant laptop`, and the native thumbnail tool. The two experiments share no source-photo families. Score its native vectors with `qualify_native.py vectors.jsonl --manifest manifest.json`. This fits the cutoff on tuning families and reports quality on held-out families across increasing distractor counts.
