//! Dev-OS fork: the linked accounts whose games the library leaves out
//! (`hydra_core::library_stores`), one choice for both modes.

use std::cell::RefCell;

pub use hydra_core::library_stores::{Store, filled, shown};

const KEY: &str = "library-hidden-stores";

thread_local! {
    static HIDDEN: RefCell<Option<Vec<Store>>> = const { RefCell::new(None) };
}

fn saved() -> Vec<Store> {
    let keys: Vec<String> = crate::app::storage_get(KEY)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    keys.iter().filter_map(|key| Store::from_key(key)).collect()
}

/// None with a CSS theme: upstream's library has nowhere to bring them back.
pub fn hidden() -> Vec<Store> {
    if crate::custom_theme::current().is_some() {
        return Vec::new();
    }
    HIDDEN.with(|h| h.borrow_mut().get_or_insert_with(saved).clone())
}

fn set(stores: Vec<Store>) {
    let keys: Vec<&str> = stores.iter().map(|s| s.key()).collect();
    crate::app::storage_set(KEY, &serde_json::to_string(&keys).unwrap_or_default());
    HIDDEN.with(|h| *h.borrow_mut() = Some(stores));
}

pub fn toggle(store: Store) {
    let mut stores = hidden();
    if stores.contains(&store) {
        stores.retain(|s| *s != store);
    } else {
        stores.push(store);
    }
    set(stores);
}

pub fn show_all() {
    if !hidden().is_empty() {
        set(Vec::new());
    }
}
