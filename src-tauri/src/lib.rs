pub mod commands;
pub mod engine;
pub mod media;
pub mod models;
pub mod rpc_server;
pub mod scheduler;
pub mod storage;
pub mod tray;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Min Downloader");
}
