//! Dev-OS fork: the app is called Marelle. The locale files keep upstream's
//! "Hydra" (so merges stay small) and the strings are renamed as they load.
//! What belongs to Hydra's own service keeps its name: the Hydra account
//! and its team. The support is Marelle's own, and nothing is sold: what
//! upstream offers with a subscription comes with the user's own server.

pub const NAME: &str = "Marelle";
const UPSTREAM: &str = "Hydra";

/// What follows "Hydra" when it names the service.
const SERVICES: &[&str] = &[
    " Cloud", " Recap", " Support", " Decky", " account", " team", " points",
];

/// What comes before "Hydra" when it names the service (French).
const SERVICES_BEFORE: &[&str] = &["compte ", "équipe de ", "Points ", "points "];

/// Namespaces that talk about the service only.
const SERVICE_NAMESPACES: &[&str] = &[];

/// Namespaces where every "Hydra" is the app or its own support.
const OWN_NAMESPACES: &[&str] = &["support.", "chat_window.", "feedback."];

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
    if OWN_NAMESPACES.iter().any(|ns| key.starts_with(ns)) {
        return replace(&text, false);
    }
    if !text.contains(UPSTREAM) || about_service(key) {
        return text;
    }
    rename_text(&text)
}

/// `text` with the app's name in place of "Hydra", except before a service's.
pub fn rename_text(text: &str) -> String {
    replace(text, true)
}

fn replace(text: &str, keep_services: bool) -> String {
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
        let service = keep_services
            && (SERVICES.iter().any(|s| after.starts_with(s))
                || SERVICES_BEFORE.iter().any(|s| before.ends_with(s)));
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

/// The strings about the subscription, in Marelle's words (French, else
/// English for the languages without their own).
pub fn own_words(code: &str, key: &str) -> Option<&'static str> {
    let (_, english, french) = WORDS.iter().find(|(k, _, _)| *k == key)?;
    Some(if code == "fr" { french } else { english })
}

const WORDS: &[(&str, &str, &str)] = &[
    (
        "game_details.downloader_requires_hydra_cloud",
        "Needs your own server",
        "Demande votre serveur",
    ),
    (
        "game_details.cloud_save_v2_subscription_required_title",
        "Your own server is needed",
        "Il faut votre serveur",
    ),
    (
        "game_details.cloud_save_v2_subscription_required_description",
        "Cloud saves are kept on your own server. Set it up in Settings > General.",
        "Les sauvegardes cloud sont gardées sur votre serveur. Réglez-le dans Réglages > Général.",
    ),
    (
        "game_details.settings_category_hydra_cloud",
        "Cloud saves",
        "Sauvegardes cloud",
    ),
    (
        "game_details.legacy_save_delete_description",
        "\"{{name}}\" will be permanently removed from the cloud. This action cannot be undone.",
        "« {{name}} » sera définitivement supprimé du cloud. Cette action est irréversible.",
    ),
    (
        "game_details.download_error_vikingfile_subscription_required",
        "VikingFile downloads need your own server.",
        "Les téléchargements VikingFile demandent votre serveur.",
    ),
    (
        "settings.cloud_saves_section_description",
        "Game saves backed up to the cloud. Restore writes a save back into one of your memory cards.",
        "Sauvegardes de jeux gardées dans le cloud. La restauration réécrit une sauvegarde dans l'une de vos cartes mémoire.",
    ),
    (
        "settings.cloud_subscription_required",
        "Your own server is needed to back up and restore emulator saves.",
        "Il faut votre serveur pour envoyer et restaurer les sauvegardes d'émulateur.",
    ),
    (
        "settings.cloud_backup_success",
        "Save backed up to the cloud",
        "Sauvegarde envoyée dans le cloud",
    ),
    (
        "settings.cloud_delete_description",
        "{{name}} will be permanently removed from the cloud. This cannot be undone.",
        "{{name}} sera définitivement supprimé du cloud. Cette action est irréversible.",
    ),
    (
        "settings.souvenir_sync_error_subscription_required",
        "This needs your own server.",
        "Cette fonction demande votre serveur.",
    ),
    (
        "user_profile.cloud_boost_chip",
        "+{{percent}}%",
        "+{{percent}} %",
    ),
    (
        "user_profile.edit_profile_banner_hint",
        "Shows behind your name. PNG, JPG, GIF or WebP.",
        "S'affiche derrière votre nom. PNG, JPG, GIF ou WebP.",
    ),
    (
        "user_profile.edit_profile_banner_cloud_title",
        "Banners come with your own server",
        "Les bannières viennent avec votre serveur",
    ),
    (
        "user_profile.edit_profile_banner_cloud_description",
        "Set it up in Settings > General.",
        "Réglez-le dans Réglages > Général.",
    ),
    (
        "user_profile.image_subscription_required",
        "Animated and background images need your own server.",
        "Les images animées ou de fond demandent votre serveur.",
    ),
    (
        "user_profile.souvenirs_cloud_title",
        "Keep your achievement moments",
        "Gardez vos moments de succès",
    ),
    (
        "user_profile.souvenirs_cloud_description",
        "With your own server, achievement screenshots show on your profile.",
        "Avec votre serveur, les captures de vos succès s'affichent sur votre profil.",
    ),
    (
        "user_profile.widgets_tile_cloud_title",
        "{{name}} comes with your own server",
        "{{name}} vient avec votre serveur",
    ),
    (
        "user_profile.widget_ach_souvenirs_cloud",
        "Souvenirs come with your own server",
        "Les souvenirs viennent avec votre serveur",
    ),
    (
        "achievement.subscription_needed",
        "This needs your own server",
        "Cette fonction demande votre serveur",
    ),
    ("hydra_cloud.hydra_cloud", "Your server", "Votre serveur"),
    (
        "hydra_cloud.hydra_cloud_feature_found",
        "This comes with your own server",
        "Cette fonction vient avec votre serveur",
    ),
];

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
            "Marelle Support"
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
