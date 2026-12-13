package resilientdelivery

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"errors"
	"fmt"
	"sync"
	"time"
)

var (
	ErrTelemetryConsentRequired = errors.New("explicit telemetry consent is required")
	ErrObservationQueueFull     = errors.New("observation queue is full")
	ErrObservationFlushActive   = errors.New("an observation queue flush is already active")
)

const (
	defaultQueueItems = 256
	defaultQueueAge   = 24 * time.Hour
)

// DeliveryObservation matches spec/telemetry-v1.schema.json. It intentionally
// contains no URL, IP address, user/device identifier, credential, or body field.
type DeliveryObservation struct {
	SchemaVersion int    `json:"schemaVersion"`
	RouteIndex    int    `json:"routeIndex"`
	Outcome       string `json:"outcome"`
	DurationMs    int64  `json:"durationMs"`
	Status        int    `json:"status,omitempty"`
}

// QueueOptions bounds the volatile queue. Consent must be explicitly enabled
// before Enqueue or Flush can process observations.
type QueueOptions struct {
	Consent  bool
	MaxItems int
	MaxAge   time.Duration
	Now      func() time.Time
}

type queuedObservation struct {
	observation DeliveryObservation
	key         string
	createdAt   time.Time
	attempts    int
}

// ObservationQueue is a bounded in-memory queue. It starts no goroutines,
// persists no data, and never sends telemetry without a caller-supplied sender.
type ObservationQueue struct {
	mu       sync.Mutex
	items    []queuedObservation
	consent  bool
	flushing bool
	maxItems int
	maxAge   time.Duration
	now      func() time.Time
}

// FlushResult reports work performed by one sequential flush.
type FlushResult struct {
	Delivered int
	Expired   int
	Remaining int
}

// ObservationSender is called once per minimized observation. The idempotency
// key is stable across retries of the same queued item.
type ObservationSender func(context.Context, DeliveryObservation, string) error

// NewObservationQueue creates a queue that is disabled unless Consent is true.
func NewObservationQueue(options QueueOptions) (*ObservationQueue, error) {
	maxItems := options.MaxItems
	if maxItems == 0 {
		maxItems = defaultQueueItems
	}
	if maxItems < 1 {
		return nil, errors.New("max queue items must be positive")
	}
	maxAge := options.MaxAge
	if maxAge == 0 {
		maxAge = defaultQueueAge
	}
	if maxAge < time.Second {
		return nil, errors.New("max queue age must be at least one second")
	}
	now := options.Now
	if now == nil {
		now = time.Now
	}
	return &ObservationQueue{
		consent:  options.Consent,
		maxItems: maxItems,
		maxAge:   maxAge,
		now:      now,
	}, nil
}

// SetConsent updates the explicit consent state. Revocation clears all queued
// observations; an already in-flight sender call cannot be recalled.
func (q *ObservationQueue) SetConsent(consented bool) {
	q.mu.Lock()
	defer q.mu.Unlock()
	q.consent = consented
	if !consented {
		for index := range q.items {
			q.items[index] = queuedObservation{}
		}
		q.items = nil
	}
}

// Enqueue stores one schema-validated observation and returns its stable
// idempotency key for delivery retries.
func (q *ObservationQueue) Enqueue(observation DeliveryObservation) (string, error) {
	if err := validateObservation(observation); err != nil {
		return "", err
	}
	key, err := newIdempotencyKey()
	if err != nil {
		return "", fmt.Errorf("create observation idempotency key: %w", err)
	}

	q.mu.Lock()
	defer q.mu.Unlock()
	if !q.consent {
		return "", ErrTelemetryConsentRequired
	}
	q.expireLocked(q.now())
	if len(q.items) >= q.maxItems {
		return "", ErrObservationQueueFull
	}
	q.items = append(q.items, queuedObservation{
		observation: observation,
		key:         key,
		createdAt:   q.now(),
	})
	return key, nil
}

// Count returns the number of unexpired observations currently queued.
func (q *ObservationQueue) Count() int {
	q.mu.Lock()
	defer q.mu.Unlock()
	q.expireLocked(q.now())
	return len(q.items)
}

// Flush sends observations in FIFO order. An item is removed only after the
// sender confirms success; an ambiguous failure retains its original key.
func (q *ObservationQueue) Flush(ctx context.Context, sender ObservationSender) (FlushResult, error) {
	var result FlushResult
	if ctx == nil {
		return result, errors.New("flush context is required")
	}
	if sender == nil {
		return result, errors.New("observation sender is required")
	}

	q.mu.Lock()
	if !q.consent {
		q.mu.Unlock()
		return result, ErrTelemetryConsentRequired
	}
	if q.flushing {
		q.mu.Unlock()
		return result, ErrObservationFlushActive
	}
	q.flushing = true
	q.mu.Unlock()
	defer func() {
		q.mu.Lock()
		q.flushing = false
		q.mu.Unlock()
	}()

	for {
		if err := ctx.Err(); err != nil {
			q.mu.Lock()
			result.Remaining = len(q.items)
			q.mu.Unlock()
			return result, err
		}

		q.mu.Lock()
		result.Expired += q.expireLocked(q.now())
		if !q.consent {
			result.Remaining = len(q.items)
			q.mu.Unlock()
			return result, ErrTelemetryConsentRequired
		}
		if len(q.items) == 0 {
			result.Remaining = 0
			q.mu.Unlock()
			return result, nil
		}
		item := q.items[0]
		q.mu.Unlock()

		if err := sender(ctx, item.observation, item.key); err != nil {
			q.mu.Lock()
			if len(q.items) > 0 && q.items[0].key == item.key {
				q.items[0].attempts++
			}
			result.Remaining = len(q.items)
			q.mu.Unlock()
			return result, err
		}

		q.mu.Lock()
		if len(q.items) > 0 && q.items[0].key == item.key {
			q.items[0] = queuedObservation{}
			q.items = q.items[1:]
			result.Delivered++
		}
		q.mu.Unlock()
	}
}

func (q *ObservationQueue) expireLocked(now time.Time) int {
	kept := q.items[:0]
	expired := 0
	for _, item := range q.items {
		if now.Sub(item.createdAt) > q.maxAge {
			expired++
			continue
		}
		kept = append(kept, item)
	}
	for index := len(kept); index < len(q.items); index++ {
		q.items[index] = queuedObservation{}
	}
	q.items = kept
	return expired
}

func validateObservation(observation DeliveryObservation) error {
	if observation.SchemaVersion != 1 {
		return errors.New("schemaVersion must be 1")
	}
	if observation.RouteIndex < 0 || observation.RouteIndex > 31 {
		return errors.New("routeIndex must be between 0 and 31")
	}
	switch observation.Outcome {
	case "success", "network_error", "http_error":
	default:
		return errors.New("outcome is not supported by telemetry schema v1")
	}
	if observation.DurationMs < 0 || observation.DurationMs > 600000 {
		return errors.New("durationMs must be between 0 and 600000")
	}
	if observation.Status != 0 && (observation.Status < 100 || observation.Status > 599) {
		return errors.New("status must be between 100 and 599 when present")
	}
	return nil
}

func newIdempotencyKey() (string, error) {
	value := make([]byte, 16)
	if _, err := rand.Read(value); err != nil {
		return "", err
	}
	return hex.EncodeToString(value), nil
}
