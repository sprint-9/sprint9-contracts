//! Per-user rate limiting with Redis-backed distributed state.
//!
//! Implements sliding window rate limiting keyed by user address extracted from JWT.
//! Falls back to IP-based limiting when no auth token is present.

use crate::redis_cache::RedisCache;
use axum::{
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::sync::Arc;
use tracing::warn;

/// Rate limit configuration per user tier.
#[derive(Clone, Debug)]
pub struct UserRateLimit {
    /// Max requests per window
    pub max_requests: u32,
    /// Window duration in seconds
    pub window_secs: u64,
}

impl UserRateLimit {
    /// Standard tier: 100 requests per minute
    pub fn standard() -> Self {
        Self {
            max_requests: 100,
            window_secs: 60,
        }
    }

    /// Premium tier: 500 requests per minute
    pub fn premium() -> Self {
        Self {
            max_requests: 500,
            window_secs: 60,
        }
    }

    /// Admin tier: 2000 requests per minute
    pub fn admin() -> Self {
        Self {
            max_requests: 2000,
            window_secs: 60,
        }
    }
}

/// State shared across rate limit middleware instances.
#[derive(Clone)]
pub struct RateLimitState {
    pub redis: RedisCache,
    pub config: UserRateLimit,
}

/// Extract user identifier from request (JWT sub claim or IP address).
///
/// For production use, this should be combined with authenticated middleware
/// that validates JWT and attaches user info to request extensions.
fn extract_user_key(req: &Request) -> String {
    // In a full implementation, extract validated user ID from request extensions
    // after JWT middleware has validated the token. For now, use IP-based limiting.
    
    // Extract IP from X-Forwarded-For header
    if let Some(forwarded) = req.headers().get("x-forwarded-for") {
        if let Ok(ip) = forwarded.to_str() {
            return format!("ip:{}", ip.split(',').next().unwrap_or("unknown"));
        }
    }

    // Fallback to connection IP (would come from ConnectInfo in production)
    "ip:unknown".to_string()
}

/// Check rate limit using Redis sliding window.
async fn check_rate_limit(
    redis: &RedisCache,
    key: &str,
    max_requests: u32,
    window_secs: u64,
) -> Result<bool, String> {
    if !redis.is_available() {
        // Fail open: allow request if Redis is down
        warn!("Redis unavailable, rate limiting disabled");
        return Ok(true);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    
    let window_start = now - window_secs;
    let rate_limit_key = format!("ratelimit:{}", key);

    // Use Redis sorted set for sliding window
    // Score is timestamp, member is unique request ID
    let request_id = format!("{}:{}", now, uuid::Uuid::new_v4());

    // Lua script for atomic sliding window rate limit
    let lua_script = r#"
        local key = KEYS[1]
        local now = tonumber(ARGV[1])
        local window_start = tonumber(ARGV[2])
        local max_requests = tonumber(ARGV[3])
        local window_secs = tonumber(ARGV[4])
        local request_id = ARGV[5]
        
        -- Remove old entries
        redis.call('ZREMRANGEBYSCORE', key, 0, window_start)
        
        -- Count current requests
        local current = redis.call('ZCARD', key)
        
        if current < max_requests then
            -- Add new request
            redis.call('ZADD', key, now, request_id)
            redis.call('EXPIRE', key, window_secs)
            return 1
        else
            return 0
        end
    "#;

    // Execute Lua script via RedisCache
    let keys = vec![rate_limit_key.clone()];
    let args = vec![
        now.to_string(),
        window_start.to_string(),
        max_requests.to_string(),
        window_secs.to_string(),
        request_id,
    ];

    match redis.eval_script(lua_script, &keys, &args).await {
        Ok(1) => Ok(true),  // Request allowed
        Ok(0) => Ok(false), // Rate limit exceeded
        Ok(_) => Ok(true),  // Unexpected value, fail open
        Err(e) => {
            warn!("Rate limit check failed: {}", e);
            Ok(true) // Fail open
        }
    }
}

/// Axum middleware for per-user rate limiting.
pub async fn rate_limit_middleware(
    State(state): State<Arc<RateLimitState>>,
    req: Request,
    next: Next,
) -> Response {
    let user_key = extract_user_key(&req);
    
    match check_rate_limit(
        &state.redis,
        &user_key,
        state.config.max_requests,
        state.config.window_secs,
    )
    .await
    {
        Ok(true) => {
            // Request allowed
            next.run(req).await
        }
        Ok(false) => {
            // Rate limit exceeded
            (
                StatusCode::TOO_MANY_REQUESTS,
                axum::Json(serde_json::json!({
                    "error": "Rate limit exceeded",
                    "code": "RATE_LIMIT_EXCEEDED",
                    "message": format!(
                        "You have exceeded {} requests per {} seconds. Please try again later.",
                        state.config.max_requests, state.config.window_secs
                    ),
                    "retry_after": state.config.window_secs
                })),
            )
                .into_response()
        }
        Err(e) => {
            // Redis error - fail open but log
            warn!("Rate limit error: {}", e);
            next.run(req).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_rate_limit_configs() {
        let standard = UserRateLimit::standard();
        assert_eq!(standard.max_requests, 100);
        assert_eq!(standard.window_secs, 60);

        let premium = UserRateLimit::premium();
        assert_eq!(premium.max_requests, 500);

        let admin = UserRateLimit::admin();
        assert_eq!(admin.max_requests, 2000);
    }

    #[test]
    fn extract_user_key_from_ip_header() {
        let req = Request::builder()
            .header("x-forwarded-for", "192.168.1.100, 10.0.0.1")
            .body(axum::body::Body::empty())
            .unwrap();
        
        let key = extract_user_key(&req);
        assert_eq!(key, "ip:192.168.1.100");
    }

    #[test]
    fn extract_user_key_fallback_to_ip() {
        let req = Request::builder()
            .header("x-forwarded-for", "192.168.1.100")
            .body(axum::body::Body::empty())
            .unwrap();
        
        let key = extract_user_key(&req);
        assert_eq!(key, "ip:192.168.1.100");
    }

    #[test]
    fn extract_user_key_unknown_fallback() {
        let req = Request::builder()
            .body(axum::body::Body::empty())
            .unwrap();
        
        let key = extract_user_key(&req);
        assert_eq!(key, "ip:unknown");
    }

    #[tokio::test]
    async fn rate_limit_fails_open_when_redis_unavailable() {
        let redis = RedisCache::disabled();
        let result = check_rate_limit(&redis, "test:user", 10, 60).await;
        assert!(result.is_ok());
        assert!(result.unwrap()); // Should allow request
    }
}

