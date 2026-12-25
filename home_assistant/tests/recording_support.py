"""Shared async harness for RecordingManager and connection recording tests."""

import asyncio
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import (
    binary_chunk,
    commit_recording_frame,
    discard_recording_frame,
    finish_recording_frame,
    recordings,
    start_recording_frame,
)

async def wait_until(predicate, timeout=3.0, interval=0.005, message="condition"):
    """Poll a synchronous predicate until truthy or fail with a bounded timeout."""
    loop = asyncio.get_running_loop()
    deadline = loop.time() + timeout
    while True:
        value = predicate()
        if value:
            return value
        if loop.time() >= deadline:
            raise AssertionError(f"timed out waiting for {message}")
        await asyncio.sleep(interval)


class RecordingHarness:
    """Synchronous manager driver with a recording send callback."""

    def __init__(
        self,
        media_root,
        *,
        transcode_available=False,
        ffmpeg_path="ffmpeg",
        chunk_queue_size=32,
        max_recordings=8,
        max_transcodes=4,
    ):
        self.media_root = Path(media_root)
        self.sent = []
        self._changed = asyncio.Event()
        self._closed_outbound = False

        async def send(payload):
            if self._closed_outbound:
                raise ConnectionError("closed")
            self.sent.append(payload)
            self._changed.set()

        self.manager = recordings.RecordingManager(
            media_root=media_root,
            ffmpeg_path=ffmpeg_path,
            transcode_available=transcode_available,
            send=send,
            chunk_queue_size=chunk_queue_size,
            max_recordings=max_recordings,
            max_transcodes=max_transcodes,
        )

    async def close(self):
        await self.manager.close()

    def start(self, recording_id, relative_path, **kwargs):
        frame = start_recording_frame(recording_id, relative_path, **kwargs)
        self.manager.handle_start(frame)
        return frame

    def chunk(self, recording_id, seq, payload):
        self.manager.handle_binary(binary_chunk(recording_id, seq, payload))

    def raw_chunk(self, raw):
        self.manager.handle_binary(raw)

    def finish(self, recording_id, **kwargs):
        self.manager.handle_finish(finish_recording_frame(recording_id, **kwargs))

    def commit(self, recording_id):
        self.manager.handle_commit(commit_recording_frame(recording_id))

    def discard(self, recording_id, reason="interrupted"):
        self.manager.handle_discard(discard_recording_frame(recording_id, reason))

    def settings(self, enabled):
        self.manager.handle_settings({"type": "recording.settings", "enabled": enabled})

    async def wait_for(self, predicate, timeout=3.0, message="frame"):
        loop = asyncio.get_running_loop()
        deadline = loop.time() + timeout
        while True:
            value = predicate(self.sent)
            if value:
                return value
            remaining = deadline - loop.time()
            if remaining <= 0:
                raise AssertionError(f"timed out waiting for {message}; sent={self.sent!r}")
            self._changed.clear()
            value = predicate(self.sent)
            if value:
                return value
            try:
                await asyncio.wait_for(self._changed.wait(), remaining)
            except asyncio.TimeoutError:
                pass

    async def wait_type(self, kind, timeout=3.0, start=0):
        return await self.wait_for(
            lambda sent: next(
                (item for item in sent[start:] if item.get("type") == kind), None
            ),
            timeout=timeout,
            message=kind,
        )

    def sent_types(self):
        return [item.get("type") for item in self.sent]


class RecordingTestCase(unittest.IsolatedAsyncioTestCase):
    """Isolated temp media root with automatic harness shutdown."""

    async def asyncSetUp(self):
        self._temp_dir = tempfile.TemporaryDirectory()
        self.media_root = Path(self._temp_dir.name)
        self._harnesses = []

    def harness(self, **kwargs):
        harness = RecordingHarness(self.media_root, **kwargs)
        self._harnesses.append(harness)
        return harness

    async def asyncTearDown(self):
        for harness in reversed(self._harnesses):
            await harness.close()
        self._temp_dir.cleanup()
