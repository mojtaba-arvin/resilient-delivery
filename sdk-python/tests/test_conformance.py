import json
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from resilient_delivery import ResilientClient
from test_client import FakeOpener, FakeResponse

SPEC_PATH = Path(__file__).resolve().parents[2] / "spec" / "conformance" / "v1" / "cases.json"
SPEC = json.loads(SPEC_PATH.read_text(encoding="utf-8"))


def shared_case(case_id):
    case = next((item for item in SPEC["cases"] if item["id"] == case_id), None)
    if case is None or "python" not in case["appliesTo"]:
        raise AssertionError(f"Missing Python conformance case: {case_id}")
    return case


class SharedConformanceTests(unittest.TestCase):
    def test_origin_unlisted(self):
        case = shared_case("origin.unlisted")
        opener = FakeOpener([])
        client = ResilientClient("https://api.example.test", opener=opener)
        with self.assertRaisesRegex(ValueError, "escaped configured origin"):
            client.get(case["input"]["url"])
        self.assertEqual(len(opener.requests), case["expected"]["maxNetworkCalls"])

    def test_origin_remote_http(self):
        case = shared_case("origin.remote_http")
        with self.assertRaisesRegex(ValueError, "HTTPS"):
            ResilientClient(case["input"]["origin"])

    def test_origin_loopback_http(self):
        case = shared_case("origin.loopback_http")
        client = ResilientClient(case["input"]["origin"])
        self.assertIsNotNone(client)
        self.assertIsNotNone(ResilientClient(case["input"]["ipv6LoopbackOrigin"]))
        self.assertIsNotNone(ResilientClient(case["input"]["alternateIPv4LoopbackOrigin"]))

    def test_safe_put_and_delete_fail_over(self):
        case = shared_case("retry.idempotent_methods")
        for method in case["input"]["methods"]:
            opener = FakeOpener([
                FakeResponse(case["input"]["firstStatus"]),
                FakeResponse(case["expected"]["terminalStatus"]),
            ])
            client = ResilientClient(
                "https://primary.example.test",
                ["https://backup.example.test"],
                opener=opener,
                retry_delay=0,
                sleep=lambda _: None,
            )
            response = client.request("/v1/items/1", method=method)
            self.assertEqual(response.status, case["expected"]["terminalStatus"])
            self.assertEqual(len(opener.requests), case["expected"]["attempts"])
            self.assertEqual([request.get_method() for request, _ in opener.requests], [method, method])

    def test_post_without_key_is_never_replayed(self):
        case = shared_case("retry.post_without_key")
        self.assertTrue(case["runtimeExpectations"]["python"]["preflightReject"])
        opener = FakeOpener([])
        client = ResilientClient(
            "https://primary.example.test",
            ["https://backup.example.test"],
            opener=opener,
        )
        with self.assertRaisesRegex(ValueError, "Idempotency-Key"):
            client.request("/v1/orders", method=case["input"]["method"], headers={"Idempotency-Key": case["input"]["key"]}, body=b"{}")
        self.assertEqual(len(opener.requests), case["runtimeExpectations"]["python"]["networkCalls"])

    def test_post_with_key_replays_identical_body_and_key(self):
        case = shared_case("retry.post_with_key")
        opener = FakeOpener([
            FakeResponse(case["input"]["firstStatus"]),
            FakeResponse(case["expected"]["terminalStatus"]),
        ])
        client = ResilientClient(
            "https://primary.example.test",
            ["https://backup.example.test"],
            opener=opener,
            retry_delay=0,
            sleep=lambda _: None,
        )
        response = client.request(
            "/v1/orders",
            method=case["input"]["method"],
            headers={"Idempotency-Key": case["input"]["key"]},
            body=case["input"]["body"],
        )
        self.assertEqual(response.status, case["expected"]["terminalStatus"])
        self.assertEqual(len(opener.requests), case["expected"]["attempts"])
        self.assertEqual([request.data for request, _ in opener.requests], [case["input"]["body"].encode()] * 2)
        self.assertEqual([request.get_header("Idempotency-key") for request, _ in opener.requests], [case["input"]["key"]] * 2)

    def test_streaming_body_is_not_replayed(self):
        case = shared_case("retry.streaming_body")
        self.assertTrue(case["runtimeExpectations"]["python"]["preflightReject"])
        opener = FakeOpener([])
        client = ResilientClient(
            "https://primary.example.test",
            ["https://backup.example.test"],
            opener=opener,
        )
        with self.assertRaisesRegex(ValueError, "non-replayable"):
            client.request(
                "/v1/upload",
                method=case["input"]["method"],
                headers={"Idempotency-Key": case["input"]["key"]},
                body=object(),
            )
        self.assertEqual(len(opener.requests), case["runtimeExpectations"]["python"]["networkCalls"])

    def test_timeout_per_attempt_allows_fallback(self):
        case = shared_case("timeout.per_attempt")
        opener = FakeOpener([
            TimeoutError("controlled timeout"),
            FakeResponse(case["expected"]["terminalStatus"]),
        ])
        client = ResilientClient(
            "https://primary.example.test",
            ["https://backup.example.test"],
            timeout=case["input"]["timeoutMs"] / 1000,
            opener=opener,
            retry_delay=0,
            sleep=lambda _: None,
        )
        response = client.get("/health")
        self.assertEqual(response.status, case["expected"]["terminalStatus"])
        self.assertEqual(len(opener.requests), case["expected"]["attempts"])
        self.assertTrue(all(timeout == case["input"]["timeoutMs"] / 1000 for _, timeout in opener.requests))

    def test_redirect_is_returned_without_following(self):
        case = shared_case("redirect.no_follow")
        destination_calls = []

        class DestinationHandler(BaseHTTPRequestHandler):
            def do_GET(self):
                destination_calls.append(self.path)
                self.send_response(200)
                self.end_headers()

            def log_message(self, *_args):
                pass

        destination = ThreadingHTTPServer(("127.0.0.1", 0), DestinationHandler)
        destination_thread = threading.Thread(target=destination.serve_forever, daemon=True)
        destination_thread.start()

        class SourceHandler(BaseHTTPRequestHandler):
            def do_GET(self):
                self.send_response(case["input"]["status"])
                self.send_header("Location", f"http://127.0.0.1:{destination.server_port}/private")
                self.end_headers()

            def log_message(self, *_args):
                pass

        source = ThreadingHTTPServer(("127.0.0.1", 0), SourceHandler)
        source_thread = threading.Thread(target=source.serve_forever, daemon=True)
        source_thread.start()
        try:
            client = ResilientClient(f"http://127.0.0.1:{source.server_port}")
            response = client.get("/private")
            self.assertEqual(response.status, case["expected"]["terminalStatus"])
            self.assertEqual(len(destination_calls), case["expected"]["destinationCalls"])
        finally:
            source.shutdown()
            destination.shutdown()
            source.server_close()
            destination.server_close()
            source_thread.join(timeout=1)
            destination_thread.join(timeout=1)


if __name__ == "__main__":
    unittest.main()
