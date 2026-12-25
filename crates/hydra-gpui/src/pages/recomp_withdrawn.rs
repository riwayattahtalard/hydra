//! Dev-OS fork: a port the catalog no longer has, its authors having taken it
//! down for instance. Its page says so, instead of an install that can only
//! fail; a copy that is already here still starts.

use hydra_db::keys;
use hydra_recomp::model::{Catalog, CatalogItem};
use serde_json::Value;

use crate::app;
use crate::marelle::say;

/// What is left of it: its name and pictures in the library. None when it is
/// in the catalog, or when there is no catalog to tell. Worker thread.
pub fn item(catalog: &Catalog, object_id: &str, slug: &str) -> Option<CatalogItem> {
    if catalog.items.is_empty()
        || !hydra_recomp::is_catalog_object_id(object_id)
        || catalog
            .items
            .iter()
            .any(|i| i.slug == slug || i.object_id == object_id)
    {
        return None;
    }
    let db = app::db();
    let key = keys::game("launchbox", object_id);
    let game: Option<Value> = db.get_in(keys::GAMES, &key);
    let assets: Option<Value> = db.get_in(keys::GAME_SHOP_ASSETS, &key);
    Some(left(
        object_id,
        slug,
        game.unwrap_or_default(),
        assets.unwrap_or_default(),
    ))
}

fn left(object_id: &str, slug: &str, game: Value, assets: Value) -> CatalogItem {
    let text = |from: &Value, key: &str| {
        from.get(key)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    let name = text(&game, "title").unwrap_or_else(|| slug.to_string());
    CatalogItem {
        id: slug.into(),
        slug: slug.into(),
        object_id: object_id.into(),
        name,
        icon_url: text(&game, "iconUrl").or_else(|| text(&assets, "iconUrl")),
        cover_url: text(&assets, "coverImageUrl"),
        hero_url: text(&assets, "libraryHeroImageUrl"),
        logo_url: text(&assets, "logoImageUrl"),
        ..Default::default()
    }
}

/// An item of the catalog always has a repo.
pub fn is(item: &CatalogItem) -> bool {
    item.repo.is_empty() && item.emulator.is_none()
}

/// UI thread, as every text.
pub fn note() -> &'static str {
    say(
        "This port was removed from the catalog, so Marelle can't download it any more. A copy you already have still works.",
        "Ce portage a été retiré du catalogue : Marelle ne peut plus le télécharger. Une copie que vous avez déjà fonctionne toujours.",
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn it_keeps_its_name_and_pictures_and_offers_nothing() {
        let item = left(
            "ext_gone",
            "gone",
            json!({ "title": "Gone", "iconUrl": null }),
            json!({ "coverImageUrl": "cover" }),
        );
        assert_eq!((item.name.as_str(), item.version.as_str()), ("Gone", ""));
        assert_eq!(item.cover_url.as_deref(), Some("cover"));
        assert!(is(&item));
        assert!(!hydra_recomp::filters::has_update(
            Some("0.9"),
            &item.version
        ));
        assert_eq!(left("ext_x", "x", Value::Null, Value::Null).name, "x");
    }
}
