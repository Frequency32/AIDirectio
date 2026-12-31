//! The key in the system's password store. The store opens when the user logs in, or asks for its password.

use std::{collections::HashMap, thread, time::Duration};

use oo7::{Keyring, dbus};

use crate::{Key, Problem};

const LABEL: &str = "AIDirectio chat key (without it, chats can't be opened)";
/// Long enough to type a password.
const PATIENCE: Duration = Duration::from_secs(300);

fn name() -> HashMap<&'static str, &'static str> {
    HashMap::from([
        ("application", "io.github.frequency32.aidirectio"),
        ("purpose", "chats"),
    ])
}

/// `make`: make a key if there is none.
pub fn get(make: bool) -> Result<Key, Problem> {
    ask(async move {
        let store = Keyring::host().await?;
        if let Some(key) = find(&store).await? {
            return key;
        }
        if !make {
            return Err(Problem::KeyMissing);
        }
        let mut key = Key::default();
        getrandom::fill(&mut key[..]).map_err(|_| Problem::NoStore)?;
        store.unlock().await?;
        store.create_item(LABEL, &name(), &key[..], false).await?;
        // Nothing may be encrypted with a key that wasn't really kept.
        find(&store).await?.unwrap_or(Err(Problem::NoStore))
    })
}

pub fn forget() -> Result<(), Problem> {
    ask(async {
        let store = Keyring::host().await?;
        store.unlock().await?;
        Ok(store.delete(&name()).await?)
    })
}

async fn find(store: &Keyring) -> Result<Option<Result<Key, Problem>>, Problem> {
    let Some(item) = store.search_items(&name()).await?.into_iter().next() else {
        return Ok(None);
    };
    if item.is_locked().await? {
        item.unlock().await?;
    }
    let secret = item.secret().await?;
    let key = <[u8; 32]>::try_from(secret.as_bytes()).map(Key::new);
    Ok(Some(key.map_err(|_| Problem::KeyMissing)))
}

/// Works from any thread, also from one that already runs asynchronous work.
fn ask<T: Send + 'static>(work: impl Future<Output = Result<T, Problem>> + Send + 'static) -> Result<T, Problem> {
    let asking = thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        let runtime = runtime.map_err(|_| Problem::NoStore)?;
        runtime.block_on(async {
            tokio::time::timeout(PATIENCE, work)
                .await
                .unwrap_or(Err(Problem::Locked))
        })
    });
    asking.join().unwrap_or(Err(Problem::NoStore))
}

impl From<oo7::Error> for Problem {
    fn from(error: oo7::Error) -> Self {
        match error {
            oo7::Error::DBus(dbus::Error::Dismissed | dbus::Error::Service(dbus::ServiceError::IsLocked(_))) => {
                Problem::Locked
            }
            _ => Problem::NoStore,
        }
    }
}
