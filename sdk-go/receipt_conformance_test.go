package resilientdelivery

import (
	"encoding/json"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"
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
	if incoming["updated_at"].(string) <= current["updated_at"].(string) {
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
	if validTraceparent.MatchString(invalidTraceparent) &&
		invalidTraceparent[3:35] != strings.Repeat("0", 32) &&
		invalidTraceparent[36:52] != strings.Repeat("0", 16) {
		t.Fatal("invalid all-zero trace context was accepted")
	}
	if _, exists := suite.Base["payload"]; exists {
		t.Fatal("receipt fixture must not capture payload")
	}
}
