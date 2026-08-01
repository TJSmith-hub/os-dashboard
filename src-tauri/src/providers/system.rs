use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use serde_json::{json, Value};
use std::time::Duration;
use sysinfo::System;

/// CPU, memory and uptime. `sysinfo` covers Linux and Windows identically,
/// so there is no platform split here.
pub struct SystemProvider {
    sys: System,
    interval: Duration,
}

impl SystemProvider {
    pub fn new(interval: Duration) -> Self {
        // The instance is kept across polls on purpose: CPU usage is computed
        // by comparing against the previous measurement.
        SystemProvider { sys: System::new_all(), interval }
    }
}

#[async_trait]
impl Provider for SystemProvider {
    fn key(&self) -> &'static str {
        "system"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        let per_core: Vec<f32> = self.sys.cpus().iter().map(|c| c.cpu_usage()).collect();

        Ok(json!({
            "cpu_percent": self.sys.global_cpu_usage(),
            "per_core": per_core,
            "mem_used_bytes": self.sys.used_memory(),
            "mem_total_bytes": self.sys.total_memory(),
            "uptime_secs": System::uptime(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn poll_returns_all_expected_fields() {
        let mut p = SystemProvider::new(Duration::from_secs(1));
        let v = p.poll().await.unwrap();
        for field in [
            "cpu_percent",
            "per_core",
            "mem_used_bytes",
            "mem_total_bytes",
            "uptime_secs",
        ] {
            assert!(v.get(field).is_some(), "missing field {field}");
        }
    }

    #[tokio::test]
    async fn cpu_percent_is_within_zero_to_one_hundred() {
        let mut p = SystemProvider::new(Duration::from_secs(1));
        // The first sysinfo CPU reading is meaningless; poll twice.
        let _ = p.poll().await.unwrap();
        tokio::time::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL).await;
        let v = p.poll().await.unwrap();
        let cpu = v["cpu_percent"].as_f64().unwrap();
        assert!((0.0..=100.0).contains(&cpu), "cpu_percent out of range: {cpu}");
    }

    #[tokio::test]
    async fn cpu_usage_is_computed_by_diffing_successive_samples() {
        let mut p = SystemProvider::new(Duration::from_secs(1));

        // Prime the first sample: sysinfo needs a prior measurement to diff against.
        let _ = p.poll().await.unwrap();

        // Burn CPU on several threads for longer than sysinfo's minimum interval,
        // so the next sample cannot legitimately read zero.
        let threads: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    let start = std::time::Instant::now();
                    let mut acc: u64 = 0;
                    while start.elapsed() < sysinfo::MINIMUM_CPU_UPDATE_INTERVAL * 3 {
                        acc = acc.wrapping_add(start.elapsed().subsec_nanos() as u64);
                    }
                    acc
                })
            })
            .collect();
        for t in threads {
            let _ = t.join();
        }

        let v = p.poll().await.unwrap();
        let cpu = v["cpu_percent"].as_f64().unwrap();
        assert!(
            cpu > 0.0,
            "cpu_percent was {cpu} after deliberately loading the CPU — the provider is \
             probably rebuilding its System instance each poll instead of reusing one, \
             which makes every reading zero"
        );
    }

    #[tokio::test]
    async fn memory_is_reported_in_bytes_and_used_does_not_exceed_total() {
        let mut p = SystemProvider::new(Duration::from_secs(1));
        let v = p.poll().await.unwrap();
        let used = v["mem_used_bytes"].as_u64().unwrap();
        let total = v["mem_total_bytes"].as_u64().unwrap();
        // Bytes, not kilobytes: any real machine has more than 1 GiB.
        assert!(total > 1_000_000_000, "total looks like the wrong unit: {total}");
        assert!(used <= total);
    }

    #[test]
    fn key_and_interval_are_reported() {
        let p = SystemProvider::new(Duration::from_millis(500));
        assert_eq!(p.key(), "system");
        assert_eq!(p.interval(), Duration::from_millis(500));
    }
}
