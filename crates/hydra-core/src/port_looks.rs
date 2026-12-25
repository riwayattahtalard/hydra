//! Dev-OS fork: the names and pictures of the catalog's ports (`ext_…`) in the
//! servers' answers. No server knows them: it gives the id as the title, and
//! no picture. The app has the catalog, so what is missing is filled in as an
//! answer comes in, for every page at once (profiles, friends, leaderboards).

use std::sync::OnceLock;

use serde_json::{Map, Value};

pub const PREFIX: &str = "ext_";

#[derive(Clone, Debug, Default)]
pub struct Look {
    pub title: String,
    pub cover: Option<String>,
    pub hero: Option<String>,
    pub logo: Option<String>,
    pub icon: Option<String>,
}

type Lookup = fn(&str) -> Option<Look>;

static LOOKUP: OnceLock<Lookup> = OnceLock::new();

/// Who knows the ports, by object id. Asked from the workers that call the
/// server.
pub fn set_lookup(lookup: Lookup) {
    let _ = LOOKUP.set(lookup);
}

pub(crate) fn fill(answer: &mut Value) {
    if let Some(lookup) = LOOKUP.get() {
        fill_with(answer, lookup);
    }
}

fn fill_with(value: &mut Value, lookup: &dyn Fn(&str) -> Option<Look>) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| fill_with(item, lookup)),
        Value::Object(map) => {
            fill_map(map, lookup);
            map.values_mut().for_each(|item| fill_with(item, lookup));
        }
        _ => {}
    }
}

/// Only fields the answer has, and only when they say nothing.
fn fill_map(map: &mut Map<String, Value>, lookup: &dyn Fn(&str) -> Option<Look>) {
    for key in ["title", "gameTitle"] {
        if let Some(Value::String(title)) = map.get_mut(key)
            && title.starts_with(PREFIX)
            && let Some(look) = lookup(title)
        {
            *title = look.title;
        }
    }
    let Some(look) = map
        .get("objectId")
        .and_then(Value::as_str)
        .filter(|id| id.starts_with(PREFIX))
        .and_then(lookup)
    else {
        return;
    };
    for (key, picture) in [
        ("coverImageUrl", &look.cover),
        ("libraryImageUrl", &look.cover),
        ("libraryHeroImageUrl", &look.hero),
        ("heroImageUrl", &look.hero),
        ("logoImageUrl", &look.logo),
        ("iconUrl", &look.icon),
        ("gameIconUrl", &look.icon),
    ] {
        if let Some(url) = map.get_mut(key).filter(|url| url.is_null())
            && let Some(picture) = picture
        {
            *url = Value::String(picture.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn lookup(id: &str) -> Option<Look> {
        (id == "ext_longshot").then(|| Look {
            title: "Longshot".into(),
            cover: Some("cover".into()),
            icon: Some("icon".into()),
            ..Default::default()
        })
    }

    #[test]
    fn a_port_gets_its_name_and_pictures_wherever_it_is() {
        let mut answer = json!({
            "library": [
                { "objectId": "ext_longshot", "title": "ext_longshot", "coverImageUrl": null, "logoImageUrl": null },
                { "objectId": "ext_unknown", "title": "ext_unknown", "coverImageUrl": null },
                { "objectId": "400", "title": "Portal", "coverImageUrl": null },
            ],
            "notice": { "gameTitle": "ext_longshot" },
        });
        fill_with(&mut answer, &lookup);
        assert_eq!(
            answer,
            json!({
                "library": [
                    { "objectId": "ext_longshot", "title": "Longshot", "coverImageUrl": "cover", "logoImageUrl": null },
                    { "objectId": "ext_unknown", "title": "ext_unknown", "coverImageUrl": null },
                    { "objectId": "400", "title": "Portal", "coverImageUrl": null },
                ],
                "notice": { "gameTitle": "Longshot" },
            })
        );
    }

    #[test]
    fn what_the_server_says_stays() {
        let given =
            json!({ "objectId": "ext_longshot", "title": "My title", "coverImageUrl": "mine" });
        let mut answer = given.clone();
        fill_with(&mut answer, &lookup);
        assert_eq!(answer, given);
    }
}
