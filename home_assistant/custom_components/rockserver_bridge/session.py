"""Concurrent WebSocket session: serialized sends and inbound frame dispatch."""

import asyncio
import json
import logging

from aiohttp import WSMsgType

_LOGGER = logging.getLogger(__name__)

SEND_TIMEOUT_SECONDS = 10.0
EXCHANGE_TIMEOUT_SECONDS = 15.0


class AiohttpBridgeSocket:
    """Thin adapter exposing text/binary receive and JSON send to the session."""

    def __init__(self, websocket):
        self._websocket = websocket

    async def send_json(self, payload):
        """Send one JSON text frame."""
        await self._websocket.send_json(payload)

    async def receive(self):
        """Return the next text string or binary bytes; ``None`` when closed."""
        while True:
            message = await self._websocket.receive()
            if message.type == WSMsgType.TEXT:
                return message.data
            if message.type == WSMsgType.BINARY:
                return message.data
            if message.type in (WSMsgType.PING, WSMsgType.PONG):
                continue
            if message.type in (
                WSMsgType.CLOSE,
                WSMsgType.CLOSED,
                WSMsgType.CLOSING,
                WSMsgType.ERROR,
            ):
                return None

    async def close(self):
        """Close the underlying WebSocket, ignoring already-closed errors."""
        try:
            await self._websocket.close()
        except Exception:
            pass


class BridgeSession:
    """One bridge connection handling replies and server-pushed recording frames."""

    def __init__(self, socket):
        self.socket = socket
        self.manager = None
        self._send_lock = asyncio.Lock()
        self._pending = {}
        self._fatal_error = None
        self._closing = False

    def attach_manager(self, manager):
        """Attach the recording manager receiving inbound control/binary frames."""
        self.manager = manager

    def fatal(self, error):
        """Mark the session broken, fail pending waits and close the socket."""
        if self._fatal_error is None:
            self._fatal_error = error
        self._fail_pending(error)
        if not self._closing:
            self._closing = True
            try:
                asyncio.create_task(self._close_socket())
            except RuntimeError:
                pass

    async def _close_socket(self):
        close = getattr(self.socket, "close", None)
        if close is None:
            return
        try:
            await close()
        except Exception:
            pass

    def _fail_pending(self, error):
        for _revision, future in list(self._pending.values()):
            if not future.done():
                future.set_exception(error)

    async def send_json(self, payload):
        """Serialize one JSON write with a bounded timeout."""
        async with self._send_lock:
            try:
                await asyncio.wait_for(self.socket.send_json(payload), SEND_TIMEOUT_SECONDS)
            except asyncio.CancelledError:
                raise
            except Exception as error:
                self.fatal(error)
                raise

    async def exchange(self, payload, expected_type, revision=None, timeout=EXCHANGE_TIMEOUT_SECONDS):
        """Send one bounded frame and wait for its matching server reply."""
        if expected_type in self._pending:
            raise RuntimeError("RockServer bridge pending exchange conflict")
        loop = asyncio.get_running_loop()
        future = loop.create_future()
        self._pending[expected_type] = (revision, future)
        try:
            await self.send_json(payload)
            return await asyncio.wait_for(future, timeout)
        finally:
            current = self._pending.get(expected_type)
            if current is not None and current[1] is future:
                del self._pending[expected_type]
            if future.done() and not future.cancelled():
                try:
                    future.exception()
                except (asyncio.CancelledError, Exception):
                    pass

    def _resolve(self, expected_type, data):
        entry = self._pending.get(expected_type)
        if entry is None:
            return
        revision, future = entry
        if future.done():
            return
        if expected_type == "integration.ack" and revision is not None:
            if data.get("revision") != revision:
                future.set_exception(RuntimeError("RockServer bridge revision mismatch"))
                return
        future.set_result(data)

    def _dispatch_text(self, raw):
        if not isinstance(raw, str):
            return
        try:
            data = json.loads(raw)
        except (TypeError, ValueError):
            return
        if not isinstance(data, dict):
            return
        kind = data.get("type")
        if kind in ("integration.welcome", "integration.ack", "integration.heartbeat"):
            self._resolve(kind, data)
            return
        manager = self.manager
        if manager is None:
            return
        if kind == "recording.settings":
            manager.handle_settings(data)
        elif kind == "recording.start":
            manager.handle_start(data)
        elif kind == "recording.finish":
            manager.handle_finish(data)
        elif kind == "recording.commit":
            manager.handle_commit(data)
        elif kind == "recording.discard":
            manager.handle_discard(data)

    def _dispatch_binary(self, raw):
        if self.manager is not None:
            self.manager.handle_binary(raw)

    async def read_loop(self):
        """Read and dispatch frames until close, error or cancellation."""
        try:
            while True:
                raw = await self.socket.receive()
                if raw is None:
                    raise self._fatal_error or ConnectionError("RockServer bridge socket closed")
                try:
                    if isinstance(raw, (bytes, bytearray, memoryview)):
                        self._dispatch_binary(raw)
                    elif isinstance(raw, str):
                        self._dispatch_text(raw)
                except asyncio.CancelledError:
                    raise
                except Exception as error:
                    _LOGGER.warning(
                        "RockServer bridge frame handling failed (%s)", type(error).__name__
                    )
        except asyncio.CancelledError:
            raise
        except Exception as error:
            self._fail_pending(error)
            raise
        finally:
            manager = self.manager
            begin_closing = getattr(manager, "begin_closing", None)
            if begin_closing is not None:
                begin_closing()
