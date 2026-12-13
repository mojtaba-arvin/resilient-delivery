// Package resilientdelivery provides a dependency-free, configured-origin HTTP client.
package resilientdelivery

import (
	"context"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"strings"
	"sync"
	"time"
)

var retryableStatuses = map[int]struct{}{
	http.StatusRequestTimeout:                               {}
	425:                               {}
	http.StatusTooManyRequests:                               {}
	http.StatusInternalServerError:                               {}
	http.StatusBadGateway:                               {}
	http.StatusServiceUnavailable:                               {}
	http.StatusGatewayTimeout:                               {}
}

var safeMethods = map[string]struct{}{
	http.MethodGet:     {},
	http.MethodHead:    {},
	http.MethodOptions: {},
	http.MethodPut:     {},
	http.MethodDelete:  {},
}

const (
	defaultTimeout        = 5 * time.Second
	defaultRetryDelay     = 100 * time.Millisecond
	defaultMaxRetryDelay  = time.Second
	maxAttemptTimeout     = 60 * time.Second
	maxRetryResponseDrain = 64 * 1024
)

// ClientOptions configures a client. Origins are supplied by the application owner;
// the SDK never discovers, generates, or infers service endpoints.
type ClientOptions struct {
	PrimaryOrigin   string
	FallbackOrigins []string
	MaxAttempts     int
	Timeout         time.Duration
	RetryDelay      time.Duration
	MaxRetryDelay   time.Duration
	HTTPClient      *http.Client
	Sleep           func(context.Context, time.Duration) error
}

// Client sends requests only to its explicitly configured origins.
type Client struct {
	origins       []*url.URL
	maxAttempts   int
	timeout       time.Duration
	retryDelay    time.Duration
	maxRetryDelay time.Duration
	httpClient    *http.Client
	sleep         func(context.Context, time.Duration) error
}

// NewClient validates and constructs a configured-origin client.
func NewClient(options ClientOptions) (*Client, error) {
	if len(options.FallbackOrigins) > 31 {
		return nil, errors.New("at most 31 fallback origins are supported")
	}

	rawOrigins := make([]string, 0, len(options.FallbackOrigins)+1)
	rawOrigins = append(rawOrigins, options.PrimaryOrigin)
	rawOrigins = append(rawOrigins, options.FallbackOrigins...)

	origins := make([]*url.URL, 0, len(rawOrigins))
	seen := make(map[string]struct{}, len(rawOrigins))
	for index, raw := range rawOrigins {
		name := "primary origin"
		if index > 0 {
			name = fmt.Sprintf("fallback origin %d", index)
		}
		origin, err := normalizeOrigin(raw, name)
		if err != nil {
			return nil, err
		}
		if _, exists := seen[origin.String()]; exists {
			continue
		}
		seen[origin.String()] = struct{}{}
		origins = append(origins, origin)
	}
	if len(origins) == 0 {
		return nil, errors.New("at least one configured origin is required")
	}

	maxAttempts := options.MaxAttempts
	if maxAttempts < 0 {
		return nil, errors.New("max attempts must not be negative")
	}
	if maxAttempts == 0 {
		maxAttempts = len(origins)
	}
	if maxAttempts > len(origins) {
		maxAttempts = len(origins)
	}

	timeout := options.Timeout
	if timeout == 0 {
		timeout = defaultTimeout
	}
	if timeout < 0 || timeout > maxAttemptTimeout {
		return nil, fmt.Errorf("timeout must be positive and no greater than %s", maxAttemptTimeout)
	}

	retryDelay := options.RetryDelay
	if retryDelay == 0 {
		retryDelay = defaultRetryDelay
	}
	maxRetryDelay := options.MaxRetryDelay
	if maxRetryDelay == 0 {
		maxRetryDelay = defaultMaxRetryDelay
	}
	if retryDelay < 0 || maxRetryDelay < retryDelay || maxRetryDelay > time.Minute {
		return nil, errors.New("retry delays must be non-negative, ordered, and no greater than one minute")
	}

	httpClient := options.HTTPClient
	if httpClient == nil {
		httpClient = http.DefaultClient
	}
	// Always return redirects to the caller; never follow an untrusted Location.
	clientCopy := *httpClient
	clientCopy.CheckRedirect = func(_ *http.Request, _ []*http.Request) error {
		return http.ErrUseLastResponse
	}

	sleep := options.Sleep
	if sleep == nil {
		sleep = sleepContext
	}

	return &Client{
		origins:       origins,
		maxAttempts:   maxAttempts,
		timeout:       timeout,
		retryDelay:    retryDelay,
		maxRetryDelay: maxRetryDelay,
		httpClient:    &clientCopy,
		sleep:         sleep,
	}, nil
}

// Do sends req using the configured origins. The request's context controls
// cancellation; Timeout bounds each individual origin attempt. A retryable
// response or transport failure advances to the next configured origin only.
func (c *Client) Do(req *http.Request) (*http.Response, error) {
	if req == nil {
		return nil, errors.New("request is required")
	}
	if req.URL == nil {
		return nil, errors.New("request URL is required")
	}
	if req.Method == "" {
		return nil, errors.New("request method is required")
	}
	if req.URL.Opaque != "" || req.URL.User != nil || req.URL.Fragment != "" {
		return nil, errors.New("opaque URLs, URL credentials, and fragments are not allowed")
	}

	method := strings.ToUpper(req.Method)
	idempotencyKey := strings.TrimSpace(req.Header.Get("Idempotency-Key"))
	_, safe := safeMethods[method]
	safe = safe || idempotencyKey != ""
	if c.maxAttempts > 1 && !safe {
		return nil, errors.New("retries for non-idempotent requests require a non-empty Idempotency-Key")
	}

	attempts := c.maxAttempts
	if req.Body != nil && req.GetBody == nil {
		// A stream cannot be replayed safely, even when the server supports keys.
		attempts = 1
	}

	var lastErr error
	for index := 0; index < attempts; index++ {
		if err := req.Context().Err(); err != nil {
			return nil, err
		}
		target, err := resolveTarget(c.origins[index], req.URL)
		if err != nil {
			return nil, err
		}
		if req.Host != "" && !strings.EqualFold(req.Host, target.Host) {
			return nil, errors.New("request Host does not match the configured origin")
		}

		attemptCtx, cancel := context.WithTimeout(req.Context(), c.timeout)
		attemptReq := req.Clone(attemptCtx)
		attemptReq.Method = method
		attemptReq.URL = target
		attemptReq.Host = target.Host

		if index > 0 && req.Body != nil {
			body, bodyErr := req.GetBody()
			if bodyErr != nil {
				cancel()
				return nil, fmt.Errorf("recreate request body for retry: %w", bodyErr)
			}
			attemptReq.Body = body
		}

		response, requestErr := c.httpClient.Do(attemptReq)
		if requestErr != nil {
			if response != nil && response.Body != nil {
				_ = response.Body.Close()
			}
			cancel()
			lastErr = requestErr
			if req.Context().Err() != nil {
				return nil, req.Context().Err()
			}
			if index == attempts-1 {
				return nil, requestErr
			}
		} else {
			if _, retryable := retryableStatuses[response.StatusCode]; !retryable || index == attempts-1 {
				if response.Body == nil {
					cancel()
				} else {
					response.Body = &cancelReadCloser{ReadCloser: response.Body, cancel: cancel}
				}
				return response, nil
			}
			if response.Body != nil {
				_, _ = io.Copy(io.Discard, io.LimitReader(response.Body, maxRetryResponseDrain))
				_ = response.Body.Close()
			}
			cancel()
			lastErr = fmt.Errorf("retryable HTTP status %d", response.StatusCode)
		}

		if index < attempts-1 {
			if err := c.sleep(req.Context(), c.delayFor(index)); err != nil {
				return nil, err
			}
		}
	}
	if lastErr != nil {
		return nil, lastErr
	}
	return nil, errors.New("request failed without a response")
}

func normalizeOrigin(raw, name string) (*url.URL, error) {
	if strings.TrimSpace(raw) == "" {
		return nil, fmt.Errorf("%s must be an absolute HTTP(S) origin", name)
	}
	parsed, err := url.Parse(raw)
	if err != nil {
		return nil, fmt.Errorf("%s must be an absolute HTTP(S) origin: %w", name, err)
	}
	scheme := strings.ToLower(parsed.Scheme)
	if (scheme != "http" && scheme != "https") || parsed.Host == "" || parsed.Hostname() == "" {
		return nil, fmt.Errorf("%s must be an absolute HTTP(S) origin", name)
	}
	if parsed.User != nil || parsed.Opaque != "" || (parsed.Path != "" && parsed.Path != "/") ||
		parsed.RawPath != "" || parsed.RawQuery != "" || parsed.ForceQuery || parsed.Fragment != "" {
		return nil, fmt.Errorf("%s must contain only an origin, without credentials, path, query, or fragment", name)
	}
	host := strings.ToLower(parsed.Hostname())
	port := parsed.Port()
	if (scheme == "http" && port == "80") || (scheme == "https" && port == "443") {
		port = ""
	}
	authority := host
	if strings.Contains(host, ":") {
		authority = "[" + host + "]"
	}
	if port != "" {
		authority = net.JoinHostPort(host, port)
	}
	if scheme != "https" && !isLoopbackHost(host) {
		return nil, fmt.Errorf("%s must use HTTPS unless it is loopback development", name)
	}
	return &url.URL{Scheme: scheme, Host: authority}, nil
}

func isLoopbackHost(host string) bool {
	if strings.EqualFold(host, "localhost") {
		return true
	}
	ip := net.ParseIP(host)
	return ip != nil && ip.IsLoopback()
}

func resolveTarget(origin, requestURL *url.URL) (*url.URL, error) {
	target := origin.ResolveReference(requestURL)
	if target.User != nil || target.Opaque != "" {
		return nil, errors.New("request URL credentials and opaque URLs are not allowed")
	}
	candidate, err := normalizeOrigin(target.Scheme+"://"+target.Host, "request origin")
	if err != nil {
		return nil, errors.New("request URL escaped configured origin")
	}
	if candidate.String() != origin.String() {
		return nil, errors.New("request URL escaped configured origin")
	}
	target.Scheme = origin.Scheme
	target.Host = origin.Host
	target.Fragment = ""
	return target, nil
}

func (c *Client) delayFor(attempt int) time.Duration {
	delay := c.retryDelay
	for step := 0; step < attempt; step++ {
		if delay >= c.maxRetryDelay/2 {
			return c.maxRetryDelay
		}
		delay *= 2
	}
	if delay > c.maxRetryDelay {
		return c.maxRetryDelay
	}
	return delay
}

func sleepContext(ctx context.Context, delay time.Duration) error {
	if delay <= 0 {
		return ctx.Err()
	}
	timer := time.NewTimer(delay)
	defer timer.Stop()
	select {
	case <-ctx.Done():
		return ctx.Err()
	case <-timer.C:
		return nil
	}
}

type cancelReadCloser struct {
	io.ReadCloser
	cancel context.CancelFunc
	once   sync.Once
}

func (body *cancelReadCloser) Close() error {
	err := body.ReadCloser.Close()
	body.once.Do(body.cancel)
	return err
}
