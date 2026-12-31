//! Stands in for the desktop app in tests: keeps chats in a folder and answers devices, but with a key that everyone
//! knows. `desk <folder>`

use std::{path::Path, time::Duration};

use aidirectio_chats::{Key, Store, desk};
use aidirectio_gateway::{SOCKET, client, desk::Reply};

fn main() {
    let folder = std::env::args().nth(1).expect("a folder");
    let store = Store::new(Path::new(&folder), &Key::new([7; 32])).expect("a folder for the chats");
    loop {
        let _ = client::sit_at_desk(Path::new(SOCKET), |asked| {
            let Ok(ask) = serde_json::from_value(asked) else {
                return Reply::Problem("failed".into());
            };
            desk::answer(&store, ask).map_or_else(|word| Reply::Problem(word.into()), Reply::Fine)
        });
        std::thread::sleep(Duration::from_millis(500));
    }
}
