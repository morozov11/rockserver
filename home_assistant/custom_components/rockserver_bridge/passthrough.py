"""Passthrough recording writer for encoded MP3/AAC bytes."""

import asyncio

from . import media
from .recording_base import SENTINEL, BaseRecording, RecordingFailure


class PassthroughRecording(BaseRecording):
    """Write server-provided compressed frames into ``<final>.part``."""

    async def _run(self):
        """Stream queued chunks to disk, then verify and report the finished file."""
        await self._prepare_target()
        try:
            while True:
                item = await self.queue.get()
                if item is SENTINEL:
                    break
                payload = item
                if self.written + len(payload) > media.MAX_RECORDING_BYTES:
                    raise RecordingFailure("too_large")
                try:
                    await asyncio.to_thread(
                        media.write_and_hash, self.file, self.hasher, payload
                    )
                except media.MediaError as error:
                    raise RecordingFailure(error.code) from error
                self.written += len(payload)
                await self._maybe_check_disk()
        except asyncio.CancelledError:
            raise
        await self._finish()

    async def _finish(self):
        """Flush, fsync and close the file, verify expectations and report ready."""
        info = self.finish_info
        if info is None:
            raise RecordingFailure("invalid_finish")
        file_handle = self.file
        self.file = None
        try:
            await asyncio.to_thread(media.flush_and_close, file_handle)
        except media.MediaError as error:
            raise RecordingFailure(error.code) from error
        size = self.written
        if size <= 0 or size > media.MAX_RECORDING_BYTES:
            raise RecordingFailure("invalid_output")
        sha256 = self.hasher.hexdigest()
        if info.expected_byte_size is not None and size != info.expected_byte_size:
            raise RecordingFailure("size_mismatch")
        if info.expected_sha256 is not None and sha256 != info.expected_sha256:
            raise RecordingFailure("checksum_mismatch")
        await self._send_ready(size, sha256, info.source_duration_ms)
