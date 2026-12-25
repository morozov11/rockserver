"""Bounded wire-frame parsing and builders for recording protocol v2."""

from dataclasses import dataclass
import re
import uuid

RECORDING_BINARY_VERSION = 1
MAX_RECORDING_PAYLOAD = 16 * 1024
MAX_RECORDING_BYTES = 1024 * 1024 * 1024
MAX_RECORDING_DURATION_MS = 24 * 60 * 60 * 1000
MAX_ERROR_CODE_LENGTH = 64
ERROR_CODE_RE = re.compile(r"^[a-z0-9_-]{1,64}$")
SHA256_RE = re.compile(r"^[0-9a-fA-F]{64}$")
_STORAGE_MODES = ("passthrough", "ogg_transcode")
_SOURCE_CODECS = ("mp3", "aac", "vorbis", "opus")
_OUTPUT_MIMES = {"mp3": "audio/mpeg", "aac": "audio/aac"}


class RecordingProblem(Exception):
    """Protocol-level recording failure with a bounded code and optional id."""

    def __init__(self, code, recording_id=None):
        super().__init__(code)
        self.code = code
        self.recording_id = recording_id


@dataclass(frozen=True)
class ChunkFrame:
    """Parsed binary chunk frame; ``error`` marks a structurally invalid frame."""

    recording_id: str | None
    seq: int
    payload: bytes
    error: str | None


@dataclass(frozen=True)
class StartRequest:
    """Validated subset of a ``recording.start`` control frame."""

    recording_id: str
    relative_path: str
    storage_mode: str
    source_codec: str
    output_format: str
    mime: str
    bitrate_bps: int
    started_at: str


@dataclass(frozen=True)
class FinishInfo:
    """Validated ``recording.finish`` metadata for one recording mode."""

    recording_id: str
    source_duration_ms: int
    expected_byte_size: int | None
    expected_sha256: str | None


def bound_code(value, fallback="internal_error"):
    """Return a wire-safe bounded code token, replacing anything unsafe."""
    if isinstance(value, str) and ERROR_CODE_RE.fullmatch(value):
        return value
    return fallback


def canonical_uuid(value):
    """Parse a canonical hyphenated UUID string or return ``None``."""
    if not isinstance(value, str) or len(value) != 36:
        return None
    try:
        parsed = uuid.UUID(value)
    except (ValueError, AttributeError):
        return None
    return str(parsed)


def _is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def parse_chunk_frame(raw):
    """Parse ``[version=1][uuid 16][seq u32 BE]+payload``; malformed is ignored."""
    if not isinstance(raw, (bytes, bytearray, memoryview)):
        return None
    data = bytes(raw)
    if len(data) < 21:
        return None
    try:
        recording_id = str(uuid.UUID(bytes=data[1:17]))
    except ValueError:
        return None
    seq = int.from_bytes(data[17:21], "big")
    oversized = len(data) > 21 + MAX_RECORDING_PAYLOAD
    version = data[0]
    if version != RECORDING_BINARY_VERSION:
        return ChunkFrame(recording_id, seq, b"", "invalid_chunk")
    if oversized or len(data) == 21:
        return ChunkFrame(recording_id, seq, b"", "invalid_chunk")
    return ChunkFrame(recording_id, seq, data[21:], None)


def validate_start(payload):
    """Validate a ``recording.start`` JSON object and its format pairing."""
    if not isinstance(payload, dict):
        raise RecordingProblem("invalid_start")
    recording_id = canonical_uuid(payload.get("recording_id"))
    if recording_id is None:
        raise RecordingProblem("invalid_start")

    def fail(code="invalid_start"):
        raise RecordingProblem(code, recording_id)

    relative_path = payload.get("relative_path")
    storage_mode = payload.get("storage_mode")
    source_codec = payload.get("source_codec")
    output_format = payload.get("output_format")
    mime = payload.get("mime")
    bitrate_bps = payload.get("bitrate_bps")
    started_at = payload.get("started_at")
    if not isinstance(relative_path, str):
        fail()
    if storage_mode not in _STORAGE_MODES or source_codec not in _SOURCE_CODECS:
        fail()
    if output_format not in _OUTPUT_MIMES or mime != _OUTPUT_MIMES[output_format]:
        fail()
    if not _is_int(bitrate_bps) or not 1 <= bitrate_bps <= 10_000_000:
        fail()
    if not isinstance(started_at, str) or not 1 <= len(started_at) <= 64:
        fail()
    if any(ord(char) < 32 or ord(char) == 127 for char in started_at):
        fail()
    if storage_mode == "passthrough":
        compatible = (
            (source_codec == "mp3" and output_format == "mp3")
            or (source_codec == "aac" and output_format == "aac")
        )
    else:
        compatible = source_codec in ("vorbis", "opus") and output_format == "mp3" and bitrate_bps == 192_000
    if not compatible:
        fail()
    return StartRequest(
        recording_id=recording_id,
        relative_path=relative_path,
        storage_mode=storage_mode,
        source_codec=source_codec,
        output_format=output_format,
        mime=mime,
        bitrate_bps=bitrate_bps,
        started_at=started_at,
    )


def validate_finish(payload, storage_mode):
    """Validate ``recording.finish`` fields for the active recording mode."""
    if not isinstance(payload, dict):
        raise RecordingProblem("invalid_finish")
    recording_id = canonical_uuid(payload.get("recording_id"))
    if recording_id is None:
        raise RecordingProblem("invalid_finish")

    def fail(code="invalid_finish"):
        raise RecordingProblem(code, recording_id)

    source_duration_ms = payload.get("source_duration_ms")
    if not _is_int(source_duration_ms) or not 1 <= source_duration_ms <= MAX_RECORDING_DURATION_MS:
        fail()
    expected_size = payload.get("expected_byte_size")
    expected_sha = payload.get("expected_sha256")
    if storage_mode == "passthrough":
        if not _is_int(expected_size) or not 1 <= expected_size <= MAX_RECORDING_BYTES:
            fail()
        if not isinstance(expected_sha, str) or not SHA256_RE.fullmatch(expected_sha):
            fail()
        expected_sha = expected_sha.lower()
    else:
        if expected_size is not None or expected_sha is not None:
            fail()
        expected_size = None
        expected_sha = None
    return FinishInfo(
        recording_id=recording_id,
        source_duration_ms=source_duration_ms,
        expected_byte_size=expected_size,
        expected_sha256=expected_sha,
    )


def parse_settings(payload):
    """Return the boolean ``enabled`` value or ``None`` for malformed input."""
    if not isinstance(payload, dict):
        return None
    enabled = payload.get("enabled")
    return enabled if isinstance(enabled, bool) else None


def parse_recording_id(payload):
    """Extract and canonicalize ``recording_id`` from a control frame."""
    if not isinstance(payload, dict):
        return None
    return canonical_uuid(payload.get("recording_id"))


def parse_discard(payload):
    """Return ``(recording_id, bounded reason)`` from ``recording.discard``."""
    recording_id = parse_recording_id(payload)
    reason = payload.get("reason") if isinstance(payload, dict) else None
    if not isinstance(reason, str) or not ERROR_CODE_RE.fullmatch(reason):
        reason = "discarded"
    return recording_id, reason


def valid_report_fields(byte_size, duration_ms):
    """Return whether a ready report stays within server-side bounds."""
    return (
        _is_int(byte_size)
        and 1 <= byte_size <= MAX_RECORDING_BYTES
        and _is_int(duration_ms)
        and 1 <= duration_ms <= MAX_RECORDING_DURATION_MS
    )


def ready_frame(recording_id, byte_size, sha256, duration_ms):
    """Build a ``recording.ready`` text frame."""
    return {
        "type": "recording.ready",
        "recording_id": recording_id,
        "byte_size": int(byte_size),
        "sha256": sha256,
        "duration_ms": int(duration_ms),
    }


def committed_frame(recording_id):
    """Build a ``recording.committed`` text frame."""
    return {"type": "recording.committed", "recording_id": recording_id}


def error_frame(recording_id, code):
    """Build a ``recording.error`` text frame with a bounded code."""
    return {
        "type": "recording.error",
        "recording_id": recording_id,
        "code": bound_code(code),
    }
