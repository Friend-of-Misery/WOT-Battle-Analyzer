use eframe::egui;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    provider: Provider,
    custom: String,
    region: Region,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Provider {
    #[default]
    Life,
    Tomato,
    Official,
    Charts,
    Custom,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Region {
    #[default]
    EU,
    NA,
    Asia,
}

impl Search {
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        use Provider::*;
        ui.heading(crate::i18n::rich("Spielersuche für beide Teams"));
        let options = [
            (Life, "WoT-Life"),
            (Tomato, "Tomato.gg"),
            (Official, "World of Tanks"),
            (Charts, "WoTCharts (EU)"),
            (Custom, "Eigene URL"),
            (Off, "Aus"),
        ];
        ui.horizontal_wrapped(|ui| {
            let label = options.iter().find(|o| o.0 == self.provider).unwrap().1;
            egui::ComboBox::from_id_salt("profile_site")
                .selected_text(crate::i18n::text(label))
                .show_ui(ui, |ui| {
                    for (value, label) in options {
                        ui.selectable_value(&mut self.provider, value, crate::i18n::text(label));
                    }
                });
            if !matches!(self.provider, Charts | Off) {
                for (region, name) in [
                    (Region::EU, "EU"),
                    (Region::NA, "NA"),
                    (Region::Asia, "ASIA"),
                ] {
                    ui.selectable_value(&mut self.region, region, name);
                }
            }
        });
        if self.provider == Custom {
            ui.add(
                egui::TextEdit::singleline(&mut self.custom)
                    .desired_width(f32::INFINITY)
                    .hint_text("https://example.org/{region}/player/{name}-{id}"),
            );
            ui.label("HTTPS · {name} / {id} · {region} = eu / na / asia");
            if self.url("Player", Some(123)).is_none() {
                ui.colored_label(crate::ui::RED, crate::i18n::text("Ungültige Profil-URL"));
            }
        }
    }

    pub fn url(&self, name: &str, id: Option<u64>) -> Option<String> {
        use Provider::*;
        let (region, domain) = match self.region {
            Region::EU => ("eu", "eu"),
            Region::NA => ("na", "com"),
            Region::Asia => ("asia", "asia"),
        };
        let name = name.trim();
        let name = (!name.is_empty()
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .then_some(name);
        let id = id.filter(|v| *v > 0);
        Some(match self.provider {
            Off => return None,
            Life => format!("https://en.wot-life.com/{region}/player/{}-{}/", name?, id?),
            Tomato => format!(
                "https://tomato.gg/stats/{}/{}-{}",
                region.to_ascii_uppercase(),
                name?,
                id?
            ),
            Official => format!(
                "https://worldoftanks.{domain}/en/community/accounts/{}-{}/",
                id?, name?
            ),
            Charts => format!("https://wotcharts.eu/Player?name={}", name?),
            Custom => {
                let mut link = self.custom.trim().to_owned();
                let (host, path) = link.strip_prefix("https://")?.split_once('/')?;
                if host.is_empty()
                    || !host
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
                    || !(path.contains("{name}") || path.contains("{id}"))
                {
                    return None;
                }
                if link.contains("{name}") {
                    link = link.replace("{name}", name?);
                }
                if link.contains("{id}") {
                    link = link.replace("{id}", &id?.to_string());
                }
                link = link.replace("{region}", region);
                if link.contains(['{', '}']) || link.chars().any(char::is_whitespace) {
                    return None;
                }
                url::Url::parse(&link).ok()?.to_string()
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles_require_matching_data() {
        let mut s = Search::default();
        assert_eq!(
            s.url("Fox_1", Some(77)).unwrap(),
            "https://en.wot-life.com/eu/player/Fox_1-77/"
        );
        assert!(s.url("Fox", None).is_none());
        s.provider = Provider::Tomato;
        assert_eq!(
            s.url("Fox", Some(77)).unwrap(),
            "https://tomato.gg/stats/EU/Fox-77"
        );
        s.provider = Provider::Official;
        assert_eq!(
            s.url("Fox", Some(77)).unwrap(),
            "https://worldoftanks.eu/en/community/accounts/77-Fox/"
        );
        s.provider = Provider::Charts;
        assert_eq!(
            s.url("Fox", None).unwrap(),
            "https://wotcharts.eu/Player?name=Fox"
        );
        s.provider = Provider::Custom;
        s.custom = "https://example.org/{region}/{name}".into();
        assert_eq!(s.url("Fox", None).unwrap(), "https://example.org/eu/Fox");
        assert!(s.url("../x", None).is_none());
        s.custom = "file:///tmp/{name}".into();
        assert!(s.url("Fox", None).is_none());
    }
}
