#!/usr/bin/env python3
"""Compile the release executable, with a standard library built for size.

Speech recognition would take the app past its 3 MB limit with the standard library that comes
with Rust. Building the library again for size makes room for it. Cargo still calls this unstable,
so RUSTC_BOOTSTRAP unlocks it on the stable toolchain that rust-toolchain.toml pins.
"""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def rustup(*args):
    return subprocess.check_output(["rustup", *args], cwd=ROOT, text=True).strip()


def build(target, *extra):
    """Build Bolo for a target triple and return the executable's path."""
    if not shutil.which("rustup"):
        sys.exit("Release builds need rustup. Install it from https://rustup.rs")
    # Another Rust installation, such as Homebrew's, can be first on PATH. `rustup run` also lets
    # the compiler's tools find their libraries. Without that, symbols stay in the executable.
    rustc = rustup("which", "rustc")
    toolchain = rustup("show", "active-toolchain").split()[0]
    sysroot = subprocess.check_output([rustc, "--print", "sysroot"], text=True).strip()
    if not (Path(sysroot) / "lib/rustlib/src/rust/library/Cargo.lock").is_file():
        sys.exit("The Rust source is missing. Run: rustup component add rust-src")
    cmd = [
        "rustup",
        "run",
        toolchain,
        "cargo",
        "build",
        "--release",
        "--locked",
        "--bin",
        "Bolo",
        "--target",
        target,
        "-Zbuild-std=std,panic_abort",
        "-Zbuild-std-features=optimize_for_size",
        "--message-format=json-render-diagnostics",
        *extra,
    ]
    if target.startswith("x86_64"):
        # The kernels for older and newer CPUs take more room here than on ARM.
        cmd += ["--config", 'profile.release.package.tinyasr.opt-level="s"']
    # Crash messages keep their text without the source line, which saves more than 100 KB.
    flags = f"{os.environ.get('RUSTFLAGS', '')} -Zlocation-detail=none".strip()
    env = {
        **os.environ,
        "RUSTC_BOOTSTRAP": "1",
        "RUSTC": rustc,
        "RUSTFLAGS": flags,
    }
    result = subprocess.run(
        cmd, check=True, cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True
    )
    messages = [json.loads(line) for line in result.stdout.splitlines()]
    return next(
        Path(m["executable"])
        for m in reversed(messages)
        if m.get("executable") and m["target"]["name"] == "Bolo"
    )


def host():
    info = subprocess.check_output([rustup("which", "rustc"), "-vV"], text=True)
    return next(s[6:] for s in info.splitlines() if s.startswith("host: "))


if __name__ == "__main__":
    print(build(sys.argv[1] if len(sys.argv) > 1 else host()))
