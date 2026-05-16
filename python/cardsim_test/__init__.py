"""Python client for the cardsim scripting socket.

Usage::

    from cardsim_test import connect

    with connect(port=9123) as sim:
        sim.type_text("hi cardputer\\n")
        sim.imu_set(accel=(0.0, 0.0, 9.81))
        sim.btn_tap()
        led = sim.led_get()  # {'rgb': [r, g, b]}

The simulator must be started with ``--script-port=<port>``.
"""

from __future__ import annotations

import contextlib
import json
import socket
import subprocess
import time
from typing import Any, Iterator, Optional, Sequence

__all__ = [
    "CardsimClient",
    "CardsimError",
    "connect",
    "spawn",
]


class CardsimError(RuntimeError):
    """Raised when the simulator rejects a command or the socket fails."""


class CardsimClient:
    """Synchronous client for the line-delimited JSON-RPC scripting socket."""

    def __init__(
        self,
        host: str = "127.0.0.1",
        port: int = 9123,
        timeout: float = 5.0,
    ) -> None:
        self.host = host
        self.port = port
        self.timeout = timeout
        self._sock: Optional[socket.socket] = None
        self._file = None

    # ------------------------------------------------------------ lifecycle

    def connect(self) -> "CardsimClient":
        sock = socket.create_connection((self.host, self.port), timeout=self.timeout)
        sock.settimeout(self.timeout)
        self._sock = sock
        self._file = sock.makefile("rwb", buffering=0)
        return self

    def close(self) -> None:
        if self._file is not None:
            try:
                self._file.close()
            except OSError:
                pass
            self._file = None
        if self._sock is not None:
            try:
                self._sock.close()
            except OSError:
                pass
            self._sock = None

    def __enter__(self) -> "CardsimClient":
        return self.connect()

    def __exit__(self, *_: object) -> None:
        self.close()

    # ----------------------------------------------------------------- io

    def _call(self, cmd: str, **params: Any) -> Any:
        if self._file is None:
            raise CardsimError("not connected")
        payload = {"cmd": cmd, **{k: v for k, v in params.items() if v is not None}}
        line = (json.dumps(payload) + "\n").encode("utf-8")
        self._file.write(line)
        try:
            response = self._file.readline()
        except OSError as e:
            raise CardsimError(f"socket read failed: {e}") from e
        if not response:
            raise CardsimError("connection closed by simulator")
        try:
            parsed = json.loads(response.decode("utf-8"))
        except ValueError as e:
            raise CardsimError(f"non-JSON response: {response!r}") from e
        if not parsed.get("ok", False):
            raise CardsimError(parsed.get("error", "unknown error"))
        return parsed.get("data")

    # ---------------------------------------------------------- commands

    def ping(self) -> None:
        self._call("ping")

    def type_text(self, text: str) -> None:
        self._call("key.type", text=text)

    def btn_tap(self) -> None:
        self._call("btn.tap")

    def led_get(self) -> dict:
        return self._call("led.get")

    def imu_set(
        self,
        accel: Optional[Sequence[float]] = None,
        gyro: Optional[Sequence[float]] = None,
        temperature: Optional[float] = None,
    ) -> None:
        self._call(
            "imu.set",
            accel=list(accel) if accel is not None else None,
            gyro=list(gyro) if gyro is not None else None,
            temperature=temperature,
        )

    def imu_get(self) -> dict:
        return self._call("imu.get")

    def jack_set(self, inserted: bool) -> None:
        self._call("jack.set", inserted=inserted)

    def wifi_set(
        self,
        connected: Optional[bool] = None,
        ssid: Optional[str] = None,
        ip: Optional[str] = None,
        signal_dbm: Optional[int] = None,
    ) -> None:
        self._call(
            "wifi.set",
            connected=connected,
            ssid=ssid,
            ip=ip,
            signal_dbm=signal_dbm,
        )

    def wifi_get(self) -> dict:
        return self._call("wifi.get")


@contextlib.contextmanager
def connect(
    host: str = "127.0.0.1",
    port: int = 9123,
    timeout: float = 5.0,
    attempts: int = 30,
    backoff: float = 0.1,
) -> Iterator[CardsimClient]:
    """Open a connection with retries — handy right after spawning cardsim."""
    last: Optional[BaseException] = None
    for _ in range(max(attempts, 1)):
        try:
            client = CardsimClient(host, port, timeout)
            client.connect()
        except (ConnectionRefusedError, OSError) as e:
            last = e
            time.sleep(backoff)
            continue
        try:
            yield client
        finally:
            client.close()
        return
    raise CardsimError(f"could not connect to {host}:{port}: {last}")


@contextlib.contextmanager
def spawn(
    binary: str = "target/debug/cardsim",
    args: Optional[Sequence[str]] = None,
    port: int = 9123,
    extra_env: Optional[dict] = None,
) -> Iterator[CardsimClient]:
    """Launch cardsim as a subprocess and connect to its scripting socket.

    The simulator is killed when the context exits.
    """
    full_args = [binary, f"--script-port={port}"]
    if args:
        full_args.extend(args)
    env = None
    if extra_env is not None:
        import os
        env = {**os.environ, **extra_env}
    proc = subprocess.Popen(full_args, env=env)
    try:
        with connect(port=port) as client:
            yield client
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)
