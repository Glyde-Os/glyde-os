#!/usr/bin/env bash
# AXEL's voice, on this machine only (no root, nothing leaves the PC when he speaks or listens):
#   piper (speech, rhasspy/piper release) + the voice "alan" (en_GB, piper-voices)  -> AXEL speaks
#   a whisper model (ggml base, many languages) for whisper-cli (pacman: whisper-cpp) -> AXEL listens
#   --kokoro: also the Kokoro voice "Fenrir" (much more natural; ~120 MB, a Python venv; it stays
#   loaded in the background while used, see axel-say.py). Glyde uses it instead of piper when present.
# Everything goes to ~/.local/share/glyde/voice. Run again to repair; --remove takes it away.
set -euo pipefail
D="${XDG_DATA_HOME:-$HOME/.local/share}/glyde/voice"
[ "${1:-}" = --remove ] && { rm -rf "$D"; echo "AXEL's voice removed."; exit 0; }
PIPER=https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_linux_x86_64.tar.gz
VOICE=https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/en/en_GB/alan/medium
WHISPER=https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin
mkdir -p "$D"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
get() { curl -fL --retry 3 --progress-bar -o "$2" "$1"; }
if [ ! -x "$D/piper/piper" ]; then
  echo "piper (speech)…"; get "$PIPER" "$T/piper.tgz"; tar -xzf "$T/piper.tgz" -C "$D"
fi
if [ ! -s "$D/axel.onnx" ]; then
  echo "AXEL's voice…"
  get "$VOICE/en_GB-alan-medium.onnx" "$T/v.onnx"; get "$VOICE/en_GB-alan-medium.onnx.json" "$T/v.json"
  get "$VOICE/MODEL_CARD" "$D/axel.MODEL_CARD" || true
  mv "$T/v.json" "$D/axel.onnx.json"; mv "$T/v.onnx" "$D/axel.onnx"
fi
if [ ! -s "$D/whisper.bin" ]; then
  echo "listening (whisper)…"; get "$WHISPER" "$T/w.bin"; mv "$T/w.bin" "$D/whisper.bin"
fi
if [ "${1:-}" = --kokoro ]; then
  K="$D/kokoro"; KR=https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0
  mkdir -p "$K"
  [ -s "$K/kokoro.onnx" ] || { echo "Kokoro voice…"; get "$KR/kokoro-v1.0.int8.onnx" "$T/k.onnx"; mv "$T/k.onnx" "$K/kokoro.onnx"; }
  [ -s "$K/voices.bin" ] || { get "$KR/voices-v1.0.bin" "$T/v.bin"; mv "$T/v.bin" "$K/voices.bin"; }
  [ -x "$K/venv/bin/python" ] || python3 -m venv "$K/venv"
  "$K/venv/bin/pip" install -q kokoro-onnx
  install -m755 "$(dirname "$0")/axel-say.py" "$K/axel-say.py"
fi
command -v whisper-cli >/dev/null || echo "note: AXEL listens with whisper-cli: sudo pacman -S whisper-cpp" >&2
echo "AXEL's voice is ready in $D"
