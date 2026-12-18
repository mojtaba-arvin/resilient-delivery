package resilientdelivery

import (
	"encoding/json"
	"os"
	"path/filepath"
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

type receiptConformanceSuite struct {
	SuiteVersion string           `json:"suiteVersion"`
	Base         map[string]any   `json:"base"`
	Cases        []receiptVector  `json:"cases"`
	Invalid      map[string]any   `json:"invalid"`
}

func loadReceiptConformanceSuite(t *testing.T) receiptConformanceSuite {
	t.Helper()
	path := filepath.Join("..", "spec", "conformance", "v1.1", "cases.json")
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

func hasUnknownReceiptField(receipt map[string]any, allowed map[string]bool) bool {
	for key := range receipt {
		if !allowed[key] {
			return true
		}
	}
	return false
}

func receiptOutcome(current, incoming map[string]any) string {
	currentRevision := current["revision"].(float64)
	incomingRevision := incoming["revision"].(float64)
	if incomingRevision < currentRevision {
		return "stale"
	}
	if incomingRevision == currentRevision {
		left, _ := json.Marshal(current)
		right, _ := json.Marshal(incoming)
		if string(left) == string(right) {
			return "duplicate"
		}
		return "conflict"
	}
	if incomingRevision != currentRevision+1 {
		return "invalid"
	}
	currentUpdatedAt, err := time.Parse(time.RFC3339Nano, current["updated_at"].(string))
	if err != nil {
		return "invalid"
	}
	incomingUpdatedAt, err := time.Parse(time.RFC3339Nano, incoming["updated_at"].(string))
	if err != nil || !incomingUpdatedAt.After(currentUpdatedAt) {
		return "invalid"
	}

	currentStatus := current["status"].(string)
	incomingStatus := incoming["status"].(string)
	allowed := map[string]map[string]bool{
		"queued": {
			"attempted": true,
			"failed":    true,
			"expired":   true,
		},
		"attempted": {
			"attempted": true,
			"accepted":  true,
			"delivered": true,
			"failed":    true,
			"expired":   true,
		},
		"accepted": {
			"delivered": true,
			"failed":    true,
			"expired":   true,
		},
	}
	if !allowed[currentStatus][incomingStatus] {
		return "invalid"
	}
	if currentStatus == "queued" && incomingStatus == "attempted" {
		if incoming["attempt_count"].(float64) != 1 || incoming["retry_count"].(float64) != 0 {
			return "invalid"
		}
	}
	if currentStatus == "attempted" && incomingStatus == "attempted" {
		if incoming["attempt_count"].(float64) != current["attempt_count"].(float64)+1 ||
			incoming["retry_count"].(float64) != current["retry_count"].(float64)+1 {
			return "invalid"
		}
	}
	return "applied"
}

func TestSharedReceiptConformanceV11(t *testing.T) {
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

	validTraceparent := regexp.MustCompile(`^00-[0-9a-f]{32}-[0-9a-f]{16}-0[01]$`)
	if !validTraceparent.MatchString(suite.Base["traceparent"].(string)) {
		t.Fatal("shared valid traceparent rejected")
	}
	invalidTraceparent := suite.Invalid["traceparent"].(string)
	isValidTraceparent := func(value string) bool {
		return validTraceparent.MatchString(value) &&
			value[3:35] != strings.Repeat("0", 32) &&
			value[36:52] != strings.Repeat("0", 16)
	}
	if !isValidTraceparent(suite.Base["traceparent"].(string)) {
		t.Fatal("valid trace context was rejected")
	}
	if isValidTraceparent(invalidTraceparent) {
		t.Fatal("invalid all-zero trace context was accepted")
	}
	allowedFields := make(map[string]bool, len(suite.Base))
	for key := range suite.Base {
		allowedFields[key] = true
	}
	if hasUnknownReceiptField(suite.Base, allowedFields) {
		t.Fatal("valid receipt fixture contains an unknown field")
	}
	unsafeReceipt := mergeReceipt(suite.Base, map[string]any{suite.Invalid["unknownField"].(string): "must-not-be-captured"})
	if !hasUnknownReceiptField(unsafeReceipt, allowedFields) {
		t.Fatal("payload field must be rejected")
	}
}
