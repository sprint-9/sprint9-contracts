//! Circuit breaker pattern for external service calls.
//!
//! Prevents cascading failures by failing fast when a service is unhealthy.
//! Implements the three states: Closed → Open → Half-Open

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tracing::info;

/// Circuit breaker state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitState {
    /// Normal operation - requests pass through
    Closed,
    /// Service is unhealthy - fail fast
    Open,
    /// Testing if service recovered - allow limited requests
    HalfOpen,
}

/// Circuit breaker configuration
#[derive(Clone, Debug)]
pub struct CircuitBreakerConfig {
    /// Failure threshold to open circuit (e.g., 5 failures)
    pub failure_threshold: usize,
    /// Success threshold to close circuit from half-open (e.g., 2 successes)
    pub success_threshold: usize,
    /// Duration to wait before trying half-open state
    pub timeout: Duration,
    /// Rolling window for counting failures
    pub rolling_window: Duration,
}

impl Default for CircuitBreakerConfig {
    fn default() -> Self {
        Self {
            failure_threshold: 5,
            success_threshold: 2,
            timeout: Duration::from_secs(60),
            rolling_window: Duration::from_secs(30),
        }
    }
}

/// Circuit breaker for protecting external service calls
pub struct CircuitBreaker {
    config: CircuitBreakerConfig,
    state: Arc<RwLock<CircuitState>>,
    failure_count: Arc<AtomicUsize>,
    success_count: Arc<AtomicUsize>,
    last_failure_time: Arc<RwLock<Option<Instant>>>,
    opened_at: Arc<RwLock<Option<Instant>>>,
    total_requests: Arc<AtomicU64>,
    rejected_requests: Arc<AtomicU64>,
}

impl CircuitBreaker {
    /// Create a new circuit breaker with custom configuration
    pub fn new(config: CircuitBreakerConfig) -> Self {
        Self {
            config,
            state: Arc::new(RwLock::new(CircuitState::Closed)),
            failure_count: Arc::new(AtomicUsize::new(0)),
            success_count: Arc::new(AtomicUsize::new(0)),
            last_failure_time: Arc::new(RwLock::new(None)),
            opened_at: Arc::new(RwLock::new(None)),
            total_requests: Arc::new(AtomicU64::new(0)),
            rejected_requests: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Create a circuit breaker with default configuration
    pub fn default() -> Self {
        Self::new(CircuitBreakerConfig::default())
    }

    /// Get current circuit state
    pub async fn state(&self) -> CircuitState {
        *self.state.read().await
    }

    /// Check if request should be allowed through
    pub async fn call<F, Fut, T, E>(&self, f: F) -> Result<T, CircuitBreakerError<E>>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<T, E>>,
    {
        self.total_requests.fetch_add(1, Ordering::Relaxed);

        // Check if circuit should transition from open to half-open
        {
            let state = self.state.read().await;
            if *state == CircuitState::Open {
                if let Some(opened) = *self.opened_at.read().await {
                    if opened.elapsed() >= self.config.timeout {
                        drop(state);
                        self.transition_to_half_open().await;
                    } else {
                        self.rejected_requests.fetch_add(1, Ordering::Relaxed);
                        return Err(CircuitBreakerError::Open);
                    }
                }
            }
        }

        // Execute request
        let result = f().await;

        match result {
            Ok(value) => {
                self.on_success().await;
                Ok(value)
            }
            Err(error) => {
                self.on_failure().await;
                Err(CircuitBreakerError::CallFailed(error))
            }
        }
    }

    /// Record successful request
    async fn on_success(&self) {
        let state = *self.state.read().await;

        match state {
            CircuitState::Closed => {
                // Reset failure count on success
                self.failure_count.store(0, Ordering::Relaxed);
            }
            CircuitState::HalfOpen => {
                let successes = self.success_count.fetch_add(1, Ordering::Relaxed) + 1;
                if successes >= self.config.success_threshold {
                    self.transition_to_closed().await;
                }
            }
            CircuitState::Open => {
                // Shouldn't reach here, but reset if we do
                self.transition_to_closed().await;
            }
        }
    }

    /// Record failed request
    async fn on_failure(&self) {
        *self.last_failure_time.write().await = Some(Instant::now());
        let state = *self.state.read().await;

        match state {
            CircuitState::Closed => {
                let failures = self.failure_count.fetch_add(1, Ordering::Relaxed) + 1;
                if failures >= self.config.failure_threshold {
                    self.transition_to_open().await;
                }
            }
            CircuitState::HalfOpen => {
                // Any failure in half-open state reopens the circuit
                self.transition_to_open().await;
            }
            CircuitState::Open => {
                // Already open, do nothing
            }
        }
    }

    /// Transition to open state
    async fn transition_to_open(&self) {
        let mut state = self.state.write().await;
        if *state != CircuitState::Open {
            info!("Circuit breaker transitioning to OPEN state");
            *state = CircuitState::Open;
            *self.opened_at.write().await = Some(Instant::now());
            self.failure_count.store(0, Ordering::Relaxed);
        }
    }

    /// Transition to half-open state
    async fn transition_to_half_open(&self) {
        let mut state = self.state.write().await;
        info!("Circuit breaker transitioning to HALF-OPEN state");
        *state = CircuitState::HalfOpen;
        self.success_count.store(0, Ordering::Relaxed);
        self.failure_count.store(0, Ordering::Relaxed);
    }

    /// Transition to closed state
    async fn transition_to_closed(&self) {
        let mut state = self.state.write().await;
        info!("Circuit breaker transitioning to CLOSED state");
        *state = CircuitState::Closed;
        self.failure_count.store(0, Ordering::Relaxed);
        self.success_count.store(0, Ordering::Relaxed);
        *self.opened_at.write().await = None;
    }

    /// Get circuit breaker metrics
    pub fn metrics(&self) -> CircuitBreakerMetrics {
        CircuitBreakerMetrics {
            total_requests: self.total_requests.load(Ordering::Relaxed),
            rejected_requests: self.rejected_requests.load(Ordering::Relaxed),
            failure_count: self.failure_count.load(Ordering::Relaxed),
            success_count: self.success_count.load(Ordering::Relaxed),
        }
    }

    /// Manually reset the circuit breaker (for testing or admin operations)
    pub async fn reset(&self) {
        self.transition_to_closed().await;
        self.rejected_requests.store(0, Ordering::Relaxed);
        self.total_requests.store(0, Ordering::Relaxed);
    }
}

/// Circuit breaker metrics
#[derive(Debug, Clone)]
pub struct CircuitBreakerMetrics {
    pub total_requests: u64,
    pub rejected_requests: u64,
    pub failure_count: usize,
    pub success_count: usize,
}

/// Circuit breaker errors
#[derive(Debug)]
pub enum CircuitBreakerError<E> {
    /// Circuit is open - request rejected
    Open,
    /// The underlying call failed
    CallFailed(E),
}

impl<E: std::fmt::Display> std::fmt::Display for CircuitBreakerError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open => write!(f, "Circuit breaker is open - service unavailable"),
            Self::CallFailed(e) => write!(f, "Call failed: {}", e),
        }
    }
}

impl<E: std::error::Error> std::error::Error for CircuitBreakerError<E> {}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn circuit_breaker_starts_closed() {
        let cb = CircuitBreaker::default();
        assert_eq!(cb.state().await, CircuitState::Closed);
    }

    #[tokio::test]
    async fn circuit_opens_after_threshold_failures() {
        let config = CircuitBreakerConfig {
            failure_threshold: 3,
            ..Default::default()
        };
        let cb = CircuitBreaker::new(config);

        // Simulate 3 failures
        for _ in 0..3 {
            let _ = cb
                .call(|| async { Result::<(), &str>::Err("service error") })
                .await;
        }

        assert_eq!(cb.state().await, CircuitState::Open);
    }

    #[tokio::test]
    async fn circuit_rejects_requests_when_open() {
        let config = CircuitBreakerConfig {
            failure_threshold: 2,
            ..Default::default()
        };
        let cb = CircuitBreaker::new(config);

        // Open the circuit
        for _ in 0..2 {
            let _ = cb
                .call(|| async { Result::<(), &str>::Err("error") })
                .await;
        }

        // Next request should be rejected
        let result = cb.call(|| async { Ok::<_, &str>(()) }).await;
        assert!(matches!(result, Err(CircuitBreakerError::Open)));
    }

    #[tokio::test]
    async fn circuit_transitions_to_half_open_after_timeout() {
        let config = CircuitBreakerConfig {
            failure_threshold: 2,
            timeout: Duration::from_millis(100),
            ..Default::default()
        };
        let cb = CircuitBreaker::new(config);

        // Open the circuit
        for _ in 0..2 {
            let _ = cb
                .call(|| async { Result::<(), &str>::Err("error") })
                .await;
        }

        assert_eq!(cb.state().await, CircuitState::Open);

        // Wait for timeout
        tokio::time::sleep(Duration::from_millis(150)).await;

        // Next call should transition to half-open
        let _ = cb.call(|| async { Ok::<_, &str>(()) }).await;
        assert_eq!(cb.state().await, CircuitState::Closed); // Success closes it
    }

    #[tokio::test]
    async fn circuit_closes_after_success_threshold_in_half_open() {
        let config = CircuitBreakerConfig {
            failure_threshold: 2,
            success_threshold: 2,
            timeout: Duration::from_millis(50),
            ..Default::default()
        };
        let cb = CircuitBreaker::new(config);

        // Open the circuit
        for _ in 0..2 {
            let _ = cb
                .call(|| async { Result::<(), &str>::Err("error") })
                .await;
        }

        // Wait for timeout
        tokio::time::sleep(Duration::from_millis(100)).await;

        // Successful requests in half-open state
        for _ in 0..2 {
            let _ = cb.call(|| async { Ok::<_, &str>(()) }).await;
        }

        assert_eq!(cb.state().await, CircuitState::Closed);
    }

    #[tokio::test]
    async fn circuit_reopens_on_failure_in_half_open() {
        let config = CircuitBreakerConfig {
            failure_threshold: 2,
            timeout: Duration::from_millis(50),
            ..Default::default()
        };
        let cb = CircuitBreaker::new(config);

        // Open the circuit
        for _ in 0..2 {
            let _ = cb
                .call(|| async { Result::<(), &str>::Err("error") })
                .await;
        }

        // Wait for timeout
        tokio::time::sleep(Duration::from_millis(100)).await;

        // Fail in half-open state
        let _ = cb
            .call(|| async { Result::<(), &str>::Err("still failing") })
            .await;

        assert_eq!(cb.state().await, CircuitState::Open);
    }

    #[tokio::test]
    async fn circuit_tracks_metrics() {
        let cb = CircuitBreaker::default();

        // Make some successful calls
        for _ in 0..5 {
            let _ = cb.call(|| async { Ok::<_, &str>(()) }).await;
        }

        // Make some failed calls
        for _ in 0..3 {
            let _ = cb
                .call(|| async { Result::<(), &str>::Err("error") })
                .await;
        }

        let metrics = cb.metrics();
        assert_eq!(metrics.total_requests, 8);
    }

    #[tokio::test]
    async fn circuit_reset_restores_closed_state() {
        let cb = CircuitBreaker::default();

        // Open the circuit
        for _ in 0..5 {
            let _ = cb
                .call(|| async { Result::<(), &str>::Err("error") })
                .await;
        }

        assert_eq!(cb.state().await, CircuitState::Open);

        // Reset
        cb.reset().await;

        assert_eq!(cb.state().await, CircuitState::Closed);
        assert_eq!(cb.metrics().rejected_requests, 0);
    }
}

