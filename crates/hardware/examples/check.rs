//! Prints what AIDirectio sees on this computer: `cargo run -p aidirectio-hardware --example check`
fn main() {
    let report = aidirectio_hardware::check();
    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("a report is always valid JSON")
    );
}
