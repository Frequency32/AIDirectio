//! Prints three live readings, one second apart: `cargo run -p aidirectio-hardware --example live`.

use std::{thread::sleep, time::Duration};

fn main() {
    let mut meter = aidirectio_hardware::live::Meter::default();
    for _ in 0..3 {
        println!("{:?}", meter.look(true));
        sleep(Duration::from_secs(1));
    }
}
