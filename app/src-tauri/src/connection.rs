//! Whether this home can be reached from the internet. The page asks the user first, because one outside server sees
//! the home's address. Nothing of it is kept.

use std::net::Ipv4Addr;

use aidirectio_connection::{Home, Report, Router, check, judge};

#[tauri::command(async)]
pub fn check_connection() -> Report {
    check()
}

/// The same decision with an address that the user read on their router's own page. Asks nobody.
#[tauri::command]
pub fn compare_addresses(outside: Ipv4Addr, router: Ipv4Addr) -> Home {
    judge(outside, Router::Has(router))
}
