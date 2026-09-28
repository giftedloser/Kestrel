// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `crosswind-admin --hub <data folder>` runs the hub with no window (the startup task uses this).
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--hub") {
        let data = args.get(i + 1).map(std::path::PathBuf::from).unwrap_or_else(|| ".".into());
        if let Err(e) = admin_lib::hub::run(data, admin_lib::admin_assets()) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    admin_lib::run()
}
