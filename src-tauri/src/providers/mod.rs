use crate::error::ProviderError;
use async_trait::async_trait;
use serde_json::Value;
use std::time::Duration;

pub mod gpu;
pub mod mock;
pub mod system;

/// One data domain. Implementations own their OS handles and know nothing
/// about Tauri, the bus, or each other.
#[async_trait]
pub trait Provider: Send {
    /// Stable identifier, also the widget key and the event suffix.
    fn key(&self) -> &'static str;

    /// How often the bus should call `poll`.
    fn interval(&self) -> Duration;

    /// Produce the current snapshot, or explain why it cannot.
    async fn poll(&mut self) -> Result<Value, ProviderError>;
}
