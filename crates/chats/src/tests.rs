use super::*;

struct Place(PathBuf);
impl Place {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("aidirectio-chats-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Place(path)
    }
    fn store(&self, key: u8) -> Store {
        Store::new(&self.0, &Key::new([key; 32])).unwrap()
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn chat(text: &str) -> Chat {
    let mut chat = Chat::new(text).unwrap();
    chat.messages.push(Message {
        role: Role::User,
        text: text.into(),
    });
    chat
}

#[test]
fn a_saved_chat_comes_back_and_shows_nothing_outside() {
    let place = Place::new("back");
    let store = place.store(1);
    let mut one = chat("my secret garden");
    store.save(&mut one).unwrap();
    assert_eq!(store.load(&one.id).unwrap(), one);
    let file = files(&place.0).unwrap().remove(0);
    let bytes = fs::read(&file).unwrap();
    for word in ["secret", "garden", "user", "messages"] {
        assert!(!bytes.windows(word.len()).any(|part| part == word.as_bytes()), "{word}");
    }
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(&place.0).unwrap().permissions().mode() & 0o777, 0o700);

    // The same chat never looks the same twice, and its size says little.
    store.save(&mut one).unwrap();
    let again = fs::read(&file).unwrap();
    assert!(again != bytes && again.len() == bytes.len());
    let mut short = chat("hi");
    store.save(&mut short).unwrap();
    assert_eq!(fs::read(store.path(&short.id).unwrap()).unwrap().len(), bytes.len());
}

#[test]
fn changed_swapped_or_foreign_files_are_refused() {
    let place = Place::new("changed");
    let store = place.store(1);
    let (mut one, mut two) = (chat("one"), chat("two"));
    store.save(&mut one).unwrap();
    store.save(&mut two).unwrap();
    assert_eq!(place.store(2).load(&one.id), Err(Problem::Unreadable));

    let (first, second) = (store.path(&one.id).unwrap(), store.path(&two.id).unwrap());
    fs::copy(&second, &first).unwrap();
    assert_eq!(store.load(&one.id), Err(Problem::Unreadable));

    let good = fs::read(&second).unwrap();
    for position in [0, FORMAT.len(), FORMAT.len() + NONCE, good.len() - 1] {
        let mut bad = good.clone();
        bad[position] ^= 1;
        fs::write(&second, bad).unwrap();
        assert_eq!(store.load(&two.id), Err(Problem::Unreadable), "{position}");
    }
    for length in [0, 5, FORMAT.len() + 3, good.len() - 1] {
        fs::write(&second, &good[..length]).unwrap();
        assert_eq!(store.load(&two.id), Err(Problem::Unreadable), "{length}");
    }
    let (chats, unreadable) = store.list().unwrap();
    assert_eq!((chats.len(), unreadable), (0, 2));
}

#[test]
fn lists_the_newest_first_and_deletes() {
    let place = Place::new("list");
    let store = place.store(1);
    let (mut old, mut new) = (chat("old"), chat("new"));
    store.save(&mut old).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    store.save(&mut new).unwrap();
    let names = |store: &Store| -> Vec<String> { store.list().unwrap().0.into_iter().map(|one| one.name).collect() };
    assert_eq!(names(&store), ["new", "old"]);
    store.delete(&new.id).unwrap();
    store.delete(&new.id).unwrap();
    assert_eq!(names(&store), ["old"]);
    for id in [
        "",
        "../../etc/passwd",
        "A0000000000000000000000000000000",
        "0/00000000000000000000000000000.",
    ] {
        assert_eq!(store.load(id), Err(Problem::NotFound));
        assert_eq!(store.delete(id), Err(Problem::NotFound));
    }
}

#[test]
fn a_new_name_keeps_the_place_and_an_empty_file_is_never_made() {
    let place = Place::new("rename");
    let store = place.store(1);
    let (mut old, mut new) = (chat("old"), chat("new"));
    store.save(&mut old).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    store.save(&mut new).unwrap();
    store.rename(&old.id, "  My\n garden  ").unwrap();
    let chats = store.list().unwrap().0;
    assert_eq!((chats[0].name.as_str(), chats[1].name.as_str()), ("new", "My garden"));
    assert_eq!((chats[1].changed, &chats[1].messages), (old.changed, &old.messages));
    store.rename(&old.id, &"x".repeat(500)).unwrap();
    assert_eq!(store.load(&old.id).unwrap().name.len(), LONGEST_NAME);
    assert_eq!(
        store.rename("00000000000000000000000000000000", "x"),
        Err(Problem::NotFound)
    );
    assert_eq!(files(&place.0).unwrap().len(), 2);
}

#[test]
fn finds_every_word_in_names_and_messages() {
    let place = Place::new("search");
    let store = place.store(1);
    let mut garden = chat("Plants");
    garden.messages.push(Message {
        role: Role::Assistant,
        text: format!("{} ÄPFEL and İstanbul tulips {}", "word ".repeat(20), "end ".repeat(40)),
    });
    store.save(&mut garden).unwrap();
    store.save(&mut chat("something else")).unwrap();
    let find = |words: &str| -> Vec<String> { store.search(words).unwrap().into_iter().map(|one| one.1).collect() };
    let places = find("tulips äpfel");
    assert_eq!(places.len(), 1);
    assert!(
        places[0].starts_with('…') && places[0].contains("tulips") && places[0].ends_with('…'),
        "{places:?}"
    );
    assert_eq!(find("plants tulips").len(), 1);
    assert_eq!(find("PLANTS"), ["Plants"]);
    assert!(find("tulips missing").is_empty());
    assert_eq!(find("e").len(), 2);
}

#[test]
fn a_name_is_the_first_line_shortened() {
    assert_eq!(chat("  Hello there\nmore").name, "Hello there");
    let long = "é".repeat(50);
    assert_eq!(chat(&long).name, format!("{}…", "é".repeat(40)));
}

/// Needs a password store, and changes it: run it only in a session of its own.
#[test]
#[ignore]
fn the_key_lives_in_the_password_store() {
    let place = Place::new("store");
    let mut one = chat("kept");
    open(&place.0).unwrap().save(&mut one).unwrap();
    // The same key again.
    assert_eq!(open(&place.0).unwrap().load(&one.id).unwrap(), one);
    // With chats but without their key, no new one is made.
    key::forget().unwrap();
    assert_eq!(open(&place.0).err(), Some(Problem::KeyMissing));
    delete_all(&place.0).unwrap();
    assert!(open(&place.0).unwrap().list().unwrap().0.is_empty());
    delete_all(&place.0).unwrap();
}

#[test]
fn a_long_chat_is_shortened_from_the_start() {
    let say = |role, text: &str| Message {
        role,
        text: text.into(),
    };
    let chat = [
        say(Role::User, "first"),
        say(Role::Assistant, "answer"),
        say(Role::User, "second"),
    ];
    let texts = |most| -> Vec<&str> { latest(&chat, most).iter().map(|one| one.text.as_str()).collect() };
    assert_eq!(texts(100), ["first", "answer", "second"]);
    // Never beginning with an answer.
    assert_eq!(texts(12), ["second"]);
    assert_eq!(texts(1), ["second"]);
}

#[test]
fn window_and_phone_dont_undo_each_other() {
    let place = Place::new("both");
    let store = place.store(1);
    let id = store.add(None, "hello").unwrap().id;
    let model = Model {
        source: "list".into(),
        name: "a".into(),
    };
    // Renamed and continued elsewhere while an answer is written.
    store.rename(&id, "Mine").unwrap();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| store.add(Some(&id), "more").unwrap());
        }
    });
    let chat = store.keep(&id, "answer".into(), model.clone()).unwrap();
    assert_eq!((chat.name.as_str(), chat.messages.len()), ("Mine", 10));
    // An answer doesn't bring a deleted chat back.
    store.delete(&id).unwrap();
    assert_eq!(store.keep(&id, "answer".into(), model), Err(Problem::NotFound));
}
