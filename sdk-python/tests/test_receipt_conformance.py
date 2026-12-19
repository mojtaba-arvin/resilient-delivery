import json
import re
import unittest
from pathlib import Path

SUITE_PATH = Path(__file__).resolve().parents[2] / "spec" / "conformance" / "v1.1" / "cases.json"
SUITE = json.loads(SUITE_PATH.read_text(encoding="utf-8"))
TRACEPARENT = re.compile(r"^00-(?!0{32}-)[0-9a-f]{32}-(?!0{16}-)[0-9a-f]{16}-[0-9a-f]{2}$")
TRACESTATE_KEY = re.compile(r"^[a-z0-9][a-z0-9_*/@-]{0,255}$")
TRACESTATE_VALUE = re.compile(r"^[\x20-\x2B\x2D-\x3C\x3E-\x7E]{0,255}[\x21-\x2B\x2D-\x3C\x3E-\x7E]$")


def receipt(changes):
    return {**SUITE["base"], **changes}


def reject_unknown_fields(value):
    unknown = set(value) - set(SUITE["base"])
    if unknown:
        raise ValueError("unknown receipt fields: " + ", ".join(sorted(unknown)))


def apply_receipt(current, incoming):
    immutable = ("schema_version", "operation_id", "tenant_id", "producer_id", "consumer_id", "destination_ref", "created_at", "expires_at", "correlation_id", "traceparent", "tracestate")
    if any(current.get(key) != incoming.get(key) for key in immutable):
        return "invalid"
    if incoming["revision"] < current["revision"]:
        return "stale"
    if incoming["revision"] == current["revision"]:
        if incoming == current:
            return "duplicate"
        return "conflict"
    if incoming["revision"] != current["revision"] + 1:
        raise ValueError("revision must advance by one")
    if incoming["updated_at"] <= current["updated_at"]:
        return "invalid"
    if current["status"] in {"delivered", "failed", "expired"}:
        raise ValueError("terminal receipt")
    allowed = {
        "queued": {"attempted", "failed", "expired"},
        "attempted": {"attempted", "accepted", "delivered", "failed", "expired"},
        "accepted": {"delivered", "failed", "expired"},
    }
    if incoming["status"] not in allowed.get(current["status"], set()):
        raise ValueError("illegal transition")
    if current["status"] == "queued" and incoming["status"] == "attempted":
        if incoming["attempt_count"] != 1 or incoming["retry_count"] != 0:
            raise ValueError("invalid first attempt counters")
    if current["status"] == "attempted" and incoming["status"] == "attempted":
        if incoming["attempt_count"] != current["attempt_count"] + 1 or incoming["retry_count"] != current["retry_count"] + 1:
            raise ValueError("invalid retry counters")
    return "applied"


def valid_tracestate(value):
    if not isinstance(value, str) or len(value) > 512:
        return False
    if value == "":
        return True
    members = value.split(",")
    if len(members) > 32:
        return False
    seen = set()
    for raw in members:
        member = raw.strip(" \t")
        if not member:
            continue
        if member.count("=") != 1:
            return False
        key, entry_value = member.split("=", 1)
        if not TRACESTATE_KEY.fullmatch(key) or key in seen:
            return False
        if not 1 <= len(entry_value) <= 256 or not TRACESTATE_VALUE.fullmatch(entry_value):
            return False
        seen.add(key)
    return True

class ReceiptConformanceTests(unittest.TestCase):
    def test_shared_receipt_revision_vectors(self):
        for vector in SUITE["cases"]:
            with self.subTest(case=vector["id"]):
                self.assertEqual(
                    apply_receipt(receipt(vector["current"]), receipt(vector["incoming"])),
                    vector["expected"],
                )

    def test_trace_context_and_payload_privacy(self):
        self.assertRegex(SUITE["base"]["traceparent"], TRACEPARENT)
        for flags in ("00", "01", "02", "03", "ff"):
            self.assertRegex(SUITE["base"]["traceparent"][:-2] + flags, TRACEPARENT)
        self.assertNotRegex(SUITE["base"]["traceparent"][:-2] + "0G", TRACEPARENT)
        for flags in ("00", "01", "02", "03", "ff"):
            candidate = SUITE["base"]["traceparent"][:-2] + flags
            self.assertRegex(candidate, TRACEPARENT)
        self.assertNotRegex(SUITE["base"]["traceparent"][:-2] + "0G", TRACEPARENT)
        self.assertTrue(valid_tracestate(SUITE["base"]["tracestate"]))
        self.assertTrue(valid_tracestate(""))
        self.assertTrue(valid_tracestate(", vendor=value , ,rojo=next"))
        self.assertFalse(valid_tracestate(SUITE["invalid"]["tracestate"]))
        self.assertFalse(valid_tracestate("Vendor=value"))
        self.assertFalse(valid_tracestate("vendor=bad,value"))
        self.assertFalse(valid_tracestate("vendor=bad\tvalue"))
        self.assertFalse(valid_tracestate("vendor=é"))
        self.assertFalse(valid_tracestate(",".join(f"v{i}=x" for i in range(33))))
        self.assertFalse(valid_tracestate("v=x" * 171))
        self.assertNotRegex(SUITE["invalid"]["traceparent"], TRACEPARENT)
        self.assertNotIn("payload", SUITE["base"])
        unsafe = {**SUITE["base"], SUITE["invalid"]["unknownField"]: "must-not-be-captured"}
        with self.assertRaisesRegex(ValueError, "unknown receipt fields"):
            reject_unknown_fields(unsafe)
        reject_unknown_fields(SUITE["base"])

if __name__ == "__main__":
    unittest.main()
