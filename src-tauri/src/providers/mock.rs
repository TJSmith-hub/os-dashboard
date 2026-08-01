use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use serde_json::{json, Value};
use std::time::Duration;

/// Synthetic snapshots for `--mock` mode. Every real widget key is covered so
/// the whole dashboard can be developed without hardware, Discord or network.
pub struct MockProvider {
    key: &'static str,
    interval: Duration,
    /// Incremented each poll so values visibly move in the UI.
    tick: u64,
}

impl MockProvider {
    pub fn new(key: &'static str, interval: Duration) -> Self {
        MockProvider { key, interval, tick: 0 }
    }
}

/// True when the process was started with `--mock`.
pub fn mock_mode_from(args: &[String]) -> bool {
    args.iter().any(|a| a == "--mock")
}

pub fn mock_mode() -> bool {
    mock_mode_from(&std::env::args().collect::<Vec<_>>())
}

pub const MOCK_KEYS: [&str; 6] = ["system", "gpu", "audio", "media", "weather", "discord"];

#[async_trait]
impl Provider for MockProvider {
    fn key(&self) -> &'static str {
        self.key
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        self.tick += 1;
        // Deterministic sawtooth, no RNG dependency.
        let wave = (self.tick % 100) as f64;

        let data = match self.key {
            "system" => json!({
                "cpu_percent": wave,
                "per_core": (0..16).map(|i| (wave + i as f64 * 4.0) % 100.0).collect::<Vec<f64>>(),
                "mem_used_bytes": 12_884_901_888u64,
                "mem_total_bytes": 34_359_738_368u64,
                "uptime_secs": 4_231 + self.tick,
            }),
            "gpu" => json!({
                "name": "NVIDIA GeForce RTX 4070 Ti SUPER (mock)",
                "gpu_percent": wave as u32,
                "mem_percent": (wave / 2.0) as u32,
                "vram_used_bytes": 6_442_450_944u64,
                "vram_total_bytes": 17_179_869_184u64,
                "temp_c": 52 + (self.tick % 10),
                "power_watts": 180.0 + wave,
            }),
            "audio" => json!({
                "volume": (wave / 100.0),
                "muted": false,
                "default_sink": "mock-speakers",
                "sinks": [
                    {"name": "mock-speakers", "description": "Speakers (mock)"},
                    {"name": "mock-headset", "description": "Headset (mock)"}
                ],
            }),
            "media" => json!({
                "player": "mock-player",
                "title": "Windowlicker",
                "artist": "Aphex Twin",
                "album": "Windowlicker",
                "art_url": "",
                "status": "Playing",
                "position_secs": wave,
                "length_secs": 100.0,
            }),
            "weather" => json!({
                "temp": 21.4,
                "feels_like": 20.9,
                "humidity": 63,
                "wind": 11.2,
                "code": 3,
                "label": "Overcast",
                "unit": "°C",
                "daily": [
                    {"date": "2026-08-01", "min": 14.2, "max": 23.1, "code": 3, "label": "Overcast"},
                    {"date": "2026-08-02", "min": 13.0, "max": 19.8, "code": 61, "label": "Slight rain"},
                    {"date": "2026-08-03", "min": 15.5, "max": 25.0, "code": 0, "label": "Clear sky"}
                ],
            }),
            "discord" => json!({
                "connected": true,
                "channel": "General (mock)",
                "self_mute": false,
                "self_deaf": false,
                "participants": [
                    {"id": "1", "name": "Toby", "avatar_url": "",
                     "speaking": self.tick % 4 < 2, "muted": false, "deafened": false},
                    {"id": "2", "name": "Someone Else", "avatar_url": "",
                     "speaking": self.tick % 4 >= 2, "muted": false, "deafened": false}
                ],
            }),
            other => {
                return Err(ProviderError::Permanent(format!("no mock data for key {other}")))
            }
        };

        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn a_mock_provider_reports_the_key_it_was_given() {
        let p = MockProvider::new("gpu", Duration::from_millis(100));
        assert_eq!(p.key(), "gpu");
    }

    #[tokio::test]
    async fn every_real_widget_key_has_synthetic_data() {
        for key in ["system", "gpu", "audio", "media", "weather", "discord"] {
            let mut p = MockProvider::new(key, Duration::from_millis(10));
            let v = p.poll().await.unwrap();
            assert!(v.is_object(), "{key} produced a non-object snapshot");
        }
    }

    #[tokio::test]
    async fn an_unknown_key_fails_permanently_rather_than_inventing_data() {
        let mut p = MockProvider::new("nonsense", Duration::from_millis(10));
        assert!(p.poll().await.unwrap_err().is_permanent());
    }

    #[tokio::test]
    async fn mock_values_change_between_polls_so_the_ui_visibly_updates() {
        let mut p = MockProvider::new("system", Duration::from_millis(10));
        let a = p.poll().await.unwrap();
        let b = p.poll().await.unwrap();
        assert_ne!(a["cpu_percent"], b["cpu_percent"]);
    }

    #[test]
    fn mock_mode_is_off_unless_the_flag_is_present() {
        assert!(!mock_mode_from(&["os-dashboard".into()]));
        assert!(mock_mode_from(&["os-dashboard".into(), "--mock".into()]));
    }
}
