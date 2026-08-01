use crate::backoff::Backoff;
use crate::providers::Provider;
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;
use tokio::task::JoinHandle;

/// What the frontend receives on every `snapshot:<key>` event.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum SnapshotEnvelope {
    Ok { data: Value },
    Unavailable { message: String },
}

/// Indirection over Tauri's event emitter so the bus is testable headlessly.
pub trait Emitter: Send + Sync + 'static {
    fn emit_snapshot(&self, key: &str, payload: &SnapshotEnvelope);
}

impl Emitter for tauri::AppHandle {
    fn emit_snapshot(&self, key: &str, payload: &SnapshotEnvelope) {
        use tauri::Emitter as _;
        if let Err(e) = self.emit(&format!("snapshot:{key}"), payload) {
            eprintln!("failed to emit snapshot for {key}: {e}");
        }
    }
}

/// Drives one provider forever: poll, emit, sleep. A transient error emits an
/// unavailable envelope and retries with backoff; a permanent error emits once
/// and ends the loop.
pub fn spawn_provider_loop<E: Emitter>(
    mut provider: Box<dyn Provider>,
    emitter: Arc<E>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let key = provider.key();
        let interval = provider.interval();
        let mut backoff = Backoff::new();

        loop {
            match provider.poll().await {
                Ok(data) => {
                    backoff.reset();
                    emitter.emit_snapshot(key, &SnapshotEnvelope::Ok { data });
                    tokio::time::sleep(interval).await;
                }
                Err(e) => {
                    emitter.emit_snapshot(
                        key,
                        &SnapshotEnvelope::Unavailable { message: e.message().to_string() },
                    );
                    if e.is_permanent() {
                        eprintln!("provider {key} disabled for this session: {e}");
                        return;
                    }
                    tokio::time::sleep(backoff.next_delay()).await;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ProviderError;
    use crate::providers::Provider;
    use async_trait::async_trait;
    use serde_json::{json, Value};
    use std::sync::Mutex;
    use std::time::Duration;
    use tokio::sync::mpsc;

    struct RecordingEmitter {
        tx: mpsc::UnboundedSender<(String, SnapshotEnvelope)>,
    }

    impl Emitter for RecordingEmitter {
        fn emit_snapshot(&self, key: &str, payload: &SnapshotEnvelope) {
            let _ = self.tx.send((key.to_string(), payload.clone()));
        }
    }

    /// Yields the scripted results in order, then repeats the last one.
    struct ScriptedProvider {
        results: Mutex<Vec<Result<Value, ProviderError>>>,
        index: Mutex<usize>,
    }

    impl ScriptedProvider {
        fn new(results: Vec<Result<Value, ProviderError>>) -> Self {
            ScriptedProvider { results: Mutex::new(results), index: Mutex::new(0) }
        }
    }

    #[async_trait]
    impl Provider for ScriptedProvider {
        fn key(&self) -> &'static str {
            "test"
        }
        fn interval(&self) -> Duration {
            Duration::from_millis(10)
        }
        async fn poll(&mut self) -> Result<Value, ProviderError> {
            let results = self.results.lock().unwrap();
            let mut i = self.index.lock().unwrap();
            let r = results[(*i).min(results.len() - 1)].clone();
            *i += 1;
            r
        }
    }

    #[tokio::test]
    async fn a_successful_poll_emits_an_ok_envelope() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emitter = Arc::new(RecordingEmitter { tx });
        let provider = Box::new(ScriptedProvider::new(vec![Ok(json!({"cpu": 12}))]));

        let handle = spawn_provider_loop(provider, emitter);
        let (key, envelope) = rx.recv().await.unwrap();
        handle.abort();

        assert_eq!(key, "test");
        assert_eq!(envelope, SnapshotEnvelope::Ok { data: json!({"cpu": 12}) });
    }

    #[tokio::test]
    async fn a_transient_failure_emits_unavailable_then_recovers() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emitter = Arc::new(RecordingEmitter { tx });
        let provider = Box::new(ScriptedProvider::new(vec![
            Err(ProviderError::Transient("busy".into())),
            Ok(json!({"cpu": 5})),
        ]));

        let handle = spawn_provider_loop(provider, emitter);
        let first = rx.recv().await.unwrap().1;
        let second = rx.recv().await.unwrap().1;
        handle.abort();

        assert_eq!(first, SnapshotEnvelope::Unavailable { message: "busy".into() });
        assert_eq!(second, SnapshotEnvelope::Ok { data: json!({"cpu": 5}) });
    }

    #[tokio::test]
    async fn a_permanent_failure_emits_once_and_stops_polling() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emitter = Arc::new(RecordingEmitter { tx });
        let provider = Box::new(ScriptedProvider::new(vec![Err(ProviderError::Permanent(
            "no nvml".into(),
        ))]));

        // Keep our own clone alive: the loop exits (and drops its Arc) after
        // the permanent failure, and if this were the last reference, `tx`
        // would drop with it, closing the channel and making the timeout
        // below resolve immediately with `Ok(None)` instead of timing out.
        let handle = spawn_provider_loop(provider, Arc::clone(&emitter));
        let first = rx.recv().await.unwrap().1;
        assert_eq!(first, SnapshotEnvelope::Unavailable { message: "no nvml".into() });

        // The loop must have exited rather than emitting again.
        let second = tokio::time::timeout(Duration::from_millis(100), rx.recv()).await;
        assert!(second.is_err(), "permanent failure should stop the loop");
        handle.abort();
    }

    #[test]
    fn ok_envelope_serialises_with_a_status_tag() {
        let e = SnapshotEnvelope::Ok { data: json!({"a": 1}) };
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            json!({"status": "ok", "data": {"a": 1}})
        );
    }

    #[test]
    fn unavailable_envelope_serialises_with_a_status_tag() {
        let e = SnapshotEnvelope::Unavailable { message: "gone".into() };
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            json!({"status": "unavailable", "message": "gone"})
        );
    }
}
