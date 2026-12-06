#!/usr/bin/env python3
"""AXEL's Kokoro voice (tools/voice-setup.sh puts it in ~/.local/share/glyde/voice/kokoro).

    axel-say.py           text on stdin (one line) -> raw 16-bit mono 24 kHz speech on stdout
    axel-say.py --warm    load the voice in the background now, so the next answer comes quickly
    axel-say.py --serve   (the background part: keeps the voice loaded, gone after 20 quiet minutes)

Kokoro is too slow on a laptop's processor to start fresh for every answer, so the model stays
loaded in a small background process, and the speech comes a sentence at a time: AXEL starts
talking as soon as the first sentence is ready. Nothing leaves this machine.
"""
import os
import re
import socket
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
SOCK = os.path.join(os.environ.get("XDG_RUNTIME_DIR", "/tmp"), "glyde-voice.sock")
VOICE = os.environ.get("AXEL_VOICE", "am_fenrir")
LANG = "en-gb" if VOICE.startswith("b") else "en-us"
SPEED = float(os.environ.get("AXEL_SPEED", "1.0"))
IDLE = 20 * 60


def pieces(text):
    """Sentences; a long one is cut at a comma, so the first sound comes sooner."""
    out = []
    for s in re.split(r"(?<=[.!?…])\s+", " ".join(text.split())):
        while len(s) > 140 and ", " in s[40:]:
            cut = s.index(", ", 40) + 1
            out.append(s[:cut])
            s = s[cut:].strip()
        if s:
            out.append(s)
    return out


def serve():
    import numpy as np
    import onnxruntime as ort
    from kokoro_onnx import Kokoro

    so = ort.SessionOptions()
    # (the physical cores: more threads only get in each other's way)
    so.intra_op_num_threads = max(1, (os.cpu_count() or 2) // 2)
    sess = ort.InferenceSession(os.path.join(HERE, "kokoro.onnx"), so, providers=["CPUExecutionProvider"])
    k = Kokoro.from_session(sess, os.path.join(HERE, "voices.bin"))
    k.create("Ready.", voice=VOICE, lang=LANG)  # the first one is always slow

    # (another one started at the same moment: it serves)
    probe = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        probe.connect(SOCK)
        probe.close()
        return
    except OSError:
        probe.close()
    try:
        os.unlink(SOCK)
    except FileNotFoundError:
        pass
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(SOCK)
    os.chmod(SOCK, 0o600)
    srv.listen(4)
    srv.settimeout(IDLE)
    while True:
        try:
            c, _ = srv.accept()
        except socket.timeout:
            break
        with c:
            data = b""
            while not data.endswith(b"\n"):
                got = c.recv(4096)
                if not got:
                    break
                data += got
            text = data.decode("utf-8", "replace").strip()
            if not text:
                continue  # --warm only asked it to be here
            try:
                for p in pieces(text):
                    s, _ = k.create(p, voice=VOICE, speed=SPEED, lang=LANG)
                    c.sendall((np.clip(s, -1.0, 1.0) * 32767).astype("<i2").tobytes())
            except (BrokenPipeError, ConnectionResetError):
                pass  # hushed: stop making the rest
            except Exception as e:  # one odd sentence mustn't end the voice
                print(f"axel-say: {e}", file=sys.stderr, flush=True)
    srv.close()
    os.unlink(SOCK)


def connect(wait):
    """To the background part, starting it when it isn't there."""
    started = False
    until = time.time() + wait
    while True:
        c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        try:
            c.connect(SOCK)
            return c
        except OSError:
            c.close()
        if not started:
            log = open(os.path.join(os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache")), "glyde-voice.log"), "a")
            subprocess.Popen([sys.executable, "-I", os.path.abspath(__file__), "--serve"],
                             stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
            started = True
        if time.time() > until:
            return None
        time.sleep(0.2)


def main():
    if "--serve" in sys.argv:
        return serve()
    if "--warm" in sys.argv:
        c = connect(0.5)
        if c:
            c.sendall(b"\n")
            c.close()
        return
    text = sys.stdin.readline().strip()
    c = connect(30)
    if not c or not text:
        return
    c.sendall(text.encode() + b"\n")
    out = sys.stdout.buffer
    try:
        while True:
            got = c.recv(8192)
            if not got:
                break
            out.write(got)
            out.flush()
    except BrokenPipeError:
        pass


if __name__ == "__main__":
    main()
