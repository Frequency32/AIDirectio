//! Shows only the kind of connection, without any address, so that the output can be shared.

fn main() {
    let report = aidirectio_connection::check();
    println!("{:?}, IPv6: {}, UPnP: {}", report.home, report.ipv6, report.upnp);
}
