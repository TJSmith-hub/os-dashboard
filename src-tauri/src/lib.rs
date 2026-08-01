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
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
