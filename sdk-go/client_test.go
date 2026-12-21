package resilientdelivery

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

func noSleep(context.Context, time.Duration) error { return nil }

func TestNewClientRejectsUnsafeOrigins(t *testing.T) {
	tests := []string{
		"http://api.example.test",
		"https://user:pass@api.example.test",
		"https://api.example.test/v1",
		"https://api.example.test?token=x",
		"https://api.example.test#fragment",
		"ftp://api.example.test",
	}
	for _, origin := range tests {
		t.Run(origin, func(t *testing.T) {
			if _, err := NewClient(ClientOptions{PrimaryOrigin: origin}); err == nil {
				t.Fatalf("expected origin %q to be rejected", origin)
			}
		})
	}
	if _, err := NewClient(ClientOptions{PrimaryOrigin: "http://127.0.0.1:8080"}); err != nil {
		t.Fatalf("loopback HTTP should be allowed for development: %v", err)
	}
}

func TestConfiguredFallbackOrderAndResponseBody(t *testing.T) {
	var primaryCalls atomic.Int32
	primary := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		primaryCalls.Add(1)
		http.Error(w, "unavailable", http.StatusServiceUnavailable)
	}))
	defer primary.Close()

	fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/v1/items" {
			t.Errorf("unexpected path: %s", r.URL.Path)
		}
		w.WriteHeader(http.StatusOK)
		_, _ = io.WriteString(w, "accepted")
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
	req, _ := http.NewRequest(http.MethodGet, "/v1/items", nil)
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer response.Body.Close()
	body, err := io.ReadAll(response.Body)
	if err != nil {
		t.Fatal(err)
	}
	if response.StatusCode != http.StatusOK || string(body) != "accepted" {
		t.Fatalf("unexpected response: status=%d body=%q", response.StatusCode, body)
	}
	if primaryCalls.Load() != 1 {
		t.Fatalf("expected one primary attempt, got %d", primaryCalls.Load())
	}
}

func TestUnsafeRetryRequiresIdempotencyKey(t *testing.T) {
	var calls atomic.Int32
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		calls.Add(1)
		w.WriteHeader(http.StatusServiceUnavailable)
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
	req, _ := http.NewRequest(http.MethodPost, "/orders", strings.NewReader("{}"))
	if _, err := client.Do(req); err == nil || !strings.Contains(err.Error(), "Idempotency-Key") {
		t.Fatalf("expected Idempotency-Key rejection, got %v", err)
	}
	if calls.Load() != 0 {
		t.Fatal("unsafe request reached the server without an idempotency key")
	}
}

func TestIdempotentPostRetriesReplayableBody(t *testing.T) {
	primaryBody := make(chan string, 1)
	primary := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		primaryBody <- string(body)
		if r.Header.Get("Idempotency-Key") != "order-17" {
			t.Errorf("idempotency key was not forwarded")
		}
		w.WriteHeader(http.StatusServiceUnavailable)
	}))
	defer primary.Close()

	fallbackBody := make(chan string, 1)
	fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		fallbackBody <- string(body)
		w.WriteHeader(http.StatusAccepted)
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
	req, _ := http.NewRequest(http.MethodPost, "/orders", strings.NewReader("payload"))
	req.Header.Set("Idempotency-Key", "order-17")
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = response.Body.Close()
	primaryValue := <-primaryBody
	fallbackValue := <-fallbackBody
	if response.StatusCode != http.StatusAccepted || primaryValue != "payload" || fallbackValue != "payload" {
		t.Fatalf("request was not replayed safely: status=%d primary=%q fallback=%q", response.StatusCode, primaryValue, fallbackValue)
	}
}

func TestNonReplayableBodyIsNotRetried(t *testing.T) {
	var primaryCalls, fallbackCalls atomic.Int32
	primary := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		primaryCalls.Add(1)
		w.WriteHeader(http.StatusServiceUnavailable)
	}))
	defer primary.Close()
	fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		fallbackCalls.Add(1)
		w.WriteHeader(http.StatusOK)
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
	req, _ := http.NewRequest(http.MethodPost, "/upload", nil)
	req.Body = io.NopCloser(strings.NewReader("stream"))
	req.Header.Set("Idempotency-Key", "upload-1")
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = response.Body.Close()
	if primaryCalls.Load() != 1 || fallbackCalls.Load() != 0 {
		t.Fatalf("non-replayable body was retried: primary=%d fallback=%d", primaryCalls.Load(), fallbackCalls.Load())
	}
}

func TestCallerCancellationStopsInFlightAttempt(t *testing.T) {
	started := make(chan struct{})
	server := httptest.NewServer(http.HandlerFunc(func(_ http.ResponseWriter, r *http.Request) {
		close(started)
		<-r.Context().Done()
	}))
	defer server.Close()

	client, err := NewClient(ClientOptions{PrimaryOrigin: server.URL, Timeout: time.Second})
	if err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	req, _ := http.NewRequestWithContext(ctx, http.MethodGet, "/health", nil)
	result := make(chan error, 1)
	go func() {
		_, requestErr := client.Do(req)
		result <- requestErr
	}()
	select {
	case <-started:
	case <-time.After(time.Second):
		t.Fatal("request did not reach the server")
	}
	cancel()
	select {
	case requestErr := <-result:
		if !errors.Is(requestErr, context.Canceled) {
			t.Fatalf("expected caller cancellation, got %v", requestErr)
		}
	case <-time.After(time.Second):
		t.Fatal("request did not stop after caller cancellation")
	}
}

func TestPerAttemptDeadlineAllowsFallback(t *testing.T) {
	slow := httptest.NewServer(http.HandlerFunc(func(_ http.ResponseWriter, r *http.Request) {
		<-r.Context().Done()
	}))
	defer slow.Close()
	fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		w.WriteHeader(http.StatusOK)
	}))
	defer fallback.Close()

	client, err := NewClient(ClientOptions{
		PrimaryOrigin:   slow.URL,
		FallbackOrigins: []string{fallback.URL},
		Timeout:         20 * time.Millisecond,
		Sleep:           noSleep,
	})
	if err != nil {
		t.Fatal(err)
	}
	req, _ := http.NewRequest(http.MethodGet, "/health", nil)
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = response.Body.Close()
	if response.StatusCode != http.StatusOK {
		t.Fatalf("expected fallback response, got %d", response.StatusCode)
	}
}

func TestRedirectIsReturnedWithoutFollowing(t *testing.T) {
	var destinationCalls atomic.Int32
	destination := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		destinationCalls.Add(1)
		w.WriteHeader(http.StatusOK)
	}))
	defer destination.Close()
	source := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		http.Redirect(w, r, destination.URL+"/private", http.StatusFound)
	}))
	defer source.Close()

	client, err := NewClient(ClientOptions{PrimaryOrigin: source.URL})
	if err != nil {
		t.Fatal(err)
	}
	req, _ := http.NewRequest(http.MethodGet, "/private", nil)
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = response.Body.Close()
	if response.StatusCode != http.StatusFound {
		t.Fatalf("expected redirect response, got %d", response.StatusCode)
	}
	if destinationCalls.Load() != 0 {
		t.Fatal("client followed an untrusted redirect")
	}
}

func TestRejectsRequestOriginEscape(t *testing.T) {
	client, err := NewClient(ClientOptions{PrimaryOrigin: "http://127.0.0.1:8080"})
	if err != nil {
		t.Fatal(err)
	}
	req, _ := http.NewRequest(http.MethodGet, "https://attacker.example/collect", nil)
	if _, err := client.Do(req); err == nil || !strings.Contains(err.Error(), "escaped configured origin") {
		t.Fatalf("expected origin escape rejection, got %v", err)
	}
}

type transportConformanceSuite struct {
	SuiteVersion string `json:"suiteVersion"`
	Transport    struct {
		Attempts              int    `json:"attempts"`
		SuccessStatus         int    `json:"successStatus"`
		IdempotencyKey        string `json:"idempotencyKey"`
		RetryableHTTPStatuses []int  `json:"retryableHttpStatuses"`
		TerminalHTTPStatuses  []int  `json:"terminalHttpStatuses"`
		TraceContext          struct {
			Traceparent string `json:"traceparent"`
			Tracestate  string `json:"tracestate"`
		} `json:"traceContext"`
		CorrelationID         string `json:"correlationId"`
	} `json:"transport"`
}

func loadTransportConformanceSuite(t *testing.T) transportConformanceSuite {
	t.Helper()
	path := filepath.Join("..", "spec", "conformance", "v1.2", "transport.json")
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	var suite transportConformanceSuite
	if err := json.Unmarshal(data, &suite); err != nil {
		t.Fatal(err)
	}
	if suite.SuiteVersion != "1.2.0" || suite.Transport.Attempts != 2 {
		t.Fatalf("unexpected transport suite metadata: %+v", suite)
	}
	return suite
}

func TestSharedTransportRetryStatusMatrixV12(t *testing.T) {
	suite := loadTransportConformanceSuite(t)
	for _, status := range suite.Transport.RetryableHTTPStatuses {
		t.Run("retryable_"+strconv.Itoa(status), func(t *testing.T) {
			var primaryCalls, fallbackCalls atomic.Int32
			primary := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				primaryCalls.Add(1)
				w.WriteHeader(status)
			}))
			defer primary.Close()
			fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				fallbackCalls.Add(1)
				w.WriteHeader(suite.Transport.SuccessStatus)
			}))
			defer fallback.Close()

			client, err := NewClient(ClientOptions{
				PrimaryOrigin:   primary.URL,
				FallbackOrigins: []string{fallback.URL},
				MaxAttempts:     suite.Transport.Attempts,
				RetryDelay:      time.Nanosecond,
				MaxRetryDelay:   time.Nanosecond,
				Sleep:           noSleep,
			})
			if err != nil {
				t.Fatal(err)
			}
			req, err := http.NewRequest(http.MethodGet, "/v1/conformance", nil)
			if err != nil {
				t.Fatal(err)
			}
			response, err := client.Do(req)
			if err != nil {
				t.Fatal(err)
			}
			defer response.Body.Close()
			if response.StatusCode != suite.Transport.SuccessStatus {
				t.Fatalf("HTTP %d: got status %d, want %d", status, response.StatusCode, suite.Transport.SuccessStatus)
			}
			if primaryCalls.Load() != 1 || fallbackCalls.Load() != 1 {
				t.Fatalf("HTTP %d: primary=%d fallback=%d, want 1/1", status, primaryCalls.Load(), fallbackCalls.Load())
			}
		})
	}
}

func TestSharedTransportTerminalStatusesDoNotFailOverV12(t *testing.T) {
	suite := loadTransportConformanceSuite(t)
	for _, status := range suite.Transport.TerminalHTTPStatuses {
		t.Run("terminal_"+strconv.Itoa(status), func(t *testing.T) {
			var primaryCalls, fallbackCalls atomic.Int32
			primary := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				primaryCalls.Add(1)
				w.WriteHeader(status)
			}))
			defer primary.Close()
			fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				fallbackCalls.Add(1)
				w.WriteHeader(suite.Transport.SuccessStatus)
			}))
			defer fallback.Close()

			client, err := NewClient(ClientOptions{
				PrimaryOrigin:   primary.URL,
				FallbackOrigins: []string{fallback.URL},
				MaxAttempts:     suite.Transport.Attempts,
				RetryDelay:      time.Nanosecond,
				MaxRetryDelay:   time.Nanosecond,
				Sleep:           noSleep,
			})
			if err != nil {
				t.Fatal(err)
			}
			req, err := http.NewRequest(http.MethodGet, "/v1/conformance", nil)
			if err != nil {
				t.Fatal(err)
			}
			response, err := client.Do(req)
			if err != nil {
				t.Fatal(err)
			}
			defer response.Body.Close()
			if response.StatusCode != status {
				t.Fatalf("HTTP %d: got status %d, want terminal status", status, response.StatusCode)
			}
			if primaryCalls.Load() != 1 || fallbackCalls.Load() != 0 {
				t.Fatalf("HTTP %d: primary=%d fallback=%d, want 1/0", status, primaryCalls.Load(), fallbackCalls.Load())
			}
		})
	}
}

func TestSharedIdempotentPostRetryStatusMatrixV12(t *testing.T) {
	suite := loadTransportConformanceSuite(t)
	for _, status := range suite.Transport.RetryableHTTPStatuses {
		t.Run("post_retryable_"+strconv.Itoa(status), func(t *testing.T) {
			var primaryCalls, fallbackCalls atomic.Int32
			primary := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				primaryCalls.Add(1)
				w.WriteHeader(status)
			}))
			defer primary.Close()
			fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				fallbackCalls.Add(1)
				w.WriteHeader(suite.Transport.SuccessStatus)
			}))
			defer fallback.Close()

			client, err := NewClient(ClientOptions{
				PrimaryOrigin:   primary.URL,
				FallbackOrigins: []string{fallback.URL},
				MaxAttempts:     suite.Transport.Attempts,
				RetryDelay:      time.Nanosecond,
				MaxRetryDelay:   time.Nanosecond,
				Sleep:           noSleep,
			})
			if err != nil {
				t.Fatal(err)
			}
			req, err := http.NewRequest(http.MethodPost, "/v1/conformance", strings.NewReader("{}"))
			if err != nil {
				t.Fatal(err)
			}
			req.Header.Set("Idempotency-Key", suite.Transport.IdempotencyKey)
			response, err := client.Do(req)
			if err != nil {
				t.Fatal(err)
			}
			defer response.Body.Close()
			if response.StatusCode != suite.Transport.SuccessStatus {
				t.Fatalf("POST HTTP %d: got status %d, want %d", status, response.StatusCode, suite.Transport.SuccessStatus)
			}
			if primaryCalls.Load() != 1 || fallbackCalls.Load() != 1 {
				t.Fatalf("POST HTTP %d: primary=%d fallback=%d, want 1/1", status, primaryCalls.Load(), fallbackCalls.Load())
			}
		})
	}
}


func TestW3CTraceContextHeadersSurviveRetryV12(t *testing.T) {
	suite := loadTransportConformanceSuite(t)
	var seen []http.Header
	primary := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		seen = append(seen, r.Header.Clone())
		w.WriteHeader(http.StatusServiceUnavailable)
	}))
	defer primary.Close()
	fallback := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		seen = append(seen, r.Header.Clone())
		w.WriteHeader(suite.Transport.SuccessStatus)
	}))
	defer fallback.Close()

	client, err := NewClient(ClientOptions{
		PrimaryOrigin:   primary.URL,
		FallbackOrigins: []string{fallback.URL},
		MaxAttempts:     suite.Transport.Attempts,
		RetryDelay:      time.Nanosecond,
		MaxRetryDelay:   time.Nanosecond,
		Sleep:           noSleep,
	})
	if err != nil {
		t.Fatal(err)
	}
	req, err := http.NewRequest(http.MethodGet, "/v1/conformance", nil)
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("traceparent", suite.Transport.TraceContext.Traceparent)
	req.Header.Set("tracestate", suite.Transport.TraceContext.Tracestate)
	req.Header.Set("x-correlation-id", suite.Transport.CorrelationID)
	response, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer response.Body.Close()
	if response.StatusCode != suite.Transport.SuccessStatus {
		t.Fatalf("got status %d, want %d", response.StatusCode, suite.Transport.SuccessStatus)
	}
	if len(seen) != 2 {
		t.Fatalf("got %d attempts, want 2", len(seen))
	}
	for index, headers := range seen {
		if headers.Get("traceparent") != suite.Transport.TraceContext.Traceparent {
			t.Fatalf("attempt %d lost traceparent", index+1)
		}
		if headers.Get("tracestate") != suite.Transport.TraceContext.Tracestate {
			t.Fatalf("attempt %d lost tracestate", index+1)
		}
		if headers.Get("x-correlation-id") != suite.Transport.CorrelationID {
			t.Fatalf("attempt %d lost correlation ID", index+1)
		}
	}
}
