package resilientdelivery

import (
	"encoding/json"
	"math"
	"os"
	"path/filepath"
	"reflect"
	"regexp"
	"strings"
	"testing"
	"time"
)

type receiptVector struct {
	ID       string         `json:"id"`
	Current  map[string]any `json:"current"`
	Incoming map[string]any `json:"incoming"`
	Expected string         `json:"expected"`
}

type receiptValidationVector struct {
	ID       string         `json:"id"`
	Receipt  map[string]any `json:"receipt"`
	Expected string         `json:"expected"`
}

type receiptConformanceSuite struct {
	SuiteVersion       string                     `json:"suiteVersion"`
	Base               map[string]any             `json:"base"`
	Cases              []receiptVector            `json:"cases"`
	ValidationCases    []receiptValidationVector  `json:"validationCases"`
	CompatibilityCases []receiptValidationVector  `json:"compatibilityCases"`
	Invalid            map[string]any             `json:"invalid"`
}

func loadReceiptConformanceSuite(t *testing.T) receiptConformanceSuite {
	t.Helper()
	path := filepath.Join("..", "spec", "conformance", "v1.2", "receipt.json")
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	var suite receiptConformanceSuite
	if err := json.Unmarshal(data, &suite); err != nil {
		t.Fatal(err)
	}
	return suite
}

func mergeReceipt(base, changes map[string]any) map[string]any {
	result := make(map[string]any, len(base)+len(changes))
	for key, value := range base {
		result[key] = value
	}
	for key, value := range changes {
		result[key] = value
	}
	return result
}

func validIdentifier(value string) bool {
	return regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$`).MatchString(value)
}

func validTraceparent(value string) bool {
	pattern := regexp.MustCompile(`^00-[0-9a-f]{32}-[0-9a-f]{16}-[0-9a-f]{2}$`)
	return pattern.MatchString(value) &&
		value[3:35] != strings.Repeat("0", 32) &&
		value[36:52] != strings.Repeat("0", 16)
}

func validTracestate(value string) bool {
	if len(value) > 512 {
		return false
	}
	if value == "" {
		return true
	}
	members := strings.Split(value, ",")
	if len(members) > 32 {
		return false
	}
	keyPattern := regexp.MustCompile(`^[a-z0-9][a-z0-9_*/@-]{0,255}$`)
	valuePattern := regexp.MustCompile("^[\\x20-\\x2B\\x2D-\\x3C\\x3E-\\x7E]{0,255}[\\x21-\\x2B\\x2D-\\x3C\\x3E-\\x7E]$")
	seen := map[string]bool{}
	for _, raw := range members {
		member := strings.Trim(raw, " \t")
		if member == "" {
			continue
		}
		if strings.Count(member, "=") != 1 {
			return false
		}
		parts := strings.SplitN(member, "=", 2)
		key, entryValue := parts[0], parts[1]
		if !keyPattern.MatchString(key) || seen[key] || len(entryValue) < 1 || len(entryValue) > 256 || !valuePattern.MatchString(entryValue) {
			return false
		}
		seen[key] = true
	}
	return true
}

func safeInteger(value any, minimum float64) (float64, bool) {
	number, ok := value.(float64)
	return number, ok && !math.IsNaN(number) && !math.IsInf(number, 0) &&
		math.Trunc(number) == number && number >= minimum && number <= 9007199254740991
}

func validateReceipt(receipt map[string]any) error {
	required := []string{
		"schema_version", "revision", "operation_id", "tenant_id", "producer_id",
		"consumer_id", "destination_ref", "status", "created_at", "updated_at",
		"expires_at", "attempt_count", "retry_count",
	}
	allowed := map[string]bool{
		"schema_version": true, "revision": true, "operation_id": true, "tenant_id": true,
		"producer_id": true, "consumer_id": true, "destination_ref": true, "status": true,
		"created_at": true, "updated_at": true, "expires_at": true, "attempt_count": true,
		"retry_count": true, "correlation_id": true, "traceparent": true, "tracestate": true,
		"failure": true,
	}
	for _, key := range required {
		if _, ok := receipt[key]; !ok {
			return errInvalidReceipt
		}
	}
	for key := range receipt {
		if !allowed[key] {
			return errInvalidReceipt
		}
	}
	if version, ok := safeInteger(receipt["schema_version"], 1); !ok || version != 1 {
		return errInvalidReceipt
	}
	if _, ok := safeInteger(receipt["revision"], 1); !ok {
		return errInvalidReceipt
	}
	for _, key := range []string{"operation_id", "tenant_id", "producer_id", "consumer_id", "destination_ref"} {
		value, ok := receipt[key].(string)
		if !ok || !validIdentifier(value) {
			return errInvalidReceipt
		}
	}
	status, ok := receipt["status"].(string)
	states := map[string]bool{
		"queued": true, "attempted": true, "accepted": true,
		"delivered": true, "failed": true, "expired": true,
	}
	if !ok || !states[status] {
		return errInvalidReceipt
	}
	createdText, okCreated := receipt["created_at"].(string)
	updatedText, okUpdated := receipt["updated_at"].(string)
	expiresText, okExpires := receipt["expires_at"].(string)
	if !okCreated || !okUpdated || !okExpires {
		return errInvalidReceipt
	}
	created, err := time.Parse(time.RFC3339Nano, createdText)
	if err != nil {
		return errInvalidReceipt
	}
	updated, err := time.Parse(time.RFC3339Nano, updatedText)
	if err != nil || updated.Before(created) {
		return errInvalidReceipt
	}
	expires, err := time.Parse(time.RFC3339Nano, expiresText)
	if err != nil || !expires.After(created) {
		return errInvalidReceipt
	}
	attempts, okAttempts := safeInteger(receipt["attempt_count"], 0)
	retries, okRetries := safeInteger(receipt["retry_count"], 0)
	if !okAttempts || !okRetries || retries > attempts {
		return errInvalidReceipt
	}
	if status == "queued" && (attempts != 0 || retries != 0) {
		return errInvalidReceipt
	}
	if (status == "attempted" || status == "accepted" || status == "delivered" || status == "failed") && attempts < 1 {
		return errInvalidReceipt
	}
	if status == "failed" {
		failure, ok := receipt["failure"].(map[string]any)
		if !ok || len(failure) != 2 {
			return errInvalidReceipt
		}
		category, okCategory := failure["category"].(string)
		code, okCode := failure["code"].(string)
		categories := map[string]bool{
			"transport": true, "authentication": true, "authorization": true,
			"validation": true, "throttling": true, "storage": true,
			"consumer": true, "expiry": true, "unknown": true,
		}
		if !okCategory || !categories[category] || !okCode ||
			!regexp.MustCompile(`^[A-Z][A-Z0-9_]{0,63}$`).MatchString(code) {
			return errInvalidReceipt
		}
	} else if _, exists := receipt["failure"]; exists {
		return errInvalidReceipt
	}
	if correlation, exists := receipt["correlation_id"]; exists {
		value, ok := correlation.(string)
		if !ok || !validIdentifier(value) {
			return errInvalidReceipt
		}
	}
	if traceparent, exists := receipt["traceparent"]; exists {
		value, ok := traceparent.(string)
		if !ok || !validTraceparent(value) {
			return errInvalidReceipt
		}
	}
	if tracestate, exists := receipt["tracestate"]; exists {
		value, ok := tracestate.(string)
		if _, hasParent := receipt["traceparent"]; !hasParent || !ok || !validTracestate(value) {
			return errInvalidReceipt
		}
	}
	return nil
}

var errInvalidReceipt = &receiptValidationError{}

type receiptValidationError struct{}

func (*receiptValidationError) Error() string { return "invalid receipt" }

func receiptOutcome(current, incoming map[string]any) string {
	if validateReceipt(current) != nil || validateReceipt(incoming) != nil {
		return "invalid"
	}
	immutable := []string{
		"schema_version", "operation_id", "tenant_id", "producer_id", "consumer_id",
		"destination_ref", "created_at", "expires_at", "correlation_id", "traceparent", "tracestate",
	}
	for _, key := range immutable {
		if current[key] != incoming[key] {
			return "invalid"
		}
	}
	currentRevision, _ := safeInteger(current["revision"], 1)
	incomingRevision, _ := safeInteger(incoming["revision"], 1)
	if incomingRevision < currentRevision {
		return "stale"
	}
	if incomingRevision == currentRevision {
		if reflect.DeepEqual(current, incoming) {
			return "duplicate"
		}
		return "conflict"
	}
	if incomingRevision != currentRevision+1 {
		return "invalid"
	}
	currentUpdated, _ := time.Parse(time.RFC3339Nano, current["updated_at"].(string))
	incomingUpdated, _ := time.Parse(time.RFC3339Nano, incoming["updated_at"].(string))
	if !incomingUpdated.After(currentUpdated) {
		return "invalid"
	}
	currentStatus := current["status"].(string)
	incomingStatus := incoming["status"].(string)
	if currentStatus == "delivered" || currentStatus == "failed" || currentStatus == "expired" {
		return "invalid"
	}
	allowed := map[string]map[string]bool{
		"queued": {
			"attempted": true, "failed": true, "expired": true,
		},
		"attempted": {
			"attempted": true, "accepted": true, "delivered": true, "failed": true, "expired": true,
		},
		"accepted": {
			"delivered": true, "failed": true, "expired": true,
		},
	}
	if !allowed[currentStatus][incomingStatus] {
		return "invalid"
	}
	currentAttempts, _ := safeInteger(current["attempt_count"], 0)
	incomingAttempts, _ := safeInteger(incoming["attempt_count"], 0)
	currentRetries, _ := safeInteger(current["retry_count"], 0)
	incomingRetries, _ := safeInteger(incoming["retry_count"], 0)
	if incomingAttempts < currentAttempts || incomingRetries < currentRetries {
		return "invalid"
	}
	if currentStatus == "queued" && incomingStatus == "attempted" {
		if incomingAttempts != 1 || incomingRetries != 0 {
			return "invalid"
		}
	}
	if currentStatus == "attempted" && incomingStatus == "attempted" {
		if incomingAttempts != currentAttempts+1 || incomingRetries != currentRetries+1 {
			return "invalid"
		}
	}
	return "applied"
}

func TestSharedReceiptConformanceV12(t *testing.T) {
	suite := loadReceiptConformanceSuite(t)
	for _, vector := range suite.Cases {
		t.Run(vector.ID, func(t *testing.T) {
			current := mergeReceipt(suite.Base, vector.Current)
			incoming := mergeReceipt(suite.Base, vector.Incoming)
			if got := receiptOutcome(current, incoming); got != vector.Expected {
				t.Fatalf("got %s, want %s", got, vector.Expected)
			}
		})
	}
}

func TestReceiptValidationVectorsV12(t *testing.T) {
	suite := loadReceiptConformanceSuite(t)
	for _, vector := range suite.ValidationCases {
		t.Run(vector.ID, func(t *testing.T) {
			err := validateReceipt(vector.Receipt)
			if vector.Expected == "valid" && err != nil {
				t.Fatalf("unexpected validation error: %v", err)
			}
			if vector.Expected == "invalid" && err == nil {
				t.Fatal("invalid receipt was accepted")
			}
		})
	}
}

func TestReceiptCompatibilityVectorsV12(t *testing.T) {
	suite := loadReceiptConformanceSuite(t)
	for _, vector := range suite.CompatibilityCases {
		t.Run(vector.ID, func(t *testing.T) {
			err := validateReceipt(vector.Receipt)
			if vector.Expected == "valid" && err != nil {
				t.Fatalf("unexpected validation error: %v", err)
			}
			if vector.Expected == "invalid" && err == nil {
				t.Fatal("invalid compatibility fixture was accepted")
			}
		})
	}
}

func TestReceiptTraceContextAndPrivacyV12(t *testing.T) {
	suite := loadReceiptConformanceSuite(t)
	traceparent := suite.Base["traceparent"].(string)
	if !validTraceparent(traceparent) {
		t.Fatal("valid traceparent rejected")
	}
	for _, flags := range []string{"00", "01", "02", "03", "ff"} {
		candidate := traceparent[:len(traceparent)-2] + flags
		if !validTraceparent(candidate) {
			t.Fatalf("valid W3C trace-flags value %s was rejected", flags)
		}
	}
	if validTraceparent(suite.Invalid["traceparent"].(string)) {
		t.Fatal("invalid all-zero trace context was accepted")
	}
	if !validTracestate(suite.Base["tracestate"].(string)) || !validTracestate("") || !validTracestate(", vendor=value , ,rojo=next") {
		t.Fatal("valid tracestate was rejected")
	}
	if validTracestate(suite.Invalid["tracestate"].(string)) || validTracestate("Vendor=value") ||
		validTracestate("vendor=bad\tvalue") || validTracestate("vendor=é") {
		t.Fatal("invalid tracestate was accepted")
	}
	many := make([]string, 33)
	for i := range many {
		many[i] = "v=x"
	}
	if validTracestate(strings.Join(many, ",")) || validTracestate(strings.Repeat("v=x", 171)) {
		t.Fatal("tracestate bounds were not enforced")
	}
	if _, exists := suite.Base["payload"]; exists {
		t.Fatal("payload data must not be captured in receipts")
	}
	allowedFields := map[string]bool{}
	for key := range suite.Base {
		allowedFields[key] = true
	}
	unsafeReceipt := mergeReceipt(suite.Base, map[string]any{suite.Invalid["unknownField"].(string): "must-not-be-captured"})
	if validateReceipt(unsafeReceipt) == nil {
		t.Fatal("unknown payload field was accepted")
	}
}
