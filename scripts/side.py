#!/usr/bin/env python3
"""Put the old page's reference shot and the libewe build's shot of the same
scene side by side: <folder>/side/<scene>-<theme>.png = ref (left) | new
(right), an 8 px grey seam between. A narrow scene's new shot is cropped to
the width in its name (narrow-700-…: the root was laid out at 700 px inside
cage's 1280 px output). Also prints, per pair, the share of pixels that
differ by more than a small threshold — a pointer to where to look, not a
verdict (fonts are rasterised by WebKit on one side and cosmic-text on the
other).

    python3 -I scripts/side.py <folder> [scene-theme …]
"""
import os
import re
import sys

from PIL import Image, ImageChops


def main():
    folder = sys.argv[1]
    only = set(sys.argv[2:])
    ref_dir, new_dir, out_dir = (os.path.join(folder, d) for d in ("ref", "new", "side"))
    os.makedirs(out_dir, exist_ok=True)
    for name in sorted(os.listdir(new_dir)):
        if not name.endswith(".png"):
            continue
        key = name[:-4]
        if only and key not in only:
            continue
        ref_path = os.path.join(ref_dir, name)
        if not os.path.exists(ref_path):
            print(f"{key}: no reference")
            continue
        ref = Image.open(ref_path).convert("RGB")
        new = Image.open(os.path.join(new_dir, name)).convert("RGB")
        m = re.match(r"narrow-(\d+)-", key)
        if m:
            new = new.crop((0, 0, int(m.group(1)), new.height))
        h = max(ref.height, new.height)
        seam = 8
        side = Image.new("RGB", (ref.width + seam + new.width, h), (128, 128, 128))
        side.paste(ref, (0, 0))
        side.paste(new, (ref.width + seam, 0))
        side.save(os.path.join(out_dir, name))
        if ref.size == new.size:
            diff = ImageChops.difference(ref, new).convert("L").point(lambda v: 255 if v > 24 else 0)
            share = sum(1 for v in diff.get_flattened_data() if v) / (ref.width * ref.height)
            print(f"{key}: {share * 100:.1f}% of pixels differ")
        else:
            print(f"{key}: sizes {ref.size} vs {new.size}")


if __name__ == "__main__":
    main()
