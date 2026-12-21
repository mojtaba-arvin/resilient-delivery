import json
import re
import unittest
from datetime import datetime, timezone
from pathlib import Path

SUITE_PATH = Path(__file__).resolve().parents[2] / "spec" / "conformance" / "v1.2" / "receipt.json"
SUITE = json.loads(SUITE_PATH.read_text(encoding="utf-8"))
TRACEPARENT = re.compile(r"^00-(?!0{32}-)[0-9a-f]{32}-(?!0{16}-)[0-9a-f]{16}-[0-9a-f]{2}$")
TRACESTATE_KEY = re.compile(r"^[a-z0-9][a-z0-9_*/@-]{0,255}$")
TRACESTATE_VALUE = re.compile(r"^[\x20-\x2B\x2D-\x3C\x3E-\x7E]{0,255}[\x21-\x2B\x2D-\x3C\x3E-\x7E]$")
IDENTIFIER = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$")
FAILURE_CODE = re.compile(r"^[A-Z][A-Z0-9_]{0,63}$")
FAILURE_CATEGORIES = {
    "transport", "authentication", "authorization", "validation",
    "throttling", "storage", "consumer", "expiry", "unknown",
}
STATES = {"queued", "attempted", "accepted", "delivered", "failed", "expired"}
TERMINAL = {"delivered", "failed", "expired"}
REQUIRED = {
    "schema_version", "revision", "operation_id", "tenant_id", "producer_id",
    "consumer_id", "destination_ref", "status", "created_at", "updated_at",
    "expires_at", "attempt_count", "retry_count",
}
ALLOWED = REQUIRED | {"correlation_id", "traceparent", "tracestate", "failure"}
IMMUTABLE = (
    "schema_version", "operation_id", "tenant_id", "producer_id", "consumer_id",
    "destination_ref", "created_at", "expires_at", "correlation_id",
    "traceparent", "tracestate",
)
MAX_SAFE_INTEGER = 2**53 - 1


def receipt(changes):
    return {**SUITE["base"], **changes}


def reject_unknown_fields(value):
    unknown = set(value) - ALLOWED
    if unknown:
        raise ValueError("unknown receipt fields: " + ", ".join(sorted(unknown)))


def parse_timestamp(value):
    pattern = r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$"
    if not isinstance(value, str) or not re.fullmatch(pattern, value):
        raise ValueError("invalid timestamp")
    try:
        parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError as error:
        raise ValueError("invalid timestamp") from error
    if parsed.tzinfo is None:
        raise ValueError("timestamp must include a timezone")
    return parsed.astimezone(timezone.utc)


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


def validate_receipt(value):
    if not isinstance(value, dict):
        raise ValueError("receipt must be an object")
    missing = REQUIRED - set(value)
    if missing:
        raise ValueError("missing required fields")
    reject_unknown_fields(value)
    if type(value["schema_version"]) is not int or value["schema_version"] != 1:
        raise ValueError("unsupported schema_version")
    if type(value["revision"]) is not int or not 1 <= value["revision"] <= MAX_SAFE_INTEGER:
        raise ValueError("invalid revision")
    for key in ("operation_id", "tenant_id", "producer_id", "consumer_id", "destination_ref"):
        if not isinstance(value[key], str) or not IDENTIFIER.fullmatch(value[key]):
            raise ValueError("invalid " + key)
    if value["status"] not in STATES:
        raise ValueError("invalid status")
    created_at = parse_timestamp(value["created_at"])
    updated_at = parse_timestamp(value["updated_at"])
    expires_at = parse_timestamp(value["expires_at"])
    if updated_at < created_at:
        raise ValueError("updated_at precedes created_at")
    if expires_at <= created_at:
        raise ValueError("expires_at must follow created_at")
    for key in ("attempt_count", "retry_count"):
        if type(value[key]) is not int or not 0 <= value[key] <= MAX_SAFE_INTEGER:
            raise ValueError("invalid " + key)
    if value["retry_count"] > value["attempt_count"]:
        raise ValueError("invalid retry_count")
    if value["status"] == "queued" and (value["attempt_count"] != 0 or value["retry_count"] != 0):
        raise ValueError("queued receipt cannot have attempts")
    if value["status"] in {"attempted", "accepted", "delivered", "failed"} and value["attempt_count"] < 1:
        raise ValueError("attempted receipt requires an attempt")
    if value["status"] == "failed":
        failure = value.get("failure")
        if not isinstance(failure, dict) or set(failure) != {"category", "code"}:
            raise ValueError("failed receipt requires normalized failure")
        if failure["category"] not in FAILURE_CATEGORIES:
            raise ValueError("invalid failure category")
        if not isinstance(failure["code"], str) or not FAILURE_CODE.fullmatch(failure["code"]):
            raise ValueError("invalid failure code")
    elif "failure" in value:
        raise ValueError("failure is allowed only for failed receipts")
    if "correlation_id" in value and (
        not isinstance(value["correlation_id"], str) or not IDENTIFIER.fullmatch(value["correlation_id"])
    ):
        raise ValueError("invalid correlation_id")
    if "traceparent" in value and (
        not isinstance(value["traceparent"], str) or not TRACEPARENT.fullmatch(value["traceparent"])
    ):
        raise ValueError("invalid traceparent")
    if "tracestate" in value:
        if "traceparent" not in value:
            raise ValueError("tracestate requires traceparent")
        if not valid_tracestate(value["tracestate"]):
            raise ValueError("invalid tracestate")
    return value


def apply_receipt(current, incoming):
    try:
        validate_receipt(current)
        validate_receipt(incoming)
    except ValueError:
        return "invalid"
    if current["operation_id"] != incoming["operation_id"]:
        return "invalid"
    if any(current.get(key) != incoming.get(key) for key in IMMUTABLE):
        return "invalid"
    if incoming["revision"] < current["revision"]:
        return "stale"
    if incoming["revision"] == current["revision"]:
        return "duplicate" if incoming == current else "conflict"
    if incoming["revision"] != current["revision"] + 1:
        return "invalid"
    if parse_timestamp(incoming["updated_at"]) <= parse_timestamp(current["updated_at"]):
        return "invalid"
    if current["status"] in TERMINAL:
        return "invalid"
    allowed = {
        "queued": {"attempted", "failed", "expired"},
        "attempted": {"attempted", "accepted", "delivered", "failed", "expired"},
        "accepted": {"delivered", "failed", "expired"},
    }
    if incoming["status"] not in allowed.get(current["status"], set()):
        return "invalid"
    if incoming["attempt_count"] < current["attempt_count"] or incoming["retry_count"] < current["retry_count"]:
        return "invalid"
    if current["status"] == "queued" and incoming["status"] == "attempted":
        if incoming["attempt_count"] != 1 or incoming["retry_count"] != 0:
            return "invalid"
    if current["status"] == "attempted" and incoming["status"] == "attempted":
        if (
            incoming["attempt_count"] != current["attempt_count"] + 1
            or incoming["retry_count"] != current["retry_count"] + 1
        ):
            return "invalid"
    return "applied"


class ReceiptConformanceTests(unittest.TestCase):
    def test_shared_receipt_revision_vectors(self):
        for vector in SUITE["cases"]:
            with self.subTest(case=vector["id"]):
                self.assertEqual(
                    apply_receipt(receipt(vector["current"]), receipt(vector["incoming"])),
                    vector["expected"],
                )

    def test_v12_receipt_validation_vectors(self):
        for vector in SUITE["validationCases"]:
            with self.subTest(case=vector["id"]):
                if vector["expected"] == "valid":
                    self.assertIs(validate_receipt(vector["receipt"]), vector["receipt"])
                else:
                    with self.assertRaises(ValueError):
                        validate_receipt(vector["receipt"])

    def test_v12_previous_and_current_schema_compatibility(self):
        for vector in SUITE["compatibilityCases"]:
            with self.subTest(case=vector["id"]):
                if vector["expected"] == "valid":
                    self.assertIs(validate_receipt(vector["receipt"]), vector["receipt"])
                else:
                    with self.assertRaises(ValueError):
                        validate_receipt(vector["receipt"])

    def test_trace_context_and_payload_privacy(self):
        self.assertRegex(SUITE["base"]["traceparent"], TRACEPARENT)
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
