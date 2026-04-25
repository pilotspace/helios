// Prevents additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    helios_studio::run().expect("fatal: failed to start Helios Studio");
}
