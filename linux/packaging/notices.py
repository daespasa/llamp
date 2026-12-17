#!/usr/bin/env python3
"""Collect bundled component notices at package time. No runtime Python required."""

from collections import defaultdict
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
DESKTOP = ROOT / "experiments" / "rust-terminal"
LICENSE_NAMES = ("license", "licence", "copyright", "copying", "unlicense", "notice")


def dependencies(manifest, target, options):
    command = [
        "cargo",
        "metadata",
        "--locked",
        "--format-version",
        "1",
        "--filter-platform",
        target,
        "--manifest-path",
        str(manifest),
        *options,
    ]
    metadata = json.loads(subprocess.check_output(command))
    packages = {p["id"]: p for p in metadata["packages"]}
    resolved = metadata["resolve"]
    graph = {node["id"]: node for node in resolved["nodes"]}
    queue = [resolved["root"]]
    seen = set()
    while queue:
        key = queue.pop()
        if key in seen:
            continue
        seen.add(key)
        for dep in graph[key]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                queue.append(dep["pkg"])
        pkg = packages[key]
        if pkg["source"] is not None:
            yield pkg


def texts(pkg):
    base = Path(pkg["manifest_path"]).parent
    files = {f for f in base.iterdir() if f.name.lower().startswith(LICENSE_NAMES)}
    if pkg["license_file"]:
        files.add(base / pkg["license_file"])
    for path in sorted(files):
        for file in sorted(path.rglob("*")) if path.is_dir() else [path]:
            if file.is_file() and file.resolve().is_relative_to(base):
                yield file.read_text(encoding="utf-8").strip()


def main():
    rust = subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
    target = next(line.split()[1] for line in rust if line.startswith("host:"))
    groups = defaultdict(set)
    found = set()
    for path, opts in (
        (DESKTOP, ["--no-default-features", "--features", "packaged,media"]),
        (DESKTOP / "browser", []),
        (DESKTOP / "fonts", []),
    ):
        for pkg in dependencies(path / "Cargo.toml", target, opts):
            if pkg["id"] in found:
                continue
            found.add(pkg["id"])
            label = f"{pkg['name']} {pkg['version']} ({pkg['license'] or 'see notice'})"
            notices = list(filter(None, texts(pkg)))
            if not notices:
                raise RuntimeError(f"No notice for {label}")
            for text in notices:
                groups[text].add(label)
    print("Llamp · https://github.com/daespasa/llamp")
    print("Third-party component notices / Avisos de componentes de terceros")
    for title, path in (
        ("Inter", "fonts/inter-OFL.txt"),
        ("JetBrains Mono", "fonts/jetbrainsmono-OFL.txt"),
        ("Lucide", "icons/LICENSE"),
        ("LobeHub", "icons/LICENSE-lobehub"),
    ):
        groups[(ROOT / "public/assets" / path).read_text().strip()].add(title)
    for notice, libraries in sorted(
        groups.items(), key=lambda item: (min(item[1]), item[0])
    ):
        print("\n" + "=" * 70)
        for name in sorted(libraries):
            print(name)
        print("\n" + notice)


if __name__ == "__main__":
    main()
