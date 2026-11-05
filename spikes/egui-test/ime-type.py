#!/usr/bin/env python3
"""Types Korean and Japanese into `egui-test --ime` through IBus, as a keyboard would.

It makes a virtual keyboard (/dev/uinput), and before every key checks the test window
still has the focus (the window writes $IME_STATUS each frame); it stops if not, so no
key lands in another window. Prints each check's result.

    IME_STATUS=/tmp/ime-status ./target/release/egui-test --ime &
    ./ime-type.py /tmp/ime-status
"""
import fcntl
import json
import os
import struct
import subprocess
import sys
import time

STATUS = sys.argv[1]
EV_SYN, EV_KEY = 0, 1
SWITCH_KEYS = {"Super_R": "SUPER_R", "Hangul": "HANGEUL"}


def switch_key():
    out = subprocess.run(["gsettings", "get", "org.freedesktop.ibus.engine.hangul", "switch-keys"],
                         capture_output=True, text=True).stdout.strip().strip("'")
    for name in out.split(","):
        if name in SWITCH_KEYS:
            return SWITCH_KEYS[name]
    raise SystemExit(f"no switch key this script can press in {out!r}")


SWITCH = switch_key()
KEYS = {c: k for c, k in zip("qwertyuiop", range(16, 26))}
KEYS.update({c: k for c, k in zip("asdfghjkl", range(30, 39))})
KEYS.update({c: k for c, k in zip("zxcvbnm", range(44, 51))})
KEYS.update({" ": 57, "BACKSPACE": 14, "TAB": 15, "ENTER": 28, "HANGEUL": 122, "SUPER_R": 126, "DELETE": 111, "CTRL": 29})


def status():
    for _ in range(20):
        try:
            with open(STATUS) as f:
                return json.load(f)
        except (OSError, ValueError):
            time.sleep(0.02)
    raise SystemExit("no status from the window")


class Keyboard:
    def __init__(self):
        self.fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
        fcntl.ioctl(self.fd, 0x40045564, EV_KEY)  # UI_SET_EVBIT
        for code in set(KEYS.values()):
            fcntl.ioctl(self.fd, 0x40045565, code)  # UI_SET_KEYBIT
        setup = struct.pack("HHHH80sI", 0x03, 0x1234, 0x5678, 1, b"ime-check keyboard", 0)
        fcntl.ioctl(self.fd, 0x405C5503, setup)  # UI_DEV_SETUP
        fcntl.ioctl(self.fd, 0x5501)  # UI_DEV_CREATE
        time.sleep(1.0)  # let the compositor pick the new keyboard up

    def emit(self, kind, code, value):
        os.write(self.fd, struct.pack("llHHi", 0, 0, kind, code, value))

    def press(self, name, hold=None):
        st = status()
        if not st["window"]:
            raise SystemExit("stopped: the test window lost the focus")
        if hold:
            self.emit(EV_KEY, KEYS[hold], 1)
        self.emit(EV_KEY, KEYS[name], 1)
        self.emit(EV_SYN, 0, 0)
        self.emit(EV_KEY, KEYS[name], 0)
        if hold:
            self.emit(EV_KEY, KEYS[hold], 0)
        self.emit(EV_SYN, 0, 0)
        time.sleep(0.06)

    def type(self, text):
        for c in text:
            self.press(c)

    def close(self):
        fcntl.ioctl(self.fd, 0x5502)  # UI_DEV_DESTROY
        os.close(self.fd)


def check(name, got, want):
    print(f"{'PASS' if got == want else 'FAIL'}  {name}: got {got!r}, want {want!r}")
    return got == want


def main():
    deadline = time.time() + 10
    while not (status()["window"] and status()["field"] == "line"):
        if time.time() > deadline:
            raise SystemExit(f"the test window never had the focus: {status()}")
        time.sleep(0.1)
    kb = Keyboard()
    ok = True
    try:
        # Latin first, to know where the Hangul toggle leaves us.
        kb.type("a")
        latin = status()["line"] == "a"
        kb.press("BACKSPACE")
        if latin:
            # ibus-hangul's switch key here (gsettings: org.freedesktop.ibus.engine.hangul switch-keys).
            kb.press(SWITCH)
        # 1. 안녕하세요 음악 (two-set keyboard)
        kb.type("dkssudgktpdy dmadkr ")
        ok &= check("Korean words", status()["line"], "안녕하세요 음악 ")
        # 2. Backspace mid-syllable removes one jamo: 안 → 아, then commit.
        kb.type("dks")
        kb.press("BACKSPACE")
        kb.type(" ")
        ok &= check("Backspace in a syllable", status()["line"], "안녕하세요 음악 아 ")
        # 5. Leaving the field mid-syllable keeps the syllable once.
        kb.type("gks")
        kb.press("TAB")
        time.sleep(0.2)
        st = status()
        ok &= check("Syllable kept on leaving", st["line"], "안녕하세요 음악 아 한")
        ok &= check("Focus moved to the lyrics box", st["field"], "text")
        # 4. Select all and delete, in the lyrics box.
        kb.type("gks")
        kb.type(" ")
        kb.press("a", hold="CTRL")
        kb.press("DELETE")
        ok &= check("Ctrl+A, Delete", status()["text"], "")
        # 3. Japanese: おんがく → 音楽 with Mozc.
        subprocess.run(["ibus", "engine", "mozc-on"])
        time.sleep(0.5)
        engine = subprocess.run(["ibus", "engine"], capture_output=True, text=True).stdout.strip()
        print(f"engine now: {engine}")
        kb.type("onngaku ")
        kb.press("ENTER")
        time.sleep(0.2)
        ok &= check("Japanese conversion", status()["text"], "音楽")
    finally:
        subprocess.run(["ibus", "engine", "hangul"])
        kb.close()
    print("ALL PASS" if ok else "SOME FAILED")


main()
