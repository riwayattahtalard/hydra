//! Dev-OS fork: the app is called Marelle. The locale files keep upstream's
//! "Hydra" (so merges stay small) and the strings are renamed as they load.
//! What belongs to Hydra's own service keeps its name: Hydra Cloud, the
//! Hydra account, its support and its team.

pub const NAME: &str = "Marelle";
const UPSTREAM: &str = "Hydra";

/// What follows "Hydra" when it names the service.
const SERVICES: &[&str] = &[
    " Cloud", " Recap", " Support", " Decky", " account", " team", " points",
];

/// What comes before "Hydra" when it names the service (French).
const SERVICES_BEFORE: &[&str] = &["compte ", "équipe de ", "Points ", "points "];

/// Namespaces that talk about the service only.
const SERVICE_NAMESPACES: &[&str] = &["support.", "chat_window.", "feedback.sent"];

/// Keys about the Hydra account or its server, wherever they are.
const SERVICE_KEYS: &[&str] = &[
    "account",
    "sign_in",
    "login",
    "auth",
    "decky",
    "official",
    "hydra_points",
    "epic_error_api",
    "two_factor",
    "update_reports",
    "usage_analytics",
];

fn about_service(key: &str) -> bool {
    SERVICE_NAMESPACES.iter().any(|ns| key.starts_with(ns))
        || SERVICE_KEYS.iter().any(|part| key.contains(part))
}

/// The string `key` as the app shows it.
pub fn rename(key: &str, text: String) -> String {
    if !text.contains(UPSTREAM) || about_service(key) {
        return text;
    }
    rename_text(&text)
}

/// `text` with the app's name in place of "Hydra", except before a service's.
pub fn rename_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(UPSTREAM) {
        let (before, tail) = rest.split_at(at);
        let after = &tail[UPSTREAM.len()..];
        out.push_str(before);
        let inside_word = before
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric())
            || after
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        let service = SERVICES.iter().any(|s| after.starts_with(s))
            || SERVICES_BEFORE.iter().any(|s| before.ends_with(s));
        if inside_word || service {
            out.push_str(UPSTREAM);
        } else {
            // French elides before the H: d'Hydra, qu'Hydra
            for apostrophe in ['\'', '’'] {
                if out.ends_with(apostrophe) {
                    let stem = out.len() - apostrophe.len_utf8();
                    if out[..stem].ends_with(['d', 'D', 'u', 'U']) {
                        out.truncate(stem);
                        out.push_str("e ");
                    }
                }
            }
            out.push_str(NAME);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_the_app_and_keeps_the_service() {
        assert_eq!(rename_text("Open Hydra"), "Open Marelle");
        assert_eq!(
            rename_text("Hydra Cloud and Hydra"),
            "Hydra Cloud and Marelle"
        );
        assert_eq!(rename_text("hydralauncher://x"), "hydralauncher://x");
        assert_eq!(rename_text("enableHydraPlaytime"), "enableHydraPlaytime");
        assert_eq!(
            rename("support.name", "Hydra Support".into()),
            "Hydra Support"
        );
        assert_eq!(
            rename("app.auth_window_failed", "The Hydra page".into()),
            "The Hydra page"
        );
    }

    #[test]
    fn french_keeps_the_service() {
        assert_eq!(
            rename_text("Liez votre compte Hydra à Hydra"),
            "Liez votre compte Hydra à Marelle"
        );
    }

    #[test]
    fn french_elisions_open_up() {
        assert_eq!(rename_text("les menus d'Hydra"), "les menus de Marelle");
        assert_eq!(
            rename_text("tant qu’Hydra tourne"),
            "tant que Marelle tourne"
        );
    }
}
