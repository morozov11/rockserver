"""Creates deterministic executable fake ffmpeg scripts for offline tests."""

import os
from pathlib import Path

FAKE_MP3_FRAME = b"\xff\xfb\x90\x00" + b"\x00" * (417 - 4)
FAKE_MP3_SAMPLE_RATE = 44100
FAKE_MP3_SAMPLES_PER_FRAME = 1152

EXPECTED_TRANSCODE_ARGS = [
    "-hide_banner", "-loglevel", "error", "-nostdin", "-y",
    "-i", "pipe:0", "-map_metadata", "-1", "-vn", "-ac", "2", "-ar", "44100",
    "-c:a", "libmp3lame", "-b:a", "192k", "-write_xing", "0",
    "-id3v2_version", "0", "-write_id3v1", "0", "-f", "mp3", "pipe:1",
]
EXPECTED_PROBE_ARGS = [
    "-hide_banner", "-loglevel", "error", "-nostdin", "-y",
    "-f", "s16le", "-ar", "44100", "-ac", "2", "-i", "pipe:0",
    "-map_metadata", "-1", "-vn", "-ac", "2", "-ar", "44100",
    "-c:a", "libmp3lame", "-b:a", "192k", "-write_xing", "0",
    "-id3v2_version", "0", "-write_id3v1", "0", "-f", "mp3", "pipe:1",
]

SCRIPT_TEMPLATE = '''#!/usr/bin/env python3
import os
import sys
import time

MODE = {mode!r}
FRAMES = {frames!r}
PROBE_FRAMES = {probe_frames!r}
FRAME = b"\\xff\\xfb\\x90\\x00" + b"\\x00" * (417 - 4)
EXPECTED_TRANSCODE = {transcode_args!r}
EXPECTED_PROBE = {probe_args!r}
BASE = os.path.dirname(os.path.abspath(__file__))

def main():
    args = sys.argv[1:]
    if args == ["-hide_banner", "-version"]:
        if MODE == "probe_hang":
            time.sleep(30)
        if MODE == "probe_flood":
            while True:
                try:
                    sys.stdout.buffer.write(b"x" * 65536)
                    sys.stdout.buffer.flush()
                except (BrokenPipeError, OSError):
                    return 0
        sys.stdout.write("ffmpeg version 8.1.2-fake Copyright test\\nconfiguration: fake\\n")
        return 0
    if args == ["-hide_banner", "-encoders"]:
        sys.stdout.write("Encoders:\\n")
        if MODE != "probe_no_encoder":
            sys.stdout.write(" A....D libmp3lame          MP3 (MPEG audio layer 3)\\n")
        return 0
    if args == ["-hide_banner", "-decoders"]:
        sys.stdout.write("Decoders:\\n V....D vorbis              Vorbis\\n")
        if MODE != "probe_no_decoder":
            sys.stdout.write(" A....D opus                Opus\\n")
        return 0
    if args == EXPECTED_PROBE:
        sys.stdin.buffer.read()
        if MODE == "probe_bad_self_test":
            sys.stdout.buffer.write(b"not an mp3 frame")
        else:
            sys.stdout.buffer.write(FRAME * PROBE_FRAMES)
        sys.stdout.buffer.flush()
        return 0
    if args == EXPECTED_TRANSCODE:
        with open(os.path.join(BASE, "transcode.pid"), "a", encoding="utf-8") as pid_file:
            pid_file.write(str(os.getpid()) + "\\n")
        if MODE == "transcode_exit_early":
            return 4
        if MODE == "transcode_no_read":
            time.sleep(30)
            return 0
        if MODE == "transcode_fail":
            sys.stdin.buffer.read()
            sys.stderr.write("secret stderr content should never be logged")
            return 3
        if MODE == "transcode_garbage":
            sys.stdin.buffer.read()
            sys.stdout.buffer.write(b"garbage output")
            sys.stdout.buffer.flush()
            return 0
        if MODE == "transcode_no_output":
            sys.stdin.buffer.read()
            return 0
        if MODE == "transcode_hang":
            time.sleep(30)
            return 0
        data = sys.stdin.buffer.read()
        with open(os.path.join(BASE, "last_input.bin"), "wb") as input_file:
            input_file.write(data)
        sys.stdout.buffer.write(FRAME * FRAMES)
        sys.stdout.buffer.flush()
        return 0
    sys.stderr.write("unexpected ffmpeg argv\\n")
    return 2

if __name__ == "__main__":
    sys.exit(main())
'''


def write_fake_ffmpeg(directory, mode="ok", frames=4, probe_frames=2, name="fake-ffmpeg"):
    """Write a chmod +x fake ffmpeg script into ``directory`` and return its path."""
    root = Path(directory)
    path = root / name
    content = SCRIPT_TEMPLATE.format(
        mode=mode,
        frames=frames,
        probe_frames=probe_frames,
        transcode_args=EXPECTED_TRANSCODE_ARGS,
        probe_args=EXPECTED_PROBE_ARGS,
    )
    path.write_text(content, encoding="utf-8")
    os.chmod(path, 0o755)
    return path


def expected_duration_ms(frame_count):
    """Duration computed by the bridge's MP3 frame parser for fake frames."""
    return frame_count * FAKE_MP3_SAMPLES_PER_FRAME * 1000 // FAKE_MP3_SAMPLE_RATE


def read_pid(directory):
    """Return the most recently recorded fake ffmpeg PID, if present."""
    path = Path(directory) / "transcode.pid"
    if not path.exists():
        return None
    lines = [line for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    return int(lines[-1]) if lines else None
