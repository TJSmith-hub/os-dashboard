pub mod error;
pub mod config;
pub mod commands;
pub mod backoff;
pub mod bus;
pub mod providers;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![commands::get_layout])
        .setup(|app| {
            use crate::bus::spawn_provider_loop;
            use crate::config::Config;
            use std::sync::Arc;
            use std::time::Duration;

            // `setup` runs on the main thread with no Tokio runtime entered, so the
            // `tokio::spawn` inside `spawn_provider_loop` would panic with "there is
            // no reactor running". Enter Tauri's own runtime for the rest of this
            // closure. The guard must stay alive until every spawn below has run.
            // Deliberately not switching the bus to `tauri::async_runtime::spawn`:
            // that would put provider loops on a different runtime from the one the
            // bus tests drive, breaking their `start_paused` virtual clock.
            let _rt_guard = tauri::async_runtime::handle().inner().enter();

            let cfg = match Config::load_from(&crate::commands::config_dir()) {
                Ok(cfg) => cfg,
                Err(e) => {
                    // Startup continues on defaults by design, but the user's edited
                    // settings are being ignored — that must not be silent.
                    eprintln!("config error, falling back to defaults: {e}");
                    Config::default()
                }
            };
            let handle = Arc::new(app.handle().clone());

            let interval_for = |key: &str, default_ms: u64| {
                Duration::from_millis(*cfg.intervals.get(key).unwrap_or(&default_ms))
            };

            // `--mock` replaces every provider with synthetic data, so the frontend can
            // be developed with no hardware, no Discord and no network.
            if crate::providers::mock::mock_mode() {
                for key in crate::providers::mock::MOCK_KEYS {
                    spawn_provider_loop(
                        Box::new(crate::providers::mock::MockProvider::new(
                            key,
                            Duration::from_millis(1000),
                        )),
                        handle.clone(),
                    );
                }
                return Ok(());
            }

            spawn_provider_loop(
                Box::new(crate::providers::system::SystemProvider::new(interval_for("system", 1000))),
                handle.clone(),
            );

            spawn_provider_loop(
                Box::new(crate::providers::gpu::GpuProvider::new(interval_for("gpu", 1000))),
                handle.clone(),
            );

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
