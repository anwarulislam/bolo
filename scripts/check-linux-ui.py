"""Exercise the packaged GTK/WebKit UI inside a private X11 and D-Bus session."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import pyatspi
from gi.repository import GLib


def descendants(node):
    if node is None:
        return
    yield node
    for child in node:
        yield from descendants(child)


def find(label, button=False):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        # WebKit replaces accessible nodes when a recording state changes.
        try:
            for app in pyatspi.Registry.getDesktop(0):
                if app.name not in ("Bolo", "bolo"):
                    continue
                for node in descendants(app):
                    text = node.name or ""
                    if not button and "Text" in node.get_interfaces():
                        text += " " + node.queryText().getText(0, -1)
                    if label not in text:
                        continue
                    if not button or node.getRoleName() in (
                        "button",
                        "push button",
                        "combo box",
                        "toggle button",
                    ):
                        return node
        except GLib.Error:
            pass
        time.sleep(0.1)
    current = [
        (n.getRoleName(), n.name)
        for app in pyatspi.Registry.getDesktop(0)
        if app.name in ("Bolo", "bolo")
        for n in descendants(app)
        if n.name
    ]
    raise AssertionError(f"Could not find {label!r} in Bolo: {current}")


def click(label):
    assert find(label, button=True).queryAction().doAction(0)


def main():
    executable = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as home:
        env = {
            **os.environ,
            "XDG_DATA_HOME": home,
            "CODEX_HOME": str(Path(home) / "codex"),
        }
        process = subprocess.Popen([executable, "--show-settings"], env=env)
        try:
            for page, content in [
                ("Home", "How dictation works"),
                ("History", "No transcripts yet"),
                ("Models", "Transcribe with"),
                ("Appearance", "Theme"),
                ("Preferences", "Open at login"),
                ("Privacy", "Recordings Temporary files on this computer."),
                ("Shortcut", "Test shortcut"),
            ]:
                click(page)
                find(content)
            click("Test")
            find("Microphone off")
            # Send the physical right Super key on the Xvfb US keyboard.
            # xdotool expands the Super_R keysym to both left and right Super.
            double_right = (
                "xdotool keydown 134 sleep .09 keyup 134 sleep .09 "
                "keydown 134 sleep .09 keyup 134"
            ).split()
            subprocess.run(double_right, check=True)
            find("Shortcut received")
            click("Done")
            click("Remove hotkey")
            click("Add hotkey")
            find("Press your keys")
            subprocess.run(["xdotool", "key", "Escape"], check=True)
            click("Add hotkey")
            find("Press your keys")
            subprocess.run(["xdotool", "key", "ctrl+alt+k"], check=True)
            find("Record new hotkey, currently Ctrl+Alt+K", button=True)
            click("Test")
            find("Microphone off")
            subprocess.run(["xdotool", "key", "ctrl+alt+k"], check=True)
            find("Shortcut received")
            click("Done")
            click("Record new hotkey, currently Ctrl+Alt+K")
            find("Press your keys")
            modifier_chord = (
                "xdotool keydown Control_L sleep .1 keydown Alt_L sleep .1 "
                "keydown Super_L sleep .1 keyup Super_L sleep .1 "
                "keyup Alt_L sleep .1 keyup Control_L"
            ).split()
            subprocess.run(modifier_chord, check=True)
            find("Record new hotkey, currently Ctrl+Alt+Super", button=True)
            click("Test")
            find("Microphone off")
            subprocess.run(modifier_chord, check=True)
            find("Shortcut received")
            click("Done")
            click("Record new hotkey, currently Ctrl+Alt+Super")
            find("Press your keys")
            subprocess.run(double_right, check=True)
            find("Record new hotkey, currently Double Right Super", button=True)
            click("Test")
            find("Microphone off")
            subprocess.run(double_right, check=True)
            find("Shortcut received")
            subprocess.run(
                [executable, "--show-onboarding"], env=env, check=True, timeout=8
            )
            find("Dictate into any app")
            for step, heading in [
                ("Step 2 of 5, Access", "Enable your microphone"),
                ("Step 3 of 5, Shortcut", "Choose your shortcut"),
                ("Step 4 of 5, Try it", "Say a few words"),
                ("Step 5 of 5, Ready", "Almost ready"),
            ]:
                click(step)
                find(heading)
            click("Back")
            find("Say a few words")
        finally:
            process.terminate()
            process.wait(timeout=10)


if __name__ == "__main__":
    main()
