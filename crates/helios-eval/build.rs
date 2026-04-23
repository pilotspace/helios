//! Build script — derives `HELIOS_LUNARIS_SHA` at compile time (D-29).
//!
//! If the env var is already set (CI override), we keep it. Otherwise we
//! attempt `git -C ../../../lunaris rev-parse HEAD` (sibling-repo checkout
//! shape Helios targets in practice). Graceful fallback to `"unknown"`
//! when neither source is available (offline build, CI without sibling
//! checkout, tarball builds).
fn main() {
    println!("cargo:rerun-if-env-changed=HELIOS_LUNARIS_SHA");
    if std::env::var_os("HELIOS_LUNARIS_SHA").is_some() {
        // Respect operator-provided override.
        return;
    }
    let sha = std::process::Command::new("git")
        .args(["-C", "../../../lunaris", "rev-parse", "HEAD"])
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                String::from_utf8(o.stdout).ok()
            } else {
                None
            }
        })
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=HELIOS_LUNARIS_SHA={sha}");
}
