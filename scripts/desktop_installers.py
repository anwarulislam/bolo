"""Create native installers from the exact files that passed the archive size check."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def windows_installer(stage, output, version):
    # The native MSVC build has no private DLLs. Reject an incomplete installer
    # if a future compiler or WebView2 loader requires shipping another file.
    if {p.name for p in stage.iterdir()} != {"Bolo.exe", "Notices.zip"}:
        raise ValueError("The Windows installer expects the standalone x64 MSVC build")
    compiler = shutil.which("makensis")
    if not compiler and os.name == "nt":
        compiler = Path(os.environ["ProgramFiles(x86)"]) / "NSIS/makensis.exe"
    if not compiler or not Path(compiler).is_file():
        raise SystemExit("Install NSIS 3 to build the Windows installer")
    flag = "/D" if os.name == "nt" else "-D"
    subprocess.run(
        [
            compiler,
            flag + f"BOLO_EXE={stage.resolve() / 'Bolo.exe'}",
            flag + f"NOTICES={stage.resolve() / 'Notices.zip'}",
            flag + f"OUTPUT={output.resolve()}",
            flag + f"VERSION={version}",
            ROOT / "packaging/windows/bolo.nsi",
        ],
        check=True,
    )


def debian_package(stage, output, arch, version):
    host = subprocess.check_output(["dpkg", "--print-architecture"], text=True).strip()
    if arch != host:
        raise SystemExit(f"Build the {arch} package on a {arch} system")
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        root = work / "debian/bolo"
        files = {
            "Bolo": "usr/bin/Bolo",
            "bolo.png": "usr/share/icons/hicolor/128x128/apps/bolo.png",
            "com.anwar.Bolo.desktop": "usr/share/applications/com.anwar.Bolo.desktop",
            "Notices.zip": "usr/share/doc/bolo/Notices.zip",
        }
        for name, dest in files.items():
            path = root / dest
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(stage / name, path)
            path.chmod(0o755 if name == "Bolo" else 0o644)
        maintainer = "Bolo maintainers <anwarulislam@users.noreply.github.com>"
        (work / "debian/control").write_text(
            f"Source: bolo\nMaintainer: {maintainer}\n\nPackage: bolo\nArchitecture: any\n"
            "Description: Desktop dictation into any app\n"
        )
        (root / "DEBIAN").mkdir(mode=0o755)
        deps = subprocess.check_output(
            ["dpkg-shlibdeps", "-O", "-edebian/bolo/usr/bin/Bolo"], cwd=work, text=True
        )
        linked = next(
            line.split("=", 1)[1]
            for line in deps.splitlines()
            if line.startswith("shlibs:Depends=")
        )
        # The tray library is loaded at runtime, and desktop links use xdg-open.
        (root / "DEBIAN/control").write_text(
            f"Package: bolo\nVersion: {version}\nArchitecture: {arch}\n"
            f"Maintainer: {maintainer}\nSection: utils\nPriority: optional\n"
            f"Depends: {linked}, libayatana-appindicator3-1, xdg-utils\n"
            "Description: Desktop dictation with local speech models or ChatGPT\n"
        )
        (root / "DEBIAN/control").chmod(0o644)
        root.chmod(0o755)
        for folder in root.rglob("*"):
            if folder.is_dir():
                folder.chmod(0o755)
        subprocess.run(
            ["dpkg-deb", "--root-owner-group", "--build", root, output], check=True
        )
