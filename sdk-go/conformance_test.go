package resilientdelivery

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

type sharedConformanceCase struct {
	ID                  string         `json:"id"`
	AppliesTo           []string       `json:"appliesTo"`
	Input               map[string]any `json:"input"`
	Expected            map[string]any `json:"expected"`
	RuntimeExpectations map[string]any `json:"runtimeExpectations"`
}

type sharedConformanceSpec struct {
	SuiteVersion string                  `json:"suiteVersion"`
	Cases        []sharedConformanceCase `json:"cases"`
}

func loadSharedConformanceSpec(t *testing.T) sharedConformanceSpec {
	t.Helper()
	data, err := os.ReadFile("../spec/conformance/v1/cases.json")
	if err != nil {
		t.Fatal(err)
	}
	var spec sharedConformanceSpec
	if err := json.Unmarshal(data, &spec); err != nil {
		t.Fatal(err)
	}
	return spec
}

func sharedCase(t *testing.T, id string) sharedConformanceCase {
	t.Helper()
	for _, testCase := range loadSharedConformanceSpec(t).Cases {
		if testCase.ID != id {
			continue
		}
		for _, runtime := range testCase.AppliesTo {
			if runtime == "go" {
				return testCase
			}
		}
	}
	t.Fatalf("missing Go conformance case %q", id)
	return sharedConformanceCase{}
}

func caseString(t *testing.T, testCase sharedConformanceCase, key string) string {
	t.Helper()
	value, ok := testCase.Input[key].(string)
	if !ok {
		t.Fatalf("case %s input %s is not a string", testCase.ID, key)
	}
	return value
}

func caseInt(t *testing.T, values map[string]any, key string) int {
	t.Helper()
	value, ok := values[key].(float64)
	if !ok {
		t.Fatalf("case value %s is not a number", key)
	}
	return int(value)
}

type countingRoundTripper struct{ calls atomic.Int32 }

func (c *countingRoundTripper) RoundTrip(*http.Request) (*http.Response, error) {
	c.calls.Add(1)
	return nil, errors.New("unexpected network call")
}

func TestSharedConformanceOriginUnlisted(t *testing.T) {
	testCase := sharedCase(t, "origin.unlisted")
	transport := &countingRoundTripper{}
	client, err := NewClient(ClientOptions{
		PrimaryOrigin: "https://api.example.test",
		HTTPClient:    &http.Client{Transport: transport},
	})
	if err != nil {
		t.Fatal(err)
	}
	req, err := http.NewRequest(http.MethodGet, caseString(t, testCase, "url"), nil)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := client.Do(req); err == nil || !strings.Contains(err.Error(), "escaped configured origin") {
		t.Fatalf("expected origin escape rejection, got %v", err)
	}
	if got := int(transport.calls.Load()); got != caseInt(t, testCase.Expected, "maxNetworkCalls") {
		t.Fatalf("unexpected network calls: got %d", got)
	}
}

func TestSharedConformanceOriginRemoteHTTP(t *testing.T) {
	testCase := sharedCase(t, "origin.remote_http")
	if _, err := NewClient(ClientOptions{PrimaryOrigin: caseString(t, testCase, "origin")}); err == nil {
		t.Fatal("remote HTTP origin unexpectedly accepted")
	}
}

func TestSharedConformanceOriginLoopbackHTTP(t *testing.T) {
	testCase := sharedCase(t, "origin.loopback_http")
	if _, err := NewClient(ClientOptions{PrimaryOrigin: caseString(t, testCase, "origin")}); err != nil {
		t.Fatalf("loopback HTTP should be accepted: %v", err)
	}
	if _, err := NewClient(ClientOptions{PrimaryOrigin: caseString(t, testCase, "ipv6LoopbackOrigin")}); err != nil {
		t.Fatalf("IPv6 loopback HTTP should be accepted: %v", err)
	}
	if _, err := NewClient(ClientOptions{PrimaryOrigin: caseString(t, testCase, "alternateIPv4LoopbackOrigin")}); err != nil {
		t.Fatalf("alternate IPv4 loopback HTTP should be accepted: %v", err)
	}
}

func TestSharedConformanceIdempotentMethods(t *testing.T) {
	testCase := sharedCase(t, "retry.idempotent_methods")
	for _, method := range testCase.Input["methods"].([]any) {
		methodName := method.(string)
		firstStatus := caseInt(t, testCase.Input, "firstStatus")
		terminalStatus := caseInt(t, testCase.Expected, "terminalStatus")
		t.Run(methodName, func(t *testing.T) {
			var primaryCalls, fallbackCalls atomic.Int32
			primary := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				primaryCalls.Add(1)
				w.WriteHeader(firstStatus)
			}))
			defer primary.Close()
			fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				fallbackCalls.Add(1)
				w.WriteHeader(terminalStatus)
			}))
			defer fallback.Close()
			client, err := NewClient(ClientOptions{
				PrimaryOrigin:   primary.URL,
				FallbackOrigins: []string{fallback.URL},
				Sleep:           noSleep,
			})
			if err != nil {
				t.Fatal(err)
			}
			req, err := http.NewRequest(methodName, "/v1/items/1", nil)
			if err != nil {
				t.Fatal(err)
			}
			response, err := client.Do(req)
			if err != nil {
				t.Fatal(err)
			}
			_ = response.Body.Close()
			if response.StatusCode != terminalStatus {
				t.Fatalf("unexpected terminal status: %d", response.StatusCode)
			}
			if got := int(primaryCalls.Load() + fallbackCalls.Load()); got != caseInt(t, testCase.Expected, "attempts") {
				t.Fatalf("unexpected total attempts: %d", got)
			}
		})
	}
}

func TestSharedConformancePOSTWithoutKeyIsNotReplayed(t *testing.T) {
	testCase := sharedCase(t, "retry.post_without_key")
	if testCase.RuntimeExpectations["go"].(map[string]any)["preflightReject"] != true {
		t.Fatal("shared spec must allow Go preflight rejection")
	}
	transport := &countingRoundTripper{}
	client, err := NewClient(ClientOptions{
		PrimaryOrigin:   "https://primary.example.test",
		FallbackOrigins: []string{"https://backup.example.test"},
		HTTPClient:      &http.Client{Transport: transport},
	})
	if err != nil {
		t.Fatal(err)
	}
	req, err := http.NewRequest(caseString(t, testCase, "method"), "/v1/orders", strings.NewReader("{}"))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Idempotency-Key", caseString(t, testCase, "key"))
	if _, err := client.Do(req); err == nil || !strings.Contains(err.Error(), "Idempotency-Key") {
		t.Fatalf("expected preflight idempotency rejection, got %v", err)
	}
	if got := int(transport.calls.Load()); got != int(testCase.RuntimeExpectations["go"].(map[string]any)["networkCalls"].(float64)) {
		t.Fatalf("unsafe request reached network: %d", got)
	}
}

func TestSharedConformancePOSTWithKeyPreservesBodyAndKey(t *testing.T) {
	testCase := sharedCase(t, "retry.post_with_key")
	expectedBody := caseString(t, testCase, "body")
	expectedKey := caseString(t, testCase, "key")
	firstStatus := caseInt(t, testCase.Input, "firstStatus")
	terminalStatus := caseInt(t, testCase.Expected, "terminalStatus")
	expectedAttempts := caseInt(t, testCase.Expected, "attempts")
	var primaryCalls, fallbackCalls atomic.Int32
	primary := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		primaryCalls.Add(1)
		body, _ := io.ReadAll(r.Body)
		if string(body) != expectedBody {
			t.Errorf("primary body changed: %q", body)
		}
		if r.Header.Get("Idempotency-Key") != expectedKey {
			t.Error("primary idempotency key changed")
		}
		w.WriteHeader(firstStatus)
	}))
	defer primary.Close()
	fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		fallbackCalls.Add(1)
		body, _ := io.ReadAll(r.Body)
		if string(body) != expectedBody {
			t.Errorf("fallback body changed: %q", body)
		}
		if r.Header.Get("Idempotency-Key") != expectedKey {
			t.Error("fallback idempotency key changed")
		}
		w.WriteHeader(terminalStatus)
	}))
	defer fallback.Close()
	client, err := NewClient(ClientOptions{
		PrimaryOrigin:   primary.URL,
		FallbackOrigins: []string{fallback.URL},
		Sleep:           noSleep,
	})
	if err != nil {
		t.Fatal(err)
	}
	req, err := http.NewRequest(caseString(t, testCase, "method"), "/v1/orders", strings.NewReader(expectedBody))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Idempotency-Key", expectedKey)
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = response.Body.Close()
	if response.StatusCode != terminalStatus {
		t.Fatalf("unexpected status: %d", response.StatusCode)
	}
	if got := int(primaryCalls.Load() + fallbackCalls.Load()); got != expectedAttempts {
		t.Fatalf("unexpected total attempts: %d", got)
	}
}

func TestSharedConformanceStreamingBodyIsNotReplayed(t *testing.T) {
	testCase := sharedCase(t, "retry.streaming_body")
	if testCase.RuntimeExpectations["go"].(map[string]any)["preflightReject"] != false {
		t.Fatal("shared spec expects Go to send non-replayable body once")
	}
	firstStatus := caseInt(t, testCase.Input, "firstStatus")
	var calls atomic.Int32
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		calls.Add(1)
		w.WriteHeader(firstStatus)
	}))
	defer server.Close()
	client, err := NewClient(ClientOptions{
		PrimaryOrigin:   server.URL,
		FallbackOrigins: []string{"http://127.0.0.1:1"},
		Sleep:           noSleep,
	})
	if err != nil {
		t.Fatal(err)
	}
	req, err := http.NewRequest(caseString(t, testCase, "method"), "/v1/upload", nil)
	if err != nil {
		t.Fatal(err)
	}
	req.Body = io.NopCloser(strings.NewReader("stream"))
	req.Header.Set("Idempotency-Key", caseString(t, testCase, "key"))
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = response.Body.Close()
	if got := int(calls.Load()); got != int(testCase.RuntimeExpectations["go"].(map[string]any)["networkCalls"].(float64)) {
		t.Fatalf("streaming request was replayed: %d calls", got)
	}
}

func TestSharedConformancePerAttemptTimeout(t *testing.T) {
	testCase := sharedCase(t, "timeout.per_attempt")
	timeout := time.Duration(caseInt(t, testCase.Input, "timeoutMs")) * time.Millisecond
	terminalStatus := caseInt(t, testCase.Expected, "terminalStatus")
	var slowCalls, fallbackCalls atomic.Int32
	slow := httptest.NewServer(http.HandlerFunc(func(_ http.ResponseWriter, r *http.Request) {
		slowCalls.Add(1)
		<-r.Context().Done()
	}))
	defer slow.Close()
	fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		fallbackCalls.Add(1)
		w.WriteHeader(terminalStatus)
	}))
	defer fallback.Close()
	client, err := NewClient(ClientOptions{
		PrimaryOrigin:   slow.URL,
		FallbackOrigins: []string{fallback.URL},
		Timeout:         timeout,
		Sleep:           noSleep,
	})
	if err != nil {
		t.Fatal(err)
	}
	req, err := http.NewRequest(http.MethodGet, "/health", nil)
	if err != nil {
		t.Fatal(err)
	}
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = response.Body.Close()
	if response.StatusCode != terminalStatus {
		t.Fatalf("unexpected status: %d", response.StatusCode)
	}
	if got := int(slowCalls.Load() + fallbackCalls.Load()); got != caseInt(t, testCase.Expected, "attempts") {
		t.Fatalf("unexpected timeout failover attempts: %d", got)
	}
}

func TestSharedConformanceRedirectIsNotFollowed(t *testing.T) {
	testCase := sharedCase(t, "redirect.no_follow")
	redirectStatus := caseInt(t, testCase.Input, "status")
	terminalStatus := caseInt(t, testCase.Expected, "terminalStatus")
	expectedDestinationCalls := caseInt(t, testCase.Expected, "destinationCalls")
	var destinationCalls atomic.Int32
	destination := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		destinationCalls.Add(1)
		w.WriteHeader(http.StatusOK)
	}))
	defer destination.Close()
	source := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		http.Redirect(w, r, destination.URL+"/private", redirectStatus)
	}))
	defer source.Close()
	client, err := NewClient(ClientOptions{PrimaryOrigin: source.URL})
	if err != nil {
		t.Fatal(err)
	}
	req, err := http.NewRequest(http.MethodGet, "/private", nil)
	if err != nil {
		t.Fatal(err)
	}
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = response.Body.Close()
	if response.StatusCode != terminalStatus {
		t.Fatalf("unexpected status: %d", response.StatusCode)
	}
	if got := int(destinationCalls.Load()); got != expectedDestinationCalls {
		t.Fatalf("redirect destination called %d times", got)
	}
}

func TestSharedConformanceCallerCancellation(t *testing.T) {
	testCase := sharedCase(t, "cancel.caller")
	started := make(chan struct{})
	var primaryCalls, fallbackCalls atomic.Int32
	server := httptest.NewServer(http.HandlerFunc(func(_ http.ResponseWriter, r *http.Request) {
		primaryCalls.Add(1)
		close(started)
		<-r.Context().Done()
	}))
	defer server.Close()
	fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		fallbackCalls.Add(1)
		w.WriteHeader(http.StatusOK)
	}))
	defer fallback.Close()
	client, err := NewClient(ClientOptions{
		PrimaryOrigin:   server.URL,
		FallbackOrigins: []string{fallback.URL},
		Timeout:         time.Second,
	})
	if err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, "/health", nil)
	if err != nil {
		t.Fatal(err)
	}
	result := make(chan error, 1)
	go func() { _, requestErr := client.Do(req); result <- requestErr }()
	select {
	case <-started:
	case <-time.After(time.Second):
		t.Fatal("request did not start")
	}
	cancel()
	select {
	case requestErr := <-result:
		if !errors.Is(requestErr, context.Canceled) {
			t.Fatalf("expected caller cancellation, got %v", requestErr)
		}
	case <-time.After(time.Second):
		t.Fatal("request did not stop after cancellation")
	}
	if got := int(primaryCalls.Load()); got != int(testCase.Expected["maxNetworkCalls"].(float64)) {
		t.Fatalf("unexpected primary attempts after cancellation: %d", got)
	}
	if got := int(fallbackCalls.Load()); got != 0 {
		t.Fatalf("caller cancellation incorrectly failed over: %d", got)
	}
}

func TestSharedConformanceTelemetryV1(t *testing.T) {
	testCase := sharedCase(t, "telemetry.v1")
	input := testCase.Input
	observation := DeliveryObservation{
		SchemaVersion: int(input["schemaVersion"].(float64)),
		RouteIndex:    int(input["routeIndex"].(float64)),
		Outcome:       input["outcome"].(string),
		DurationMs:    int64(input["durationMs"].(float64)),
		Status:        int(input["status"].(float64)),
	}
	disabled, err := NewObservationQueue(QueueOptions{})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := disabled.Enqueue(observation); !errors.Is(err, ErrTelemetryConsentRequired) {
		t.Fatalf("expected explicit consent requirement, got %v", err)
	}
	if observation.RouteIndex > caseInt(t, testCase.Expected, "maxRouteIndex") || observation.DurationMs > int64(caseInt(t, testCase.Expected, "maxDurationMs")) {
		t.Fatalf("observation exceeds shared schema limits: %+v", observation)
	}
	encoded, err := json.Marshal(observation)
	if err != nil {
		t.Fatal(err)
	}
	var fields map[string]any
	if err := json.Unmarshal(encoded, &fields); err != nil {
		t.Fatal(err)
	}
	allowed := map[string]bool{}
	for _, key := range testCase.Expected["allowedFields"].([]any) {
		allowed[key.(string)] = true
	}
	for key := range fields {
		if !allowed[key] {
			t.Errorf("unexpected telemetry field %q", key)
		}
	}
	enabled, err := NewObservationQueue(QueueOptions{Consent: true})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := enabled.Enqueue(observation); err != nil {
		t.Fatalf("consented observation rejected: %v", err)
	}
}
