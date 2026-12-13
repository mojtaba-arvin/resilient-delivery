"""Synchronous, dependency-free resilient HTTP client."""

from __future__ import annotations

import ipaddress
import math
import socket
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass
from typing import Callable, Mapping

_RETRYABLE = frozenset({408, 425, 429, 500, 502, 503, 504})
_SAFE_METHODS = frozenset({"GET", "HEAD", "OPTIONS", "PUT", "DELETE"})


@dataclass(frozen=True)
class HttpResponse:
    status: int
    headers: Mapping[str, str]
    body: bytes
    url: str


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def _normalize_origin(value: str, name: str) -> str:
    if not isinstance(value, str) or not value:
        raise TypeError(f"{name} must be an absolute HTTP(S) origin")
    parsed = urllib.parse.urlsplit(value)
    if parsed.scheme not in {"http", "https"} or not parsed.hostname:
        raise ValueError(f"{name} must be an absolute HTTP(S) origin")
    if parsed.username is not None or parsed.password is not None:
        raise ValueError(f"{name} must not contain credentials")
    if parsed.path not in {"", "/"} or parsed.query or parsed.fragment:
        raise ValueError(f"{name} must contain only an origin")
    host = parsed.hostname.lower()
    is_loopback = host == "localhost"
    if not is_loopback:
        try:
            is_loopback = ipaddress.ip_address(host).is_loopback
        except ValueError:
            is_loopback = False
    if parsed.scheme != "https" and not is_loopback:
        raise ValueError("Non-local service origins must use HTTPS")
    try:
        port = parsed.port
    except ValueError as exc:
        raise ValueError(f"{name} has an invalid port") from exc
    host = parsed.hostname.lower()
    authority = f"[{host}]" if ":" in host else host
    if port is not None:
        authority = f"{authority}:{port}"
    return f"{parsed.scheme}://{authority}"


class ResilientClient:
    """Try only explicitly configured origins; never discover or infer endpoints."""

    def __init__(
        self,
        primary_origin: str,
        fallback_origins: tuple[str, ...] | list[str] = (),
        *,
        max_attempts: int | None = None,
        timeout: float = 5.0,
        retry_delay: float = 0.1,
        opener=None,
        sleep: Callable[[float], None] = time.sleep,
    ) -> None:
        if not isinstance(fallback_origins, (tuple, list)):
            raise TypeError("fallback_origins must be a list or tuple")
        origins = list(dict.fromkeys([
            _normalize_origin(primary_origin, "primary_origin"),
            *(_normalize_origin(item, f"fallback_origins[{index}]")
              for index, item in enumerate(fallback_origins)),
        ]))
        if max_attempts is not None and (
            isinstance(max_attempts, bool)
            or not isinstance(max_attempts, int)
            or max_attempts < 1
        ):
            raise ValueError("max_attempts must be a positive integer")
        if isinstance(timeout, bool) or not isinstance(timeout, (int, float)) or not math.isfinite(timeout) or timeout <= 0:
            raise ValueError("timeout must be a positive finite number")
        if isinstance(retry_delay, bool) or not isinstance(retry_delay, (int, float)) or not math.isfinite(retry_delay) or retry_delay < 0:
            raise ValueError("retry_delay must be a finite non-negative number")
        self._origins = origins
        self._attempts = min(max_attempts or len(origins), len(origins))
        self._timeout = timeout
        self._retry_delay = retry_delay
        self._opener = opener or urllib.request.build_opener(_NoRedirect())
        self._sleep = sleep

    def request(
        self,
        path: str,
        *,
        method: str = "GET",
        headers: Mapping[str, str] | None = None,
        body: bytes | bytearray | memoryview | str | None = None,
    ) -> HttpResponse:
        if not isinstance(path, str) or not path:
            raise TypeError("path must be a non-empty string")
        if not isinstance(method, str) or not method:
            raise TypeError("method must be a non-empty string")
        if headers is not None and not isinstance(headers, Mapping):
            raise TypeError("headers must be a mapping")
        method = method.upper()
        request_headers = dict(headers or {})
        idempotency_key = next(
            (value for key, value in request_headers.items()
             if key.lower() == "idempotency-key"),
            None,
        )
        safe = method in _SAFE_METHODS or (
            isinstance(idempotency_key, str) and bool(idempotency_key.strip())
        )
        if self._attempts > 1 and not safe:
            raise ValueError("Retries for non-idempotent requests require a non-empty Idempotency-Key")
        replayable = body is None or isinstance(body, (bytes, bytearray, memoryview, str))
        if body is not None and not replayable and self._attempts > 1:
            raise ValueError("Retrying non-replayable request bodies is not supported")
        if body is not None and not replayable:
            raise TypeError("body must be bytes, bytearray, memoryview, or str")
        payload = body.encode() if isinstance(body, str) else (bytes(body) if body is not None else None)

        last_error: BaseException | None = None
        for index, origin in enumerate(self._origins[: self._attempts]):
            target = urllib.parse.urljoin(origin + "/", path)
            parsed = urllib.parse.urlsplit(target)
            if f"{parsed.scheme}://{parsed.netloc}".lower() != origin.lower():
                raise ValueError("Request path escaped configured origin")
            if parsed.username is not None or parsed.password is not None:
                raise ValueError("Request URL credentials are not allowed")
            request = urllib.request.Request(
                target, data=payload, headers=request_headers, method=method
            )
            try:
                try:
                    response = self._opener.open(request, timeout=self._timeout)
                except urllib.error.HTTPError as error:
                    response = error
                result = HttpResponse(
                    status=response.code,
                    headers=dict(response.headers.items()),
                    body=response.read(),
                    url=target,
                )
                if result.status not in _RETRYABLE or index == self._attempts - 1:
                    return result
                last_error = RuntimeError(f"retryable HTTP status {result.status}")
            except (urllib.error.URLError, TimeoutError, socket.timeout, OSError) as error:
                last_error = error
                if index == self._attempts - 1:
                    raise
            if index < self._attempts - 1:
                self._sleep(min(self._retry_delay * (2 ** index), 1.0))
        if last_error is not None:
            raise last_error
        raise RuntimeError("request failed without a response")

    def get(self, path: str, *, headers: Mapping[str, str] | None = None) -> HttpResponse:
        return self.request(path, method="GET", headers=headers)


def create_client(primary_origin: str, fallback_origins=(), **options) -> ResilientClient:
    """Construct a client with an explicit primary origin and optional fallbacks."""
    return ResilientClient(primary_origin, fallback_origins, **options)
