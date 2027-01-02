//! Failed-login throttling, per client address and globally.
//!
//! The limiter is in memory: a restart clears every counter, which is
//! acceptable for a single-user server. It exists to make guessing the
//! password over the network impractical, not to be an audit log.

use std::collections::HashMap;

/// Length of one counting window.
pub const WINDOW_MS: i64 = 15 * 60 * 1000;
/// Failed attempts allowed from one address per window.
pub const MAX_PER_CLIENT: u32 = 10;
/// Failed attempts allowed in total per window.
pub const MAX_GLOBAL: u32 = 100;

/// Failures recorded in the current window.
#[derive(Debug, Clone, Copy, Default)]
struct Window {
    failures: u32,
    reset_at: i64,
}

impl Window {
    fn current(&mut self, now: i64) {
        if now >= self.reset_at {
            self.failures = 0;
            self.reset_at = now + WINDOW_MS;
        }
    }

    fn blocked(&self, now: i64, limit: u32) -> bool {
        now < self.reset_at && self.failures >= limit
    }

    fn remaining_seconds(&self, now: i64) -> i64 {
        (self.reset_at - now).max(0).div_euclid(1000).max(1)
    }
}

/// Per-address and global failure counters.
#[derive(Debug, Default)]
pub struct LoginLimiter {
    clients: HashMap<String, Window>,
    global: Window,
}

impl LoginLimiter {
    /// Seconds until another attempt is allowed, or `None` when one is.
    pub fn retry_after(&mut self, client: &str, now: i64) -> Option<i64> {
        self.prune(now);
        let global = &mut self.global;
        global.current(now);
        if global.blocked(now, MAX_GLOBAL) {
            return Some(global.remaining_seconds(now));
        }
        let window = self.clients.entry(client.to_owned()).or_default();
        window.current(now);
        window
            .blocked(now, MAX_PER_CLIENT)
            .then(|| window.remaining_seconds(now))
    }

    /// Record one failed attempt.
    pub fn record_failure(&mut self, client: &str, now: i64) {
        self.prune(now);
        self.global.current(now);
        self.global.failures = self.global.failures.saturating_add(1);
        let window = self.clients.entry(client.to_owned()).or_default();
        window.current(now);
        window.failures = window.failures.saturating_add(1);
    }

    /// Clear the per-address counter after a successful login.
    pub fn reset(&mut self, client: &str) {
        self.clients.remove(client);
    }

    fn prune(&mut self, now: i64) {
        self.clients.retain(|_, window| now < window.reset_at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_the_per_client_limit() {
        let mut limiter = LoginLimiter::default();
        for _ in 0..MAX_PER_CLIENT {
            assert_eq!(limiter.retry_after("1.2.3.4", 1_000), None);
            limiter.record_failure("1.2.3.4", 1_000);
        }
        assert!(limiter.retry_after("1.2.3.4", 1_000).is_some());
        assert_eq!(limiter.retry_after("5.6.7.8", 1_000), None);
    }

    #[test]
    fn the_window_expires() {
        let mut limiter = LoginLimiter::default();
        for _ in 0..MAX_PER_CLIENT {
            limiter.record_failure("1.2.3.4", 1_000);
        }
        assert!(limiter.retry_after("1.2.3.4", 1_000 + WINDOW_MS).is_none());
    }

    #[test]
    fn a_successful_login_clears_the_counter() {
        let mut limiter = LoginLimiter::default();
        for _ in 0..MAX_PER_CLIENT {
            limiter.record_failure("1.2.3.4", 1_000);
        }
        limiter.reset("1.2.3.4");
        assert!(limiter.retry_after("1.2.3.4", 1_000).is_none());
    }

    #[test]
    fn the_global_limit_catches_distributed_guessing() {
        let mut limiter = LoginLimiter::default();
        for index in 0..MAX_GLOBAL {
            limiter.record_failure(&format!("10.0.0.{index}"), 1_000);
        }
        assert!(limiter.retry_after("192.0.2.1", 1_000).is_some());
    }
}
