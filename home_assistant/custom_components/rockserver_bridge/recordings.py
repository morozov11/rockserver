"""Recording manager: v2 control-frame dispatch and per-track lifecycle."""

import asyncio
import logging

from . import commit_observer, media, protocol
from .passthrough import PassthroughRecording
from .recording_base import CHUNK_QUEUE_SIZE
from .transcode import TranscodeRecording

_LOGGER = logging.getLogger(__name__)

MAX_ACTIVE_RECORDINGS = 8
MAX_CONCURRENT_TRANSCODES = 4
CLOSE_WAIT_SECONDS = 5.0
COMMIT_CANCEL_GRACE_SECONDS = 1.0


class RecordingManager:
    """Owns active recordings for one bridge connection.

    All inbound control/binary handlers are synchronous and non-blocking; disk
    writes, hashing and ffmpeg I/O happen in the recording worker tasks and the
    executor. A failed or discarded recording affects only its own slot/file.
    """

    def __init__(
        self,
        *,
        media_root,
        ffmpeg_path,
        transcode_available,
        send,
        chunk_queue_size=CHUNK_QUEUE_SIZE,
        max_recordings=MAX_ACTIVE_RECORDINGS,
        max_transcodes=MAX_CONCURRENT_TRANSCODES,
    ):
        self.media_root = media_root
        self.ffmpeg_path = ffmpeg_path
        self.transcode_available = bool(transcode_available)
        self.send = send
        self.chunk_queue_size = chunk_queue_size
        self.max_recordings = max_recordings
        self.max_transcodes = max_transcodes
        # Informational mirror of welcome/recording.settings; the server remains
        # authoritative for starting tracks and the bridge never gates starts on it.
        self.recording_enabled = False
        self.closed = False
        self.closing = False
        self._active = {}
        self._paths = {}
        self._background = set()
        self._notifications = set()
        # Commit observers outlive connection close until their shielded disk
        # operation settles and any unacknowledged final is rolled back.
        self._commit_observers = set()

    @property
    def active_count(self):
        """Number of currently active (streaming/finishing/ready/committing) tracks."""
        return len(self._active)

    def _transcode_count(self):
        return sum(1 for rec in self._active.values() if rec.mode == "ogg_transcode")

    def _spawn(self, coro):
        task = asyncio.create_task(coro)
        self._background.add(task)
        task.add_done_callback(self._background_done)
        return task

    def _background_done(self, task):
        self._background.discard(task)
        if task.cancelled():
            return
        try:
            error = task.exception()
        except asyncio.CancelledError:
            return
        if error is not None:
            _LOGGER.warning("RockServer bridge recording task failed (%s)", type(error).__name__)

    def _notification_done(self, task):
        self._notifications.discard(task)
        if task.cancelled():
            return
        try:
            task.exception()
        except asyncio.CancelledError:
            pass

    def begin_closing(self):
        """Mark the connection as ending before full cleanup begins."""
        self.closing = True

    def forget(self, rec):
        """Release active slots and path reservations owned by ``rec``."""
        if self._active.get(rec.id) is rec:
            del self._active[rec.id]
        if self._paths.get(rec.relative_path) == rec.id:
            del self._paths[rec.relative_path]

    def notify_error(self, recording_id, code):
        """Schedule a bounded ``recording.error`` frame without blocking the reader."""
        if self.closed or self.closing or recording_id is None:
            return
        bounded = protocol.bound_code(code)
        task = asyncio.create_task(self._send_error(recording_id, bounded))
        self._notifications.add(task)
        task.add_done_callback(self._notification_done)

    async def _send_error(self, recording_id, code):
        try:
            await self.send(protocol.error_frame(recording_id, code))
        except asyncio.CancelledError:
            raise
        except Exception:
            pass

    def report_error(self, rec, code):
        """Report one bounded failure for ``rec`` at most once."""
        if self.closed or self.closing or rec.reported:
            return
        rec.reported = True
        bounded = protocol.bound_code(code)
        _LOGGER.warning("RockServer bridge recording failed (code=%s, mode=%s)", bounded, rec.mode)
        self.notify_error(rec.id, bounded)

    def fail_recording(self, rec, code):
        """Synchronously detach a broken recording and asynchronously clean it."""
        bounded = protocol.bound_code(code)
        if self.closed or self._active.get(rec.id) is not rec:
            return
        rec.suppress_error = True
        rec.state = "failed"
        self.forget(rec)

        async def cleanup_and_report():
            try:
                await rec.abort()
            except asyncio.CancelledError:
                raise
            except Exception:
                pass
            self.report_error(rec, bounded)

        self._spawn(cleanup_and_report())

    def handle_settings(self, payload):
        """Store the server-pushed track recording setting as informational state.

        The server is authoritative for initiating recordings; this bridge keeps
        the flag for status/tests and does not reject incoming starts while false.
        """
        enabled = protocol.parse_settings(payload)
        if enabled is not None:
            self.recording_enabled = enabled

    def handle_start(self, payload):
        """Validate ``recording.start`` and schedule the matching writer."""
        if self.closed or self.closing:
            return
        try:
            request = protocol.validate_start(payload)
        except protocol.RecordingProblem as problem:
            if problem.recording_id is not None:
                self.notify_error(problem.recording_id, problem.code)
            return
        recording_id = request.recording_id
        if recording_id in self._active:
            self.notify_error(recording_id, "duplicate_recording")
            return
        if request.relative_path in self._paths:
            self.notify_error(recording_id, "duplicate_path")
            return
        if len(self._active) >= self.max_recordings:
            self.notify_error(recording_id, "too_many_recordings")
            return
        if request.storage_mode == "ogg_transcode":
            if not self.transcode_available:
                self.notify_error(recording_id, "transcoder_unavailable")
                return
            if self._transcode_count() >= self.max_transcodes:
                self.notify_error(recording_id, "too_many_transcodes")
                return
        try:
            media.validate_relative_path(request.relative_path, request.output_format)
        except media.UnsafePath:
            self.notify_error(recording_id, "invalid_path")
            return
        recording_class = (
            TranscodeRecording if request.storage_mode == "ogg_transcode" else PassthroughRecording
        )
        rec = recording_class(self, request)
        self._active[recording_id] = rec
        self._paths[request.relative_path] = recording_id
        rec.start()

    def handle_binary(self, raw):
        """Validate one binary chunk frame and queue it for the matching recording."""
        if self.closed or self.closing:
            return
        frame = protocol.parse_chunk_frame(raw)
        if frame is None or frame.recording_id is None:
            return
        rec = self._active.get(frame.recording_id)
        if rec is None:
            return
        # Late/duplicate/malformed chunks after finish/ready/commit are ignored so they
        # can never destroy a completed or committing track.
        if rec.state != "streaming" or rec.finish_info is not None:
            return
        if frame.error is not None:
            self.fail_recording(rec, frame.error)
            return
        if frame.seq != rec.next_seq:
            self.fail_recording(rec, "invalid_sequence")
            return
        if not rec.enqueue_chunk(frame.payload):
            self.fail_recording(rec, "queue_overflow")
            return
        rec.next_seq += 1

    def handle_finish(self, payload):
        """Validate ``recording.finish`` and end the recording's input stream."""
        if self.closed or self.closing:
            return
        recording_id = protocol.parse_recording_id(payload)
        if recording_id is None:
            return
        rec = self._active.get(recording_id)
        if rec is None or rec.state != "streaming":
            return
        try:
            info = protocol.validate_finish(payload, rec.mode)
        except protocol.RecordingProblem as problem:
            self.fail_recording(rec, problem.code)
            return
        if not rec.enqueue_finish(info):
            self.fail_recording(rec, "invalid_state")

    def handle_commit(self, payload):
        """Atomically publish a recording only after its ready report was sent."""
        if self.closed or self.closing:
            return
        recording_id = protocol.parse_recording_id(payload)
        if recording_id is None:
            return
        rec = self._active.get(recording_id)
        if rec is None:
            return
        if rec.state == "ready":
            if rec.commit_task is not None:
                return
            rec.state = "committing"
            rec.commit_task = self._spawn(self._commit(rec))
        elif rec.state == "committing":
            return
        else:
            self.fail_recording(rec, "not_ready")

    async def _rollback_published(self, rec):
        """Remove a final file published by a commit that was not acknowledged.

        ``recording.committed`` has no server acknowledgement: if its send raises
        or is cancelled, the frame may already have reached the server, but
        rolling back is an intentional best-effort choice to avoid orphan files.
        """
        if rec.final_path is not None:
            await asyncio.to_thread(media.unlink_quiet, rec.final_path)
        rec.suppress_error = True
        rec.state = "failed"
        self.forget(rec)
        await rec._cleanup()

    async def _cleanup_commit_failure(self, rec, code):
        """Clean ``.part`` after a failed commit and report its bounded code."""
        rec.suppress_error = True
        rec.state = "failed"
        self.forget(rec)
        try:
            await rec._cleanup()
        except Exception:
            pass
        self.report_error(rec, code)

    async def _commit(self, rec):
        """Publish ``.part``, send ``recording.committed`` and keep the final after success.

        Cancellation while the executor ``atomic_commit`` runs shields that call
        and waits only a bounded grace period; if the disk thread is still stuck
        at the deadline, a tracked background observer settles it so an orphan
        final is rolled back when the thread eventually finishes. Error or
        cancellation of ``send(committed)`` performs a best-effort rollback
        because the protocol has no acknowledgement for ``committed``.
        """
        if self.closed or self.closing:
            rec.suppress_error = True
            self.forget(rec)
            await rec._cleanup()
            return
        commit_io = asyncio.create_task(
            asyncio.to_thread(media.atomic_commit, rec.part_path, rec.final_path)
        )
        try:
            await asyncio.shield(commit_io)
        except asyncio.CancelledError:
            await commit_observer.settle_cancelled_commit(
                self, rec, commit_io, COMMIT_CANCEL_GRACE_SECONDS
            )
            raise
        except media.MediaError as error:
            await self._cleanup_commit_failure(rec, error.code)
            return
        except Exception:
            await self._cleanup_commit_failure(rec, "commit_failed")
            return
        if self.closed or self.closing or rec.discard_after_commit:
            await self._rollback_published(rec)
            return
        try:
            await self.send(protocol.committed_frame(rec.id))
        except asyncio.CancelledError:
            await commit_observer.await_cleanup_after_cancel(self._rollback_published(rec))
            raise
        except Exception:
            # The protocol has no ack for committed; the frame might already have
            # reached the server. Prefer local rollback (no orphan file) over a
            # possible dangling database row on this best-effort error path.
            await self._rollback_published(rec)
            return
        # A successful send is the point of no return: the server may already have
        # recorded the commit, so closing/discard flags arriving now must not delete
        # the final file.
        rec.committed = True
        rec.state = "committed"
        self.forget(rec)

    def handle_discard(self, payload):
        """Discard a recording, deleting only its own temporary file."""
        if self.closed or self.closing:
            return
        recording_id, _reason = protocol.parse_discard(payload)
        if recording_id is None:
            return
        rec = self._active.get(recording_id)
        if rec is None:
            return
        if rec.state == "committing":
            rec.suppress_error = True
            rec.discard_after_commit = True
            return
        rec.suppress_error = True
        self.forget(rec)
        self._spawn(rec.abort())

    async def close(self):
        """Stop every worker, kill ffmpeg processes and remove active ``.part`` files."""
        if self.closed:
            return
        self.closing = True
        self.closed = True
        notifications = list(self._notifications)
        for task in notifications:
            task.cancel()
        if notifications:
            await asyncio.gather(*notifications, return_exceptions=True)
        recordings = list(self._active.values())
        self._active.clear()
        self._paths.clear()
        abort_coros = []
        for rec in recordings:
            rec.suppress_error = True
            if rec.state == "committing" and rec.commit_task is not None:
                continue
            abort_coros.append(rec.abort())
        if abort_coros:
            await asyncio.gather(*abort_coros, return_exceptions=True)
        background = [
            task for task in list(self._background)
            if task is not asyncio.current_task() and not task.done()
        ]
        if background:
            _done, pending = await asyncio.wait(background, timeout=CLOSE_WAIT_SECONDS)
            for task in pending:
                task.cancel()
            if pending:
                await asyncio.gather(*pending, return_exceptions=True)
        self._background.clear()
