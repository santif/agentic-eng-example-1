//! Project-agnostic Redis sliding-window rate limiter with fail-open / fail-closed policy.

use std::time::{SystemTime, UNIX_EPOCH};

use redis::aio::ConnectionManager;
use redis::{AsyncCommands, Script};
use thiserror::Error;
use uuid::Uuid;

/// Policy when Redis is unreachable during rate-limit evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailMode {
    FailOpen,
    FailClosed,
}

impl FailMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" | "fail-open" => Some(Self::FailOpen),
            "closed" | "fail-closed" => Some(Self::FailClosed),
            _ => None,
        }
    }
}

/// Rate limit policy parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitConfig {
    pub max_requests: u64,
    pub window_seconds: u64,
    pub fail_mode: FailMode,
}

/// Decision returned by the sliding-window limiter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateDecision {
    Allowed { remaining: u64 },
    Limited { retry_after_secs: u64 },
}

#[derive(Debug, Error)]
pub enum RateLimitError {
    #[error("redis backend unavailable: {0}")]
    Unavailable(String),
}

const SLIDING_WINDOW_LUA: &str = r#"
local key = KEYS[1]
local now_ms = tonumber(ARGV[1])
local window_ms = tonumber(ARGV[2])
local limit = tonumber(ARGV[3])
local member = ARGV[4]

redis.call('ZREMRANGEBYSCORE', key, '-inf', now_ms - window_ms)
local count = redis.call('ZCARD', key)
if count >= limit then
    local oldest = redis.call('ZRANGE', key, 0, 0, 'WITHSCORES')
    local retry_ms = window_ms
    if oldest[2] then
        retry_ms = math.max(1000, window_ms - (now_ms - tonumber(oldest[2])))
    end
    return {0, math.ceil(retry_ms / 1000)}
end
redis.call('ZADD', key, now_ms, member)
redis.call('PEXPIRE', key, window_ms)
return {1, limit - count - 1}
"#;

/// Async Redis-backed sliding-window rate limiter.
#[derive(Clone)]
pub struct RateLimiter {
    conn: ConnectionManager,
    prefix: String,
    config: RateLimitConfig,
}

impl RateLimiter {
    pub async fn connect(
        redis_url: &str,
        prefix: impl Into<String>,
        config: RateLimitConfig,
    ) -> Result<Self, RateLimitError> {
        let client = redis::Client::open(redis_url)
            .map_err(|e| RateLimitError::Unavailable(e.to_string()))?;
        let conn = ConnectionManager::new(client)
            .await
            .map_err(|e| RateLimitError::Unavailable(e.to_string()))?;
        Ok(Self {
            conn,
            prefix: prefix.into(),
            config,
        })
    }

    pub async fn ping(&self) -> Result<(), RateLimitError> {
        let mut c = self.conn.clone();
        let _: String = redis::cmd("PING")
            .query_async(&mut c)
            .await
            .map_err(|e| RateLimitError::Unavailable(e.to_string()))?;
        Ok(())
    }

    pub async fn check(&self, caller_key: &str) -> Result<RateDecision, RateLimitError> {
        if self.config.max_requests == 0 || self.config.window_seconds == 0 {
            return Ok(RateDecision::Allowed {
                remaining: u64::MAX,
            });
        }

        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let window_ms = (self.config.window_seconds as i64).saturating_mul(1000);
        let key = format!("{}:{caller_key}", self.prefix);
        let member = format!("{now_ms}:{}", Uuid::new_v4());

        let mut c = self.conn.clone();
        let script = Script::new(SLIDING_WINDOW_LUA);
        let res: Result<Vec<i64>, redis::RedisError> = script
            .key(&key)
            .arg(now_ms)
            .arg(window_ms)
            .arg(self.config.max_requests as i64)
            .arg(&member)
            .invoke_async(&mut c)
            .await;

        match res {
            Ok(vals) if vals.len() >= 2 => {
                if vals[0] == 1 {
                    Ok(RateDecision::Allowed {
                        remaining: vals[1].max(0) as u64,
                    })
                } else {
                    Ok(RateDecision::Limited {
                        retry_after_secs: vals[1].max(1) as u64,
                    })
                }
            }
            Ok(_) => Ok(RateDecision::Allowed { remaining: 0 }),
            Err(err) => match self.config.fail_mode {
                FailMode::FailOpen => Ok(RateDecision::Allowed { remaining: 0 }),
                FailMode::FailClosed => Err(RateLimitError::Unavailable(err.to_string())),
            },
        }
    }

    /// Removes all keys matching `<prefix>:*` (for clean-slate development resets).
    pub async fn clear_prefix(&self) -> Result<(), RateLimitError> {
        let mut c = self.conn.clone();
        let pattern = format!("{}:*", self.prefix);
        let keys: Vec<String> = c
            .keys(&pattern)
            .await
            .map_err(|e| RateLimitError::Unavailable(e.to_string()))?;
        if !keys.is_empty() {
            let _: usize = c
                .del(keys)
                .await
                .map_err(|e| RateLimitError::Unavailable(e.to_string()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fail_modes_cleanly() {
        assert_eq!(FailMode::parse("open"), Some(FailMode::FailOpen));
        assert_eq!(FailMode::parse("fail-closed"), Some(FailMode::FailClosed));
        assert_eq!(FailMode::parse("invalid"), None);
    }
}
