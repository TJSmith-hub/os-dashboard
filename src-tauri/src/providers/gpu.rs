use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use nvml_wrapper::enum_wrappers::device::TemperatureSensor;
use nvml_wrapper::Nvml;
use serde_json::{json, Value};
use std::time::Duration;

/// NVIDIA GPU telemetry via NVML, which behaves identically on Linux and
/// Windows. Non-NVIDIA hardware fails permanently and the widget stays greyed.
pub struct GpuProvider {
    /// `None` once NVML has failed to initialise — we do not retry, since a
    /// missing driver will not appear mid-session.
    nvml: Option<Nvml>,
    interval: Duration,
}

impl GpuProvider {
    pub fn new(interval: Duration) -> Self {
        GpuProvider { nvml: Nvml::init().ok(), interval }
    }
}

#[async_trait]
impl Provider for GpuProvider {
    fn key(&self) -> &'static str {
        "gpu"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        let nvml = self.nvml.as_ref().ok_or_else(|| {
            ProviderError::Permanent("NVML unavailable — no NVIDIA driver".into())
        })?;

        // Device borrows from Nvml, so it is fetched per poll rather than stored.
        let device = nvml
            .device_by_index(0)
            .map_err(|e| ProviderError::Permanent(format!("no NVIDIA device at index 0: {e}")))?;

        let util = device
            .utilization_rates()
            .map_err(|e| ProviderError::Transient(format!("utilization query failed: {e}")))?;
        let mem = device
            .memory_info()
            .map_err(|e| ProviderError::Transient(format!("memory query failed: {e}")))?;
        let temp = device
            .temperature(TemperatureSensor::Gpu)
            .map_err(|e| ProviderError::Transient(format!("temperature query failed: {e}")))?;
        let power_mw = device
            .power_usage()
            .map_err(|e| ProviderError::Transient(format!("power query failed: {e}")))?;
        let name = device.name().unwrap_or_else(|_| "NVIDIA GPU".to_string());

        Ok(json!({
            "name": name,
            "gpu_percent": util.gpu,
            "mem_percent": util.memory,
            "vram_used_bytes": mem.used,
            "vram_total_bytes": mem.total,
            "temp_c": temp,
            "power_watts": f64::from(power_mw) / 1000.0,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn key_and_interval_are_reported() {
        let p = GpuProvider::new(Duration::from_millis(750));
        assert_eq!(p.key(), "gpu");
        assert_eq!(p.interval(), Duration::from_millis(750));
    }

    #[tokio::test]
    async fn poll_either_returns_a_full_snapshot_or_fails_permanently() {
        // This machine has an NVIDIA card, but the test must also pass on a
        // machine without one — the contract is "full snapshot or Permanent".
        let mut p = GpuProvider::new(Duration::from_secs(1));
        match p.poll().await {
            Ok(v) => {
                for field in [
                    "name",
                    "gpu_percent",
                    "mem_percent",
                    "vram_used_bytes",
                    "vram_total_bytes",
                    "temp_c",
                    "power_watts",
                ] {
                    assert!(v.get(field).is_some(), "missing field {field}");
                }
                assert!(v["gpu_percent"].as_u64().unwrap() <= 100);
                assert!(v["vram_used_bytes"].as_u64().unwrap() <= v["vram_total_bytes"].as_u64().unwrap());

                // A discrete GPU idles above 1 W and never draws 10 kW; catches
                // a missing /1000 conversion, which would land in the thousands.
                let w = v["power_watts"].as_f64().unwrap();
                assert!((1.0..1000.0).contains(&w), "power_watts looks unconverted: {w}");
            }
            Err(e) => assert!(e.is_permanent(), "absent GPU must be permanent, got {e:?}"),
        }
    }
}
