"""Fixed-argument ffmpeg capability probing and MP3 output validation."""

import asyncio
from dataclasses import dataclass
import os
import re
import shutil
import subprocess
import threading
import time

from . import protocol

DEFAULT_FFMPEG_PATH = "ffmpeg"
PROBE_TOTAL_TIMEOUT_SECONDS = 6.0
PROBE_COMMAND_TIMEOUT_SECONDS = 3.0
PROBE_MAX_STDOUT_BYTES = 128 * 1024
PROBE_SILENCE_SECONDS = 0.25
FFMPEG_FINISH_TIMEOUT_SECONDS = 6.0
FFMPEG_STREAM_WRITE_TIMEOUT_SECONDS = 5.0

FFMPEG_TRANSCODE_ARGS = (
    "-hide_banner", "-loglevel", "error", "-nostdin", "-y",
    "-i", "pipe:0", "-map_metadata", "-1", "-vn",
    "-ac", "2", "-ar", "44100", "-c:a", "libmp3lame", "-b:a", "192k",
    "-write_xing", "0", "-id3v2_version", "0", "-write_id3v1", "0",
    "-f", "mp3", "pipe:1",
)

FFMPEG_PROBE_ARGS = (
    "-hide_banner", "-loglevel", "error", "-nostdin", "-y",
    "-f", "s16le", "-ar", "44100", "-ac", "2", "-i", "pipe:0",
    "-map_metadata", "-1", "-vn", "-ac", "2", "-ar", "44100",
    "-c:a", "libmp3lame", "-b:a", "192k",
    "-write_xing", "0", "-id3v2_version", "0", "-write_id3v1", "0",
    "-f", "mp3", "pipe:1",
)

_PROBE_SILENCE = bytes(44100 * 2 * 2 // 4)
_LIBMP3LAME_RE = re.compile(r"\blibmp3lame\b")
_VORBIS_RE = re.compile(r"\bvorbis\b")
_OPUS_RE = re.compile(r"\b(?:lib)?opus\b")
_VERSION_RE = re.compile(r"ffmpeg version\s+([A-Za-z0-9._+-]{1,32})")

_BITRATES = {
    (1, 1): (0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448),
    (1, 2): (0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384),
    (1, 3): (0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320),
    (2, 1): (0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256),
    (2, 2): (0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160),
    (2, 3): (0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160),
}
_SAMPLE_RATES = {1: (44100, 48000, 32000), 2: (22050, 24000, 16000), 25: (11025, 12000, 8000)}


class Mp3FormatError(ValueError):
    """Raised when an expected MP3 stream has invalid or truncated frames."""


@dataclass(frozen=True)
class Mp3Summary:
    """Validated MP3 frame statistics used for ready reports."""

    frame_count: int
    byte_size: int
    duration_ms: int
    sample_rate: int
    bitrate_bps: int


class Mp3FrameParser:
    """Incremental strict MPEG audio frame counter with bounded partial buffer."""

    def __init__(self):
        self._buffer = bytearray()
        self.frame_count = 0
        self.byte_size = 0
        self._sample_rate = None
        self._samples_per_frame = None
        self._version = None
        self._layer = None
        self._bitrate_bps = None

    @staticmethod
    def _parse_header(buffer, offset):
        if offset + 4 > len(buffer):
            return None
        b0, b1, b2, b3 = buffer[offset:offset + 4]
        if b0 != 0xFF or (b1 & 0xE0) != 0xE0:
            raise Mp3FormatError("sync")
        version_bits = (b1 >> 3) & 0x03
        layer_bits = (b1 >> 1) & 0x03
        if version_bits == 1 or layer_bits == 0:
            raise Mp3FormatError("header")
        if version_bits == 3:
            version, table_version = 1, 1
        elif version_bits == 2:
            version, table_version = 2, 2
        else:
            version, table_version = 25, 2
        layer = {1: 3, 2: 2, 3: 1}[layer_bits]
        bitrate_index = (b2 >> 4) & 0x0F
        sample_rate_index = (b2 >> 2) & 0x03
        if bitrate_index in (0, 15) or sample_rate_index == 3:
            raise Mp3FormatError("header")
        bitrate_bps = _BITRATES[(table_version, layer)][bitrate_index] * 1000
        sample_rate = _SAMPLE_RATES[table_version if version != 25 else 25][sample_rate_index]
        padding = (b2 >> 1) & 0x01
        if layer == 1:
            frame_length = (12 * bitrate_bps // sample_rate + padding) * 4
            samples_per_frame = 384
        elif layer == 2:
            frame_length = 144 * bitrate_bps // sample_rate + padding
            samples_per_frame = 1152
        else:
            coefficient = 144 if version == 1 else 72
            frame_length = coefficient * bitrate_bps // sample_rate + padding
            samples_per_frame = 1152 if version == 1 else 576
        if not 4 <= frame_length <= 16384:
            raise Mp3FormatError("frame_length")
        return frame_length, version, layer, sample_rate, samples_per_frame, bitrate_bps

    def feed(self, data):
        """Consume bytes from one output chunk, validating every complete frame."""
        if not isinstance(data, (bytes, bytearray, memoryview)):
            raise Mp3FormatError("type")
        self._buffer.extend(data)
        buffer = self._buffer
        offset = 0
        while len(buffer) - offset >= 4:
            parsed = self._parse_header(buffer, offset)
            if parsed is None:
                break
            frame_length, version, layer, sample_rate, samples, bitrate_bps = parsed
            if len(buffer) - offset < frame_length:
                break
            if self._sample_rate is None:
                self._version = version
                self._layer = layer
                self._sample_rate = sample_rate
                self._samples_per_frame = samples
                self._bitrate_bps = bitrate_bps
            elif (version, layer, sample_rate, samples) != (
                self._version, self._layer, self._sample_rate, self._samples_per_frame
            ):
                raise Mp3FormatError("parameters")
            self.frame_count += 1
            self.byte_size += frame_length
            offset += frame_length
        if offset:
            del self._buffer[:offset]

    def finish(self):
        """Finalize validation and return frame-based duration statistics."""
        if self._buffer:
            raise Mp3FormatError("trailing")
        if self.frame_count == 0 or self._sample_rate is None:
            raise Mp3FormatError("empty")
        duration_ms = self.frame_count * self._samples_per_frame * 1000 // self._sample_rate
        if duration_ms <= 0:
            raise Mp3FormatError("duration")
        return Mp3Summary(
            frame_count=self.frame_count,
            byte_size=self.byte_size,
            duration_ms=duration_ms,
            sample_rate=self._sample_rate,
            bitrate_bps=self._bitrate_bps,
        )


@dataclass(frozen=True)
class FfmpegProbe:
    """Cached result of the ffmpeg capability probe for one connection."""

    available: bool
    version: str | None
    reason: str | None

    def recording_capabilities(self):
        """Return the v2 capability list advertised in ``integration.hello``."""
        capabilities = ["passthrough"]
        if self.available:
            capabilities.append("ogg_transcode")
        return capabilities


def validate_mp3_bytes(data):
    """Validate a complete in-memory MP3 payload and return its summary."""
    parser = Mp3FrameParser()
    parser.feed(data)
    return parser.finish()


def _remaining(deadline):
    remaining = deadline - time.monotonic()
    if remaining <= 0.05:
        raise subprocess.TimeoutExpired("ffmpeg", 0)
    return min(remaining, PROBE_COMMAND_TIMEOUT_SECONDS)


@dataclass(frozen=True)
class _ProbeCommandResult:
    returncode: int
    stdout: bytes


class _ProbeOutputTooLarge(Exception):
    """Raised when a probe command writes more than the bounded stdout limit."""


def _kill_process(proc):
    if proc.poll() is None:
        try:
            proc.kill()
        except OSError:
            pass
    try:
        proc.wait(timeout=1.0)
    except (subprocess.TimeoutExpired, OSError):
        pass


def _read_bounded(proc, stream, limit, holder):
    data = bytearray()
    try:
        while len(data) <= limit:
            chunk = stream.read(min(65536, limit + 1 - len(data)))
            if not chunk:
                break
            data.extend(chunk)
        if len(data) > limit:
            holder["too_large"] = True
            _kill_process(proc)
        else:
            holder["stdout"] = bytes(data)
    except (OSError, ValueError):
        pass
    finally:
        try:
            stream.close()
        except OSError:
            pass


def _run_probe_command(arguments, deadline, input_data=None, max_stdout=PROBE_MAX_STDOUT_BYTES):
    """Run one probe command with a hard deadline and bounded stdout capture."""
    remaining = _remaining(deadline)
    proc = subprocess.Popen(
        arguments,
        stdin=subprocess.PIPE if input_data is not None else subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )
    holder = {"stdout": b"", "too_large": False}
    reader = threading.Thread(
        target=_read_bounded,
        args=(proc, proc.stdout, max_stdout, holder),
        daemon=True,
    )
    reader.start()
    try:
        if input_data is not None:
            try:
                proc.stdin.write(input_data)
            except (BrokenPipeError, OSError):
                pass
            finally:
                try:
                    proc.stdin.close()
                except OSError:
                    pass
        try:
            returncode = proc.wait(timeout=remaining)
        except subprocess.TimeoutExpired:
            _kill_process(proc)
            raise
        reader.join(timeout=max(0.05, min(1.0, deadline - time.monotonic())))
        if reader.is_alive():
            _kill_process(proc)
            raise subprocess.TimeoutExpired(arguments, 0)
        if holder["too_large"]:
            _kill_process(proc)
            raise _ProbeOutputTooLarge()
        return _ProbeCommandResult(returncode=returncode, stdout=holder["stdout"])
    finally:
        if proc.poll() is None:
            _kill_process(proc)
        try:
            if proc.stdin is not None and not proc.stdin.closed:
                proc.stdin.close()
        except OSError:
            pass
        reader.join(timeout=0.5)


def _output_text(completed):
    return completed.stdout.decode("utf-8", errors="replace") if completed.stdout else ""


def probe_ffmpeg(candidate="ffmpeg", timeout=PROBE_TOTAL_TIMEOUT_SECONDS):
    """Probe ffmpeg availability, codecs and a real PCM-silence self-test.

    Runs in a worker thread and uses a hard deadline for every subprocess with
    bounded stdout capture. Failures return a bounded reason; paths, stderr and
    contents are never included in the result.
    """
    deadline = time.monotonic() + timeout
    if not isinstance(candidate, str) or not candidate or "\x00" in candidate:
        return FfmpegProbe(False, None, "not_found")
    version_text = None
    try:
        executable = shutil.which(candidate)
        if executable is None or not os.access(executable, os.X_OK):
            return FfmpegProbe(False, None, "not_found")
        version = _run_probe_command([executable, "-hide_banner", "-version"], deadline)
        if version.returncode != 0:
            return FfmpegProbe(False, None, "version_failed")
        match = _VERSION_RE.search(_output_text(version))
        version_text = match.group(1) if match else None
        encoders = _run_probe_command([executable, "-hide_banner", "-encoders"], deadline)
        if encoders.returncode != 0:
            return FfmpegProbe(False, None, "encoders_failed")
        if not _LIBMP3LAME_RE.search(_output_text(encoders)):
            return FfmpegProbe(False, version_text, "encoder_missing")
        decoders = _run_probe_command([executable, "-hide_banner", "-decoders"], deadline)
        if decoders.returncode != 0:
            return FfmpegProbe(False, None, "decoders_failed")
        decoder_text = _output_text(decoders)
        if not _VORBIS_RE.search(decoder_text) or not _OPUS_RE.search(decoder_text):
            return FfmpegProbe(False, version_text, "decoder_missing")
        test = _run_probe_command([executable, *FFMPEG_PROBE_ARGS], deadline, _PROBE_SILENCE)
        if test.returncode != 0 or not test.stdout:
            return FfmpegProbe(False, version_text, "self_test_failed")
        try:
            validate_mp3_bytes(test.stdout)
        except Mp3FormatError:
            return FfmpegProbe(False, version_text, "self_test_failed")
        return FfmpegProbe(True, version_text, None)
    except _ProbeOutputTooLarge:
        return FfmpegProbe(False, version_text, "output_too_large")
    except subprocess.TimeoutExpired:
        return FfmpegProbe(False, None, "timeout")
    except (OSError, ValueError):
        return FfmpegProbe(False, None, "exec_error")


async def async_probe_ffmpeg(candidate="ffmpeg", timeout=PROBE_TOTAL_TIMEOUT_SECONDS):
    """Run :func:`probe_ffmpeg` in an executor under an outer bounded timeout."""
    try:
        return await asyncio.wait_for(
            asyncio.to_thread(probe_ffmpeg, candidate, timeout),
            timeout=timeout + 0.5,
        )
    except asyncio.TimeoutError:
        return FfmpegProbe(False, None, "timeout")
    except Exception:
        return FfmpegProbe(False, None, "probe_error")
