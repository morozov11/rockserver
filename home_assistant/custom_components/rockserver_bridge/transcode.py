"""Per-track ffmpeg transcode from standalone Ogg input to MP3 192 kbps."""

import asyncio
from asyncio.subprocess import PIPE

from . import ffmpeg, media, protocol
from .recording_base import SENTINEL, BaseRecording, RecordingFailure


class TranscodeRecording(BaseRecording):
    """Feed Ogg chunks to fixed-argument ffmpeg and collect MP3 into ``.part``."""

    def __init__(self, manager, request):
        super().__init__(manager, request)
        self.parser = ffmpeg.Mp3FrameParser()
        self.pump_error = None

    async def _run(self):
        """Run ffmpeg, stream stdin/stdout via queues and report the finished MP3."""
        await self._prepare_target()
        try:
            self.proc = await asyncio.create_subprocess_exec(
                self.manager.ffmpeg_path,
                *ffmpeg.FFMPEG_TRANSCODE_ARGS,
                stdin=PIPE,
                stdout=PIPE,
                stderr=PIPE,
            )
        except (OSError, ValueError) as error:
            raise RecordingFailure("transcoder_unavailable") from error
        self.stdout_task = asyncio.create_task(self._pump_stdout())
        self.stderr_task = asyncio.create_task(self._drain_stderr())
        stdin = self.proc.stdin
        while True:
            item = await self.queue.get()
            if item is SENTINEL:
                break
            if self.pump_error is not None:
                raise RecordingFailure(self.pump_error)
            if self.proc.returncode is not None:
                raise RecordingFailure("transcode_failed")
            try:
                stdin.write(item)
                await asyncio.wait_for(
                    stdin.drain(), ffmpeg.FFMPEG_STREAM_WRITE_TIMEOUT_SECONDS
                )
            except asyncio.TimeoutError as error:
                raise RecordingFailure("transcode_timeout") from error
            except (BrokenPipeError, ConnectionResetError, OSError) as error:
                raise RecordingFailure("transcode_failed") from error
        try:
            stdin.close()
        except Exception:
            pass
        try:
            await asyncio.wait_for(self.proc.wait(), ffmpeg.FFMPEG_FINISH_TIMEOUT_SECONDS)
        except asyncio.TimeoutError as error:
            raise RecordingFailure("transcode_timeout") from error
        await self._await_pumps()
        if self.pump_error is not None:
            raise RecordingFailure(self.pump_error)
        if self.proc.returncode != 0:
            raise RecordingFailure("transcode_failed")
        file_handle = self.file
        self.file = None
        try:
            await asyncio.to_thread(media.flush_and_close, file_handle)
        except media.MediaError as error:
            raise RecordingFailure(error.code) from error
        try:
            summary = self.parser.finish()
        except ffmpeg.Mp3FormatError as error:
            raise RecordingFailure("invalid_output") from error
        if summary.byte_size <= 0 or self.written != summary.byte_size:
            raise RecordingFailure("invalid_output")
        sha256 = self.hasher.hexdigest()
        await self._send_ready(summary.byte_size, sha256, summary.duration_ms)

    def _fail_stream(self, code):
        """Route an stdout/pump failure to the manager once, bounded."""
        code = protocol.bound_code(code)
        if self.pump_error is None:
            self.pump_error = code
        if self._cleaned or self._cleaning or self.suppress_error:
            return
        self.manager.fail_recording(self, code)

    def _process_stdout_chunk(self, chunk):
        """Write one MP3 chunk, update SHA-256 and validate frames in a thread."""
        file_handle = self.file
        if file_handle is None:
            raise media.MediaError("io_error")
        media.write_and_hash(file_handle, self.hasher, chunk)
        self.parser.feed(chunk)

    async def _pump_stdout(self):
        """Drain ffmpeg stdout into ``.part`` with frame validation and bounds."""
        try:
            while True:
                chunk = await self.proc.stdout.read(65536)
                if not chunk:
                    break
                if self.written + len(chunk) > media.MAX_RECORDING_BYTES:
                    self._fail_stream("too_large")
                    return
                try:
                    await asyncio.to_thread(self._process_stdout_chunk, chunk)
                except media.MediaError as error:
                    self._fail_stream(error.code)
                    return
                except ffmpeg.Mp3FormatError:
                    self._fail_stream("invalid_output")
                    return
                except OSError:
                    self._fail_stream("io_error")
                    return
                self.written += len(chunk)
                if self.written - self.last_disk_check >= media.DISK_CHECK_INTERVAL_BYTES:
                    self.last_disk_check = self.written
                    try:
                        await asyncio.to_thread(media.ensure_space, str(self.directory))
                    except media.MediaError as error:
                        self._fail_stream(error.code)
                        return
        except asyncio.CancelledError:
            raise
        except Exception:
            self._fail_stream("transcode_failed")

    async def _drain_stderr(self):
        """Discard bounded ffmpeg stderr without retaining or logging contents."""
        try:
            while True:
                chunk = await self.proc.stderr.read(8192)
                if not chunk:
                    break
        except asyncio.CancelledError:
            raise
        except Exception:
            pass

    async def _await_pumps(self):
        """Wait for stdout/stderr pumps to finish after ffmpeg exits."""
        tasks = [task for task in (self.stdout_task, self.stderr_task) if task is not None]
        if tasks:
            try:
                await asyncio.wait_for(asyncio.gather(*tasks, return_exceptions=True), 2.0)
            except asyncio.TimeoutError as error:
                raise RecordingFailure("transcode_timeout") from error
        self.stdout_task = None
        self.stderr_task = None
