//! Start-up marks for `scripts/perf.sh` (ewe-apps' harness): with
//! `EWE_APPS_TRACE=1` each mark prints `trace <ms since the epoch> <name>` on
//! stderr — `main`, `window` (the app is made), `catalog` (the catalog is in),
//! `painted` (a frame drawn after it). Without the variable a mark costs a
//! cached check.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("EWE_APPS_TRACE").is_some_and(|v| v == "1"))
}

pub fn mark(name: &str) {
    if on() {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        eprintln!("trace {ms} {name}");
    }
}
