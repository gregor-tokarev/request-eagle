//! Anonymous usage data and error tracking, sent to PostHog to learn which
//! features people use and catch crashes in release builds.

mod client;
mod event;

#[cfg(test)]
mod tests;

pub use client::{capture, capture_error, capture_exception, init, shutdown};
pub use event::{Event, GitAction, RequestProtocol};
