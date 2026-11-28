#!/usr/bin/env python3
"""Build a Windows or Linux release and archive its executable, assets and notices."""

import argparse
from collections import defaultdict
import io
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BUDGET = 3_000_000


def build(target, explicit_target):
    cmd = [
        "cargo",
        "build",
        "--release",
        "--locked",
        "--bin",
        "Bolo",
        "--message-format=json-render-diagnostics",
    ]
    if explicit_target:
        cmd.extend(["--target", target])
    result = subprocess.run(cmd, check=True, stdout=subprocess.PIPE, text=True)
    messages = [json.loads(line) for line in result.stdout.splitlines()]
    executable = next(
        Path(m["executable"])
        for m in reversed(messages)
        if m.get("executable") and m["target"]["name"] == "Bolo"
    )
    return executable


def imports(pe):
    """Read the PE import table to include the DLLs this specific build loads."""
    data = pe.read_bytes()
    (nt,) = struct.unpack_from("<I", data, 60)
    if data[nt : nt + 4] != b"PE\0\0":
        raise ValueError(f"Invalid PE file: {pe}")
    (sections,) = struct.unpack_from("<H", data, nt + 6)
    (optional_size,) = struct.unpack_from("<H", data, nt + 20)
    optional = nt + 24
    (magic,) = struct.unpack_from("<H", data, optional)
    (table,) = struct.unpack_from(
        "<I", data, optional + (120 if magic == 0x20B else 104)
    )
    maps = [
        struct.unpack_from("<4I", data, optional + optional_size + 40 * i + 8)
        for i in range(sections)
    ]

    def offset(rva):
        for virtual_size, address, raw_size, raw in maps:
            if address <= rva < address + max(virtual_size, raw_size):
                return raw + rva - address
        raise ValueError(f"Invalid PE section in {pe}")

    if table:
        entry = offset(table)
        while any(data[entry : entry + 20]):
            (name,) = struct.unpack_from("<I", data, entry + 12)
            pos = offset(name)
            yield data[pos : data.index(0, pos)].decode("ascii")
            entry += 20


def notices(target, extra):
    metadata = json.loads(
        subprocess.check_output(
            [
                "cargo",
                "metadata",
                "--locked",
                "--format-version",
                "1",
                "--filter-platform",
                target,
            ]
        )
    )
    texts = defaultdict(set)
    packages = []
    for p in metadata["packages"]:
        folder = Path(p["manifest_path"]).parent
        packages.append(
            f"{p['name']} {p['version']} — {p['license'] or p['license_file']}"
        )
        files = {
            f
            for pattern in ("LICENSE*", "LICENCE*", "COPYING*", "NOTICE*")
            for f in folder.glob(pattern)
            if f.is_file()
        }
        if "windows" in target:
            native_notice = {
                "curl-sys": "curl/COPYING",
                "libz-sys": "src/zlib/LICENSE",
            }.get(p["name"])
            if native_notice:
                files.add(folder / native_notice)
        if p["license_file"]:
            files.add(folder / p["license_file"])
        for f in sorted(files):
            texts[f.read_bytes()].add(p["name"])
    out = io.BytesIO()
    with zipfile.ZipFile(
        out, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9
    ) as z:
        z.writestr("Packages.txt", "\n".join(sorted(packages)) + "\n")
        for i, (text, names) in enumerate(texts.items(), start=1):
            z.writestr(
                f"Licenses/{i:03}.txt",
                (", ".join(sorted(names)) + "\n\n").encode() + text,
            )
        for f in [ROOT / "LICENSE", *extra]:
            z.write(f, f.name)
    return out.getvalue()


def windows_files(binary, directories, destination):
    runtime = {
        "webview2loader.dll",
        "libunwind.dll",
        "libgcc_s_seh-1.dll",
        "libstdc++-6.dll",
        "libwinpthread-1.dll",
    }
    header = binary.read_bytes()
    (nt,) = struct.unpack_from("<I", header, 60)
    (machine,) = struct.unpack_from("<H", header, nt + 4)
    arch = {0x8664: "x64", 0xAA64: "arm64", 0x14C: "x86"}[machine]
    loader_dirs = sorted(binary.parent.glob(f"build/webview2-com-sys-*/out/{arch}"))
    sources = loader_dirs + directories + [Path(p) for p in os.get_exec_path()]
    pending, seen = [binary], set()
    while pending:
        for name in imports(pending.pop()):
            if name.lower() in seen or name.lower() not in runtime:
                continue
            seen.add(name.lower())
            source = next((p / name for p in sources if (p / name).is_file()), None)
            if source is None:
                raise SystemExit(f"Pass --runtime-dir for the required {name}")
            shutil.copyfile(source, destination / name)
            pending.append(source)
    return seen


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", help="Rust target triple (defaults to the host)")
    parser.add_argument("--runtime-dir", type=Path, action="append", default=[])
    parser.add_argument(
        "--installer",
        action="store_true",
        help="Also create a Windows setup EXE or Debian package",
    )
    args = parser.parse_args()
    os.chdir(ROOT)
    info = subprocess.check_output(["rustc", "-vV"], text=True)
    target = args.target or next(
        s[6:] for s in info.splitlines() if s.startswith("host: ")
    )
    win = "windows" in target
    if not win and "linux" not in target:
        parser.error("Use scripts/build.sh for macOS")
    if args.installer and win and target != "x86_64-pc-windows-msvc":
        parser.error("Build the setup EXE with the x86_64-pc-windows-msvc target")
    binary = build(target, args.target is not None)
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    name = f"Bolo-{'windows' if win else 'linux'}-{target.split('-')[0]}"
    with tempfile.TemporaryDirectory(dir=dist) as tmp:
        stage = Path(tmp) / "Bolo"
        stage.mkdir()
        shutil.copy2(binary, stage / binary.name)
        extra = []
        if win:
            windows_files(binary, args.runtime_dir, stage)
            extra.extend(
                ROOT / "packaging" / f
                for f in ("WebView2-LICENSE.txt", "WebView2-NOTICE.txt")
            )
            for directory in args.runtime_dir:
                license_file = directory.parent.parent / "LICENSE.TXT"
                if license_file.is_file():
                    extra.append(license_file)
        else:
            for f in ("com.anwar.Bolo.desktop", "bolo.png"):
                shutil.copy2(ROOT / "packaging" / f, stage / f)
        (stage / "Notices.zip").write_bytes(notices(target, extra))
        size = sum(f.stat().st_size for f in stage.iterdir())
        if size > BUDGET:
            raise SystemExit(f"Package contents exceed the 3 MB budget: {size:,} bytes")
        if win:
            archive = Path(tmp) / (name + ".zip")
            with zipfile.ZipFile(
                archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9
            ) as z:
                for f in sorted(stage.iterdir()):
                    z.write(f, "Bolo/" + f.name)
        else:
            archive = Path(tmp) / (name + ".tar.gz")
            with tarfile.open(archive, "w:gz", compresslevel=9) as tar:
                tar.add(stage, arcname="Bolo")
        if args.installer:
            from desktop_installers import debian_package, windows_installer

            version = (ROOT / "VERSION").read_text().strip()
            if win:
                installer = Path(tmp) / "Bolo-Setup-x86_64.exe"
                windows_installer(stage, installer, version)
            else:
                arch = {"aarch64": "arm64", "x86_64": "amd64"}[target.split("-")[0]]
                if os.environ.get("GITHUB_REF") == "refs/heads/beta":
                    version += "~beta." + str(int(os.environ["GITHUB_RUN_NUMBER"]))
                installer = Path(tmp) / f"Bolo-linux-{arch}.deb"
                debian_package(stage, installer, arch, version)
            if installer.stat().st_size > BUDGET:
                raise SystemExit(f"{installer.name} exceeds the 3 MB download budget")
            installer.replace(dist / installer.name)
        dest = dist / archive.name
        archive.replace(dest)
        print(
            f"{dest.name}: {size:,} bytes unpacked, {dest.stat().st_size:,} bytes archived"
        )


if __name__ == "__main__":
    main()
