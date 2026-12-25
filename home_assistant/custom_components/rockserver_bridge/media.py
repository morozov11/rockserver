"""Safe media-root path handling, disk checks and cleanup helpers."""

from dataclasses import dataclass
import os
from pathlib import Path
import shutil

DEFAULT_MEDIA_ROOT = "/media/rockserver"
MAX_RELATIVE_PATH_LENGTH = 512
MAX_RECORDING_BYTES = 1024 * 1024 * 1024
DISK_RESERVE_BYTES = 50 * 1024 * 1024
DISK_CHECK_INTERVAL_BYTES = 1024 * 1024


class UnsafePath(ValueError):
    """Raised when a server-generated relative path is unsafe or malformed."""


class MediaError(Exception):
    """Raised when a safe media target cannot be created or committed."""

    def __init__(self, code):
        super().__init__(code)
        self.code = code


@dataclass(frozen=True)
class ResolvedTarget:
    """Canonical final and temporary ``.part`` paths inside the media root."""

    final_path: Path
    part_path: Path
    directory: Path


def validate_relative_path(relative_path, output_format):
    """Validate a server-provided relative path without touching the filesystem.

    Rejects absolute paths, traversal, Windows separators, colons, control
    characters, empty segments and extensions that disagree with the output
    container format. Returns the path split into safe segments.
    """
    if not isinstance(relative_path, str):
        raise UnsafePath("invalid_path")
    if not 1 <= len(relative_path) <= MAX_RELATIVE_PATH_LENGTH:
        raise UnsafePath("invalid_path")
    if any(ord(char) < 32 or ord(char) == 127 for char in relative_path):
        raise UnsafePath("invalid_path")
    if "\\" in relative_path or ":" in relative_path or relative_path.startswith("/"):
        raise UnsafePath("invalid_path")
    segments = relative_path.split("/")
    if any(segment in ("", ".", "..") for segment in segments):
        raise UnsafePath("invalid_path")
    if output_format == "mp3":
        suffix = ".mp3"
    elif output_format == "aac":
        suffix = ".aac"
    else:
        raise UnsafePath("invalid_path")
    filename = segments[-1]
    if not filename.endswith(suffix) or len(filename) <= len(suffix):
        raise UnsafePath("invalid_path")
    return tuple(segments)


def _inside(path, root):
    """Return whether a resolved path stays within the resolved media root."""
    try:
        return path.is_relative_to(root)
    except (AttributeError, ValueError):
        return False


def disk_free_bytes(path):
    """Return free bytes for a media directory; tests replace this seam."""
    return shutil.disk_usage(path).free


def ensure_space(directory):
    """Fail safely when the media filesystem has no reserve left."""
    try:
        free = disk_free_bytes(str(directory))
    except OSError as error:
        raise MediaError("io_error") from error
    if free <= DISK_RESERVE_BYTES:
        raise MediaError("disk_full")


def prepare_target(media_root, relative_path, output_format):
    """Resolve and prepare a safe target directory for a recording.

    The parent directory is created only after symlink resolution proves the
    final path stays inside the resolved media root. Existing final files are
    never overwritten; a stale same-name ``.part`` entry is removed first.
    """
    segments = validate_relative_path(relative_path, output_format)
    if not isinstance(media_root, (str, os.PathLike)) or not str(media_root):
        raise MediaError("invalid_path")
    root = Path(media_root).resolve(strict=False)
    if root.exists() and not root.is_dir():
        raise MediaError("io_error")
    candidate = root.joinpath(*segments)
    if not _inside(candidate.resolve(strict=False), root):
        raise MediaError("invalid_path")
    parent = candidate.parent
    try:
        parent.mkdir(parents=True, exist_ok=True)
    except OSError as error:
        raise MediaError("io_error") from error
    try:
        canonical_parent = parent.resolve(strict=True)
    except OSError as error:
        raise MediaError("io_error") from error
    if not _inside(canonical_parent, root):
        raise MediaError("invalid_path")
    final_path = canonical_parent / candidate.name
    if not _inside(final_path.resolve(strict=False), root):
        raise MediaError("invalid_path")
    if os.path.lexists(final_path):
        raise MediaError("target_exists")
    part_path = canonical_parent / (final_path.name + ".part")
    if os.path.lexists(part_path):
        try:
            os.unlink(part_path)
        except OSError as error:
            raise MediaError("io_error") from error
    ensure_space(canonical_parent)
    return ResolvedTarget(final_path=final_path, part_path=part_path, directory=canonical_parent)


def open_part_file(part_path):
    """Open a fresh ``.part`` file without following a symlink at the leaf."""
    flags = os.O_WRONLY | os.O_CREAT | os.O_TRUNC | getattr(os, "O_NOFOLLOW", 0)
    try:
        fd = os.open(str(part_path), flags, 0o600)
    except OSError as error:
        raise MediaError("io_error") from error
    try:
        return os.fdopen(fd, "wb")
    except OSError as error:
        os.close(fd)
        raise MediaError("io_error") from error


def flush_and_close(file_handle):
    """Flush, fsync and close a completed recording file."""
    try:
        file_handle.flush()
        os.fsync(file_handle.fileno())
    except OSError as error:
        raise MediaError("io_error") from error
    finally:
        try:
            file_handle.close()
        except OSError:
            pass


def close_file_quiet(file_handle):
    """Close an unfinished file without fsync for discard or error paths."""
    try:
        file_handle.close()
    except OSError:
        pass


def write_and_hash(file_handle, hasher, payload):
    """Write one chunk and update the SHA-256 state in a worker thread."""
    try:
        written = file_handle.write(payload)
    except OSError as error:
        raise MediaError("io_error") from error
    if written != len(payload):
        raise MediaError("io_error")
    hasher.update(payload)


def atomic_commit(part_path, final_path):
    """Publish a ready ``.part`` file without ever overwriting an existing final.

    A hard link is created first: it fails atomically with ``FileExistsError`` if
    another file appeared at ``final_path``, unlike check-then-replace. After the
    link succeeds the temporary name is unlinked. Filesystems without hard-link
    support fail explicitly with ``commit_failed`` rather than risking clobber.
    """
    try:
        os.link(str(part_path), str(final_path))
    except FileExistsError as error:
        raise MediaError("target_exists") from error
    except OSError as error:
        raise MediaError("commit_failed") from error
    try:
        os.unlink(str(part_path))
    except OSError:
        # The final link is already durable; a leftover .part is removed by cleanup.
        pass
    try:
        flags = os.O_RDONLY | getattr(os, "O_DIRECTORY", 0)
        directory_fd = os.open(str(final_path.parent), flags)
        try:
            os.fsync(directory_fd)
        finally:
            os.close(directory_fd)
    except OSError:
        pass


def unlink_quiet(path):
    """Remove a temporary file, ignoring races and already-missing paths."""
    if path is None:
        return False
    try:
        os.unlink(str(path))
        return True
    except OSError:
        return False


def cleanup_part_files(media_root):
    """Recursively remove leftover ``*.part`` files inside the resolved root.

    Symlinked directories are never followed, symlinked ``.part`` entries are
    unlinked without touching their targets, and completed/foreign files are
    left alone. Returns the number of removed entries.
    """
    try:
        root_path = Path(media_root)
        if not root_path.exists():
            return 0
        root = root_path.resolve(strict=True)
        if not root.is_dir():
            return 0
    except OSError:
        return 0
    removed = 0
    for dirpath, dirnames, filenames in os.walk(root, topdown=True, followlinks=False):
        joined_dirs = []
        for name in dirnames:
            candidate = Path(dirpath) / name
            if not candidate.is_symlink():
                joined_dirs.append(name)
        dirnames[:] = joined_dirs
        try:
            if not _inside(Path(dirpath).resolve(strict=True), root):
                dirnames[:] = []
                continue
        except OSError:
            dirnames[:] = []
            continue
        for name in filenames:
            if not name.endswith(".part"):
                continue
            candidate = Path(dirpath) / name
            try:
                if candidate.is_symlink():
                    os.unlink(candidate)
                    removed += 1
                    continue
                if candidate.is_file() and _inside(candidate.parent.resolve(strict=True), root):
                    os.unlink(candidate)
                    removed += 1
            except OSError:
                continue
    return removed
