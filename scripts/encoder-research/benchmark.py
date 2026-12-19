"""Measure image encoder latency, throughput and output on a prepared manifest."""
import argparse
import json
import resource
import time
from pathlib import Path

import numpy as np
import torch
from PIL import Image, ImageOps
from transformers import AutoModel


class Encoder(torch.nn.Module):
    def __init__(self, model_path, name):
        super().__init__()
        model = AutoModel.from_pretrained(model_path, local_files_only=True, attn_implementation="eager")
        self.model = model.vision_model if name == "siglip2" else model

    def forward(self, pixels):
        return self.model(pixel_values=pixels).pooler_output



class FixedDinov2(torch.nn.Module):
    """Freeze positional interpolation for a batch of one 224-pixel image."""
    def __init__(self, model):
        super().__init__()
        self.projection = model.embeddings.patch_embeddings.projection
        self.layers = model.encoder.layer
        self.layernorm = model.layernorm
        self.register_buffer("class_token", model.embeddings.cls_token.detach())
        dummy = torch.zeros((1, 257, 384), dtype=torch.float32)
        with torch.no_grad():
            positions = model.embeddings.interpolate_pos_encoding(dummy, 224, 224)
        self.register_buffer("positions", positions.detach())

    def forward(self, pixels):
        tokens = self.projection(pixels).flatten(2).transpose(1, 2)
        hidden = torch.cat((self.class_token, tokens), dim=1) + self.positions
        for layer in self.layers:
            hidden = layer(hidden, None)
        return self.layernorm(hidden)[:, 0, :]


class FixedSiglip(torch.nn.Module):
    """Use fixed image and pooling shapes, avoiding dynamic attention export."""
    def __init__(self, model):
        super().__init__()
        self.projection = model.embeddings.patch_embedding
        self.layers = model.encoder.layers
        self.norm = model.post_layernorm
        self.pool_norm = model.head.layernorm
        self.pool_mlp = model.head.mlp
        self.output_projection = model.head.attention.out_proj
        self.heads = model.config.num_attention_heads
        self.width = model.config.hidden_size
        self.head_width = self.width // self.heads
        self.patch_count = 196
        positions = model.embeddings.position_embedding(model.embeddings.position_ids)
        self.register_buffer("positions", positions.detach())
        self.register_buffer("probe", model.head.probe.detach())
        self.register_buffer("projection_weight", model.head.attention.in_proj_weight.detach())
        self.register_buffer("projection_bias", model.head.attention.in_proj_bias.detach())

    def forward(self, pixels):
        hidden = self.projection(pixels).flatten(2).transpose(1, 2) + self.positions
        for layer in self.layers:
            hidden = layer(hidden, None)
        hidden = self.norm(hidden)
        query_weight, key_weight, value_weight = self.projection_weight.chunk(3, dim=0)
        query_bias, key_bias, value_bias = self.projection_bias.chunk(3, dim=0)
        query = torch.nn.functional.linear(self.probe, query_weight, query_bias)
        key = torch.nn.functional.linear(hidden, key_weight, key_bias)
        value = torch.nn.functional.linear(hidden, value_weight, value_bias)
        query = query.reshape(1, 1, self.heads, self.head_width).transpose(1, 2)
        key = key.reshape(1, self.patch_count, self.heads, self.head_width).transpose(1, 2)
        value = value.reshape(1, self.patch_count, self.heads, self.head_width).transpose(1, 2)
        weights = torch.softmax(query @ key.transpose(-2, -1) * (self.head_width ** -0.5), dim=-1)
        pooled = (weights @ value).transpose(1, 2).reshape(1, 1, self.width)
        pooled = self.output_projection(pooled)
        return (pooled + self.pool_mlp(self.pool_norm(pooled)))[:, 0, :]

def prepare(path, model, recipe):
    with Image.open(path) as source:
        image = source.convert("RGB")
    if recipe == "fit":
        resized = ImageOps.contain(image, (224, 224), Image.Resampling.BICUBIC)
        background = (124, 116, 104) if model == "dinov2" else (128, 128, 128)
        canvas = Image.new("RGB", (224, 224), background)
        canvas.paste(resized, ((224 - resized.width) // 2, (224 - resized.height) // 2))
        image = canvas
    elif model == "dinov2":
        scale = 256 / min(image.size)
        resized = image.resize((int(image.width * scale), int(image.height * scale)), Image.Resampling.BICUBIC)
        image = ImageOps.crop(resized, ((resized.width - 224) // 2, (resized.height - 224) // 2,
                                       (resized.width - 224 + 1) // 2, (resized.height - 224 + 1) // 2))
    else:
        image = image.resize((224, 224), Image.Resampling.BILINEAR)
    mean = np.array([.485, .456, .406] if model == "dinov2" else [.5] * 3, dtype=np.float32)
    std = np.array([.229, .224, .225] if model == "dinov2" else [.5] * 3, dtype=np.float32)
    rgb = np.asarray(image, dtype=np.float32) / 255
    return np.ascontiguousarray(((rgb - mean) / std).transpose(2, 0, 1)[None])


def normalize(vector):
    vector = np.asarray(vector, dtype=np.float32).reshape(-1)
    norm = np.linalg.norm(vector)
    if not np.isfinite(vector).all() or not np.isfinite(norm) or norm <= 0:
        raise ValueError("invalid encoder output")
    return vector / norm


def make_predictor(args):
    model_path = args.root / "models" / args.model
    if args.engine.startswith("coreml"):
        import coremltools as ct

        units = {"coreml-all": ct.ComputeUnit.ALL, "coreml-cpu-ne": ct.ComputeUnit.CPU_AND_NE,
                 "coreml-cpu-gpu": ct.ComputeUnit.CPU_AND_GPU, "coreml-cpu": ct.ComputeUnit.CPU_ONLY}
        package = args.root / "models" / f"{args.model}.mlpackage"
        if not package.exists():
            raise FileNotFoundError(f"Convert model first: {package}")
        model = ct.models.MLModel(str(package), compute_units=units[args.engine])
        output = model.get_spec().description.output[0].name
        return lambda pixels: normalize(model.predict({"pixels": pixels})[output])
    device = torch.device(args.engine)
    if device.type == "mps" and not torch.backends.mps.is_available():
        raise RuntimeError("MPS unavailable")
    model = Encoder(model_path, args.model).eval().to(device)

    def predict(pixels):
        with torch.inference_mode():
            vector = model(torch.from_numpy(pixels).to(device)).cpu().numpy()
        return normalize(vector)

    return predict


def convert(args):
    import coremltools as ct

    model = Encoder(args.root / "models" / args.model, args.model).eval()
    sample = torch.zeros((1, 3, 224, 224), dtype=torch.float32)
    fixed = (FixedDinov2(model.model) if args.model == "dinov2" else FixedSiglip(model.model)).eval()
    with torch.no_grad():
        torch.testing.assert_close(model(sample), fixed(sample), rtol=1e-5, atol=1e-5)
        probe = torch.randn(sample.shape, generator=torch.Generator().manual_seed(18))
        torch.testing.assert_close(model(probe), fixed(probe), rtol=1e-4, atol=1e-4)
    model = fixed
    with torch.no_grad():
        traced = torch.jit.trace(model, sample, check_trace=False, strict=False)
    package = args.root / "models" / f"{args.model}.mlpackage"
    converted = ct.convert(traced, inputs=[ct.TensorType(name="pixels", shape=sample.shape, dtype=np.float32)],
                           outputs=[ct.TensorType(name="embedding", dtype=np.float32)],
                           convert_to="mlprogram", compute_precision=ct.precision.FLOAT16,
                           minimum_deployment_target=ct.target.macOS15, skip_model_load=True)
    converted.save(str(package))
    size = sum(path.stat().st_size for path in package.rglob("*") if path.is_file())
    print(f"Converted {args.model}: {size} bytes", flush=True)


def benchmark(args):
    manifest = json.loads((args.root / "manifest.json").read_text())
    paths = [args.root / row["path"] for row in manifest]
    first = prepare(paths[0], args.model, args.recipe)
    start = time.perf_counter()
    predict = make_predictor(args)
    load = time.perf_counter() - start
    start = time.perf_counter()
    initial = predict(first)
    first_ms = (time.perf_counter() - start) * 1000
    for path in paths[:5]:
        predict(prepare(path, args.model, args.recipe))
    timings, vectors = [], []
    start = time.perf_counter()
    for pass_index in range(args.passes):
        for path in paths:
            item_start = time.perf_counter()
            vector = predict(prepare(path, args.model, args.recipe))
            timings.append((time.perf_counter() - item_start) * 1000)
            if pass_index == 0:
                vectors.append(vector)
    elapsed = time.perf_counter() - start
    matrix = np.stack(vectors)
    repeat_cosine = float(initial @ matrix[0])
    meta = {"model": args.model, "engine": args.engine, "recipe": args.recipe, "threads": args.threads,
            "dimensions": matrix.shape[1], "count": len(paths), "passes": args.passes, "load_seconds": load, "first_ms": first_ms,
            "p50_ms": float(np.percentile(timings, 50)), "p95_ms": float(np.percentile(timings, 95)),
            "photos_per_second": len(timings) / elapsed, "peak_resident_bytes": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
            "repeat_cosine": repeat_cosine}
    name = f"{args.model}-{args.recipe}-{args.engine}"
    np.savez_compressed(args.root / "results" / f"{name}.npz", embeddings=matrix, latency_ms=np.asarray(timings))
    (args.root / "results" / f"{name}.json").write_text(json.dumps(meta, indent=2))
    print(json.dumps(meta, indent=2), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--model", choices=["dinov2", "siglip2"], required=True)
    parser.add_argument("--engine", choices=["cpu", "mps", "coreml-all", "coreml-cpu-ne", "coreml-cpu-gpu", "coreml-cpu"], default="cpu")
    parser.add_argument("--recipe", choices=["reference", "fit"], default="reference")
    parser.add_argument("--threads", type=int, default=6)
    parser.add_argument("--passes", type=int, default=1)
    parser.add_argument("--convert", action="store_true")
    args = parser.parse_args()
    torch.set_num_threads(args.threads)
    if args.convert:
        convert(args)
    else:
        benchmark(args)


if __name__ == "__main__":
    main()
