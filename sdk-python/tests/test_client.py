import json
import urllib.error
import unittest
from pathlib import Path

from resilient_delivery import HttpResponse, ResilientClient

TRANSPORT_SUITE = json.loads((Path(__file__).resolve().parents[2] / "spec" / "conformance" / "v1.2" / "transport.json").read_text(encoding="utf-8"))


class FakeResponse:
    def __init__(self, status=200, body=b"ok", headers=None):
        self.code = status
        self.headers = headers or {}
        self._body = body

    def read(self):
        return self._body


class FakeOpener:
    def __init__(self, outcomes):
        self.outcomes = list(outcomes)
        self.requests = []

    def open(self, request, timeout):
        self.requests.append((request, timeout))
        outcome = self.outcomes.pop(0)
        if isinstance(outcome, BaseException):
            raise outcome
        return outcome


class ClientTests(unittest.TestCase):
    def test_explicit_fallback_after_retryable_status(self):
        opener = FakeOpener([FakeResponse(503), FakeResponse(200)])
        client = ResilientClient(
            "https://primary.example", ["https://backup.example"],
            opener=opener, retry_delay=0, sleep=lambda _: None,
        )
        response = client.get("/v1/items")
        self.assertEqual(response.status, 200)
        self.assertEqual(
            [request.full_url for request, _ in opener.requests],
            ["https://primary.example/v1/items", "https://backup.example/v1/items"],
        )

    def test_only_configured_origins_are_used(self):
        opener = FakeOpener([FakeResponse(503), FakeResponse(200)])
        client = ResilientClient(
            "https://primary.example", ["https://backup.example"],
            opener=opener, retry_delay=0, sleep=lambda _: None,
        )
        client.get("/health")
        self.assertEqual(len(opener.requests), 2)

    def test_rejects_non_idempotent_retry_without_key(self):
        client = ResilientClient(
            "https://primary.example", ["https://backup.example"],
            opener=FakeOpener([]),
        )
        with self.assertRaisesRegex(ValueError, "Idempotency-Key"):
            client.request("/orders", method="POST", body=b"{}")

    def test_allows_post_retry_with_nonempty_idempotency_key(self):
        opener = FakeOpener([FakeResponse(503), FakeResponse(202)])
        client = ResilientClient(
            "https://primary.example", ["https://backup.example"],
            opener=opener, retry_delay=0, sleep=lambda _: None,
        )
        response = client.request(
            "/orders", method="POST", headers={"Idempotency-Key": "order-1"}, body=b"{}"
        )
        self.assertEqual(response.status, 202)
        self.assertEqual(opener.requests[0][0].data, opener.requests[1][0].data)

    def test_rejects_non_replayable_body(self):
        client = ResilientClient(
            "https://primary.example", ["https://backup.example"],
            opener=FakeOpener([]),
        )
        with self.assertRaisesRegex(ValueError, "non-replayable"):
            client.request("/upload", method="POST",
                           headers={"Idempotency-Key": "upload-1"}, body=object())

    def test_rejects_origin_escape(self):
        opener = FakeOpener([])
        client = ResilientClient("https://primary.example", opener=opener)
        with self.assertRaisesRegex(ValueError, "escaped configured origin"):
            client.get("https://attacker.example/collect")
        self.assertEqual(opener.requests, [])

    def test_rejects_credentials_and_non_https_remote_origins(self):
        with self.assertRaisesRegex(ValueError, "credentials"):
            ResilientClient("https://user:pass@primary.example")
        with self.assertRaisesRegex(ValueError, "HTTPS"):
            ResilientClient("http://api.example")

    def test_redirect_is_returned_without_following(self):
        opener = FakeOpener([FakeResponse(302, headers={"Location": "https://attacker.example"})])
        client = ResilientClient("https://primary.example", opener=opener)
        response = client.get("/private")
        self.assertEqual(response.status, 302)
        self.assertEqual(len(opener.requests), 1)

    def test_terminal_application_response_does_not_fail_over(self):
        opener = FakeOpener([FakeResponse(400)])
        client = ResilientClient(
            "https://primary.example", ["https://backup.example"], opener=opener
        )
        self.assertEqual(client.get("/items").status, 400)
        self.assertEqual(len(opener.requests), 1)

    def test_timeout_is_bounded_and_transport_failure_can_fail_over(self):
        opener = FakeOpener([TimeoutError("deadline"), FakeResponse(200)])
        client = ResilientClient(
            "https://primary.example", ["https://backup.example"],
            timeout=2, opener=opener, retry_delay=0, sleep=lambda _: None,
        )
        response = client.get("/health")
        self.assertEqual(response.status, 200)
        self.assertEqual([timeout for _, timeout in opener.requests], [2, 2])

    def test_retryable_http_error_is_treated_as_response(self):
        error = urllib.error.HTTPError(
            "https://primary.example/x", 503, "unavailable", {}, None
        )
        opener = FakeOpener([error, FakeResponse(200)])
        client = ResilientClient(
            "https://primary.example", ["https://backup.example"],
            opener=opener, retry_delay=0, sleep=lambda _: None,
        )
        self.assertEqual(client.get("/x").status, 200)


    def test_shared_v12_retryable_http_status_matrix(self):
        for status in TRANSPORT_SUITE["transport"]["retryableHttpStatuses"]:
            with self.subTest(status=status):
                opener = FakeOpener([
                    FakeResponse(status),
                    FakeResponse(TRANSPORT_SUITE["transport"]["successStatus"]),
                ])
                client = ResilientClient(
                    "https://primary.example",
                    ["https://backup.example"],
                    max_attempts=TRANSPORT_SUITE["transport"]["attempts"],
                    opener=opener,
                    retry_delay=0,
                    sleep=lambda _: None,
                )
                response = client.get("/v1/conformance")
                self.assertEqual(response.status, TRANSPORT_SUITE["transport"]["successStatus"])
                self.assertEqual(len(opener.requests), 2)

    def test_shared_v12_terminal_http_statuses_do_not_fail_over(self):
        for status in TRANSPORT_SUITE["transport"]["terminalHttpStatuses"]:
            with self.subTest(status=status):
                opener = FakeOpener([FakeResponse(status)])
                client = ResilientClient(
                    "https://primary.example",
                    ["https://backup.example"],
                    max_attempts=TRANSPORT_SUITE["transport"]["attempts"],
                    opener=opener,
                    retry_delay=0,
                    sleep=lambda _: None,
                )
                self.assertEqual(client.get("/v1/conformance").status, status)
                self.assertEqual(len(opener.requests), 1)


    def test_shared_v12_idempotent_post_retry_matrix(self):
        for status in TRANSPORT_SUITE["transport"]["retryableHttpStatuses"]:
            with self.subTest(status=status):
                opener = FakeOpener([
                    FakeResponse(status),
                    FakeResponse(TRANSPORT_SUITE["transport"]["successStatus"]),
                ])
                client = ResilientClient(
                    "https://primary.example",
                    ["https://backup.example"],
                    max_attempts=TRANSPORT_SUITE["transport"]["attempts"],
                    opener=opener,
                    retry_delay=0,
                    sleep=lambda _: None,
                )
                response = client.request(
                    "/v1/conformance",
                    method="POST",
                    headers={"Idempotency-Key": TRANSPORT_SUITE["transport"]["idempotencyKey"]},
                    body="{}",
                )
                self.assertEqual(response.status, TRANSPORT_SUITE["transport"]["successStatus"])
                self.assertEqual(len(opener.requests), 2)

    def test_w3c_trace_context_headers_survive_fallback_retry(self):
        trace = TRANSPORT_SUITE["transport"]["traceContext"]
        opener = FakeOpener([
            FakeResponse(503),
            FakeResponse(TRANSPORT_SUITE["transport"]["successStatus"]),
        ])
        client = ResilientClient(
            "https://primary.example",
            ["https://backup.example"],
            max_attempts=TRANSPORT_SUITE["transport"]["attempts"],
            opener=opener,
            retry_delay=0,
            sleep=lambda _: None,
        )
        client.get(
            "/v1/conformance",
            headers={
                "traceparent": trace["traceparent"],
                "tracestate": trace["tracestate"],
                "x-correlation-id": TRANSPORT_SUITE["transport"]["correlationId"],
            },
        )
        self.assertEqual(len(opener.requests), 2)
        for request, _ in opener.requests:
            self.assertEqual(request.get_header("Traceparent"), trace["traceparent"])
            self.assertEqual(request.get_header("Tracestate"), trace["tracestate"])
            self.assertEqual(
                request.get_header("X-correlation-id"),
                TRANSPORT_SUITE["transport"]["correlationId"],
            )


if __name__ == "__main__":
    unittest.main()
