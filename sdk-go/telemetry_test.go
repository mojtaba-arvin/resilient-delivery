package resilientdelivery

import (
	"context"
	"errors"
	"testing"
	"time"
)

func validObservation() DeliveryObservation {
	return DeliveryObservation{
		SchemaVersion: 1,
		RouteIndex:    2,
		Outcome:       "success",
		DurationMs:    42,
		Status:        200,
	}
}

func TestQueueRequiresExplicitConsent(t *testing.T) {
	queue, err := NewObservationQueue(QueueOptions{})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := queue.Enqueue(validObservation()); !errors.Is(err, ErrTelemetryConsentRequired) {
		t.Fatalf("expected consent error, got %v", err)
	}
	if _, err := queue.Flush(context.Background(), func(context.Context, DeliveryObservation, string) error { return nil }); !errors.Is(err, ErrTelemetryConsentRequired) {
		t.Fatalf("expected consent error on flush, got %v", err)
	}
}

func TestQueueValidatesOnlyTelemetryV1Fields(t *testing.T) {
	queue, err := NewObservationQueue(QueueOptions{Consent: true})
	if err != nil {
		t.Fatal(err)
	}
	tests := []struct {
		name        string
		observation DeliveryObservation
	}{
		{name: "schema version", observation: DeliveryObservation{SchemaVersion: 2, RouteIndex: 0, Outcome: "success"}},
		{name: "route index", observation: DeliveryObservation{SchemaVersion: 1, RouteIndex: 32, Outcome: "success"}},
		{name: "outcome", observation: DeliveryObservation{SchemaVersion: 1, RouteIndex: 0, Outcome: "timeout"}},
		{name: "duration", observation: DeliveryObservation{SchemaVersion: 1, RouteIndex: 0, Outcome: "success", DurationMs: 600001}},
		{name: "status", observation: DeliveryObservation{SchemaVersion: 1, RouteIndex: 0, Outcome: "success", Status: 99}},
	}
	for _, testCase := range tests {
		t.Run(testCase.name, func(t *testing.T) {
			if _, err := queue.Enqueue(testCase.observation); err == nil {
				t.Fatalf("expected invalid observation to be rejected")
			}
		})
	}
}

func TestQueueEnforcesCapacityAndAge(t *testing.T) {
	now := time.Date(2026, 12, 13, 0, 0, 0, 0, time.UTC)
	queue, err := NewObservationQueue(QueueOptions{
		Consent:  true,
		MaxItems: 1,
		MaxAge:   time.Minute,
		Now:      func() time.Time { return now },
	})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := queue.Enqueue(validObservation()); err != nil {
		t.Fatal(err)
	}
	if _, err := queue.Enqueue(validObservation()); !errors.Is(err, ErrObservationQueueFull) {
		t.Fatalf("expected full queue error, got %v", err)
	}
	now = now.Add(61 * time.Second)
	if count := queue.Count(); count != 0 {
		t.Fatalf("expected expired queue to be empty, got %d", count)
	}
	if _, err := queue.Enqueue(validObservation()); err != nil {
		t.Fatalf("expired items should not consume capacity: %v", err)
	}
}

func TestFlushRetainsIdempotencyKeyAfterAmbiguousFailure(t *testing.T) {
	queue, err := NewObservationQueue(QueueOptions{Consent: true})
	if err != nil {
		t.Fatal(err)
	}
	originalKey, err := queue.Enqueue(validObservation())
	if err != nil {
		t.Fatal(err)
	}

	calls := 0
	sender := func(_ context.Context, observation DeliveryObservation, key string) error {
		calls++
		if observation.RouteIndex != 2 {
			t.Errorf("unexpected observation: %+v", observation)
		}
		if key != originalKey {
			t.Errorf("idempotency key changed: got %q want %q", key, originalKey)
		}
		if calls == 1 {
			return errors.New("response lost after possible commit")
		}
		return nil
	}
	first, err := queue.Flush(context.Background(), sender)
	if err == nil || first.Remaining != 1 {
		t.Fatalf("failed delivery should remain queued: result=%+v err=%v", first, err)
	}
	second, err := queue.Flush(context.Background(), sender)
	if err != nil {
		t.Fatal(err)
	}
	if second.Delivered != 1 || second.Remaining != 0 || queue.Count() != 0 {
		t.Fatalf("unexpected flush result: %+v", second)
	}
}

func TestConsentRevocationClearsQueuedObservations(t *testing.T) {
	queue, err := NewObservationQueue(QueueOptions{Consent: true})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := queue.Enqueue(validObservation()); err != nil {
		t.Fatal(err)
	}
	queue.SetConsent(false)
	if queue.Count() != 0 {
		t.Fatal("consent revocation must clear queued observations")
	}
	if _, err := queue.Enqueue(validObservation()); !errors.Is(err, ErrTelemetryConsentRequired) {
		t.Fatalf("expected consent error after revocation, got %v", err)
	}
}

func TestFlushStopsAfterFirstFailedItem(t *testing.T) {
	queue, err := NewObservationQueue(QueueOptions{Consent: true, MaxItems: 3})
	if err != nil {
		t.Fatal(err)
	}
	for index := 0; index < 3; index++ {
		observation := validObservation()
		observation.RouteIndex = index
		if _, err := queue.Enqueue(observation); err != nil {
			t.Fatal(err)
		}
	}
	sent := 0
	result, err := queue.Flush(context.Background(), func(context.Context, DeliveryObservation, string) error {
		sent++
		return errors.New("temporary failure")
	})
	if err == nil || sent != 1 || result.Remaining != 3 {
		t.Fatalf("flush should stop on first failure: sent=%d result=%+v err=%v", sent, result, err)
	}
}
