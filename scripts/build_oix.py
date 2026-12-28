#!/usr/bin/env python3
"""
Package the compiled Rust library + Vite frontend dist/ + pre-generated SQLite3 seed DB
into a platform-specific .oix extension archive for obox.
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

TARGET_MAP = {
    "win32-x64": ("x86_64-pc-windows-msvc", "index.dll", "index.dll"),
    "win32-arm64": ("aarch64-pc-windows-msvc", "index.dll", "index.dll"),
    "linux-x64": ("x86_64-unknown-linux-gnu", "libindex.so", "index.so"),
    "linux-arm64": ("aarch64-unknown-linux-gnu", "libindex.so", "index.so"),
}


def main() -> None:
    parser = argparse.ArgumentParser(description="Build word-memory .oix package")
    parser.add_argument("--target", required=True, choices=sorted(TARGET_MAP.keys()))
    parser.add_argument("--rust-target", default="")
    args = parser.parse_args()

    dist_dir = ROOT / "dist"
    if not (dist_dir / "index.html").is_file():
        raise FileNotFoundError(
            "Compiled frontend dist/index.html not found. Run `npm run build` inside frontend/ first."
        )

    seed_db = ROOT / "assets" / "vocab_seed.db"
    if not seed_db.is_file():
        subprocess.run(
            [sys.executable, str(ROOT / "scripts" / "generate_seed_db.py")],
            cwd=ROOT,
            check=True,
        )
    if not seed_db.is_file():
        raise FileNotFoundError(f"Pre-generated SQLite3 database not found: {seed_db}")

    default_rust_target, built_name, out_name = TARGET_MAP[args.target]
    rust_target = args.rust_target or default_rust_target

    subprocess.run(
        ["cargo", "build", "--release", "--target", rust_target],
        cwd=ROOT,
        check=True,
    )

    built_path = ROOT / "target" / rust_target / "release" / built_name
    if not built_path.is_file():
        raise FileNotFoundError(f"Compiled Rust extension not found: {built_path}")

    staged_bin = ROOT / out_name
    shutil.copy2(built_path, staged_bin)

    manifest = json.loads((ROOT / "manifest.json").read_text(encoding="utf-8"))
    manifest["target"] = args.target
    manifest["main"] = out_name
    manifest_bytes = (json.dumps(manifest, indent=2, ensure_ascii=False) + "\n").encode("utf-8")

    out_dir = ROOT / "dist-oix"
    out_dir.mkdir(parents=True, exist_ok=True)
    out_file = out_dir / f"{manifest['id']}-{manifest['version']}-{args.target}.oix"

    with zipfile.ZipFile(out_file, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        zf.writestr("manifest.json", manifest_bytes)
        zf.write(staged_bin, out_name)
        zf.write(seed_db, "assets/vocab_seed.db")
        for csv_name in ("NGSL_1.2.csv", "TSL_1.2.csv", "TOEIC_990.csv"):
            raw_csv = ROOT / "assets" / csv_name
            if raw_csv.is_file():
                zf.write(raw_csv, f"assets/{csv_name}")
        for rel in ("i18n/zh-CN.json", "i18n/en-US.json", "README.md"):
            p = ROOT / rel
            if p.is_file():
                zf.write(p, rel)
        for asset in sorted(dist_dir.rglob("*")):
            if asset.is_file():
                arcname = asset.relative_to(ROOT).as_posix()
                zf.write(asset, arcname)

    staged_bin.unlink(missing_ok=True)
    print(f"Packed {out_file.name} ({out_file.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
