"""Prepare a deterministic, licensed subset of COCO val2017 for local qualification.

Run with a Python environment containing Pillow. Keep the downloaded originals,
license metadata and derived thumbnails in the ignored benchmark directory.
"""
import argparse
import concurrent.futures
import json
import random
import shutil
import subprocess
import urllib.request
from collections import defaultdict
from pathlib import Path

from PIL import Image, ImageEnhance, ImageOps

CATEGORIES = ("airplane", "bus", "cat", "dog", "pizza", "train")
LICENSES = {4, 5, 8}


def select_photos(annotations, excluded=frozenset(), seed=1800, selected_categories=CATEGORIES):
    categories = {row["id"]: row["name"] for row in annotations["categories"]}
    images = {row["id"]: row for row in annotations["images"]}
    licenses = {row["id"]: row for row in annotations["licenses"]}
    objects = defaultdict(list)
    for item in annotations["annotations"]:
        objects[item["image_id"]].append(item)
    selected = []
    for category in selected_categories:
        candidates = []
        for image_id, instances in objects.items():
            image = images[image_id]
            if str(image_id) in excluded or image["license"] not in LICENSES:
                continue
            targets = {categories[item["category_id"]] for item in instances} & set(selected_categories)
            if targets != {category}:
                continue
            area = max(item["area"] for item in instances if categories[item["category_id"]] == category)
            if area / (image["height"] * image["width"]) >= 0.035:
                candidates.append(image)
        candidates.sort(key=lambda item: item["id"])
        random.Random(seed).shuffle(candidates)
        if len(candidates) < 16:
            raise ValueError(f"{category}: only {len(candidates)} candidates")
        for index, image in enumerate(candidates[:16]):
            selected.append({**image, "category": category, "split": "tune" if index < 4 else "heldout",
                             "variant_anchor": index in (0, 1, 4, 5), "license_info": licenses[image["license"]]})
    return selected


def download(photo, directory):
    destination = directory / photo["file_name"]
    if not destination.exists():
        revision = (directory.parent / "coco_revision.txt").read_text().strip()
        url = f"https://huggingface.co/datasets/merve/coco/resolve/{revision}/val2017/{photo['file_name']}"
        with urllib.request.urlopen(url, timeout=45) as response:
            data = response.read()
        destination.write_bytes(data)
    return destination


def prepare(photo, root, native_tool):
    original = download(photo, root / "originals")
    with Image.open(original) as source:
        image = ImageOps.exif_transpose(source).convert("RGB")
    source_id = str(photo["id"])
    rows = []

    def save(name, pixels, quality=80):
        filename = f"{source_id}-{name}.jpg"
        path = root / "photos" / filename
        if native_tool:
            staged = root / "staged" / filename
            if name == "original":
                shutil.copyfile(original, staged)
            else:
                pixels.save(staged, quality=quality if name == "compressed" else 95)
        else:
            pixels = pixels.copy()
            pixels.thumbnail((512, 512), Image.Resampling.LANCZOS)
            pixels.save(path, quality=quality)
        rows.append({"path": str(path.relative_to(root)), "id": f"{source_id}-{name}", "source": source_id,
                     "category": photo["category"], "split": photo["split"], "variant": name})

    save("original", image)
    if photo["variant_anchor"]:
        save("compressed", image, 35)
        save("resized", image.resize((max(1, image.width // 3), max(1, image.height // 3))))
        crop = (image.width // 10, image.height // 10, image.width * 9 // 10, image.height * 9 // 10)
        save("crop", image.crop(crop))
        save("rotated", image.rotate(12, resample=Image.Resampling.BICUBIC, expand=False, fillcolor=(128, 128, 128)))
        save("bright", ImageEnhance.Brightness(image).enhance(1.25))
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--native-tool", type=Path, help="Compiled agr-media encoder_thumbnails example")
    parser.add_argument("--exclude-manifest", type=Path, help="Exclude every source family in a prior corpus")
    parser.add_argument("--seed", type=int, default=1800)
    parser.add_argument("--categories", nargs="+", default=CATEGORIES)
    args = parser.parse_args()
    root = args.root
    for directory in ("originals", "photos", "staged"):
        (root / directory).mkdir(parents=True, exist_ok=True)
    excluded = ({row["source"] for row in json.loads(args.exclude_manifest.read_text())}
                if args.exclude_manifest else frozenset())
    selected = select_photos(json.loads((root / "instances_val2017.json").read_text()), excluded, args.seed, args.categories)
    (root / "photo_sources.json").write_text(json.dumps(selected, indent=2))
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        batches = list(pool.map(lambda photo: prepare(photo, root, args.native_tool), selected))
    if args.native_tool:
        subprocess.run([str(args.native_tool), str(root / "staged"), str(root / "photos")], check=True)
    manifest = [row for batch in batches for row in batch]
    (root / "manifest.json").write_text(json.dumps(manifest, indent=2))
    print(f"Prepared {len(manifest)} images from {len(selected)} licensed originals", flush=True)


if __name__ == "__main__":
    main()
