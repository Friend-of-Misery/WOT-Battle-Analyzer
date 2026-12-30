use anyhow::Result;
use eframe::egui::{self, RichText};
use serde_json::Value;
use std::{path::Path, sync::mpsc};
use wot_insights::{
    replay::{Battle, single_vehicle_result},
    replay_data::{self, Document},
    store::Store,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Participants,
    Overview,
    OwnValues,
    Original,
}

#[derive(Default)]
pub struct State {
    pub(crate) key: String,
    pub(crate) minimized: bool,
    pub(crate) maximized: bool,
    receiver: Option<mpsc::Receiver<Result<Document>>>,
    document: Option<Document>,
    error: Option<String>,
    search: String,
    binary_page: usize,
    tab: Tab,
    hide_explanations: bool,
    participant_sort: ParticipantSort,
}

impl State {
    pub fn select(&mut self, database: &Path, battle: &Battle) {
        if self.key != battle.key {
            *self = Self {
                key: battle.key.clone(),
                ..Default::default()
            };
            let (sender, receiver) = mpsc::channel();
            self.receiver = Some(receiver);
            let database = database.to_owned();
            let battle = battle.clone();
            std::thread::spawn(move || {
                let _ =
                    sender.send(Store::open(&database).and_then(|s| s.battle_document(&battle)));
            });
        }
        match self.receiver.as_ref().map(|r| r.try_recv()) {
            Some(Ok(result)) => {
                self.receiver = None;
                match result {
                    Ok(document) => self.document = Some(document),
                    Err(error) => self.error = Some(wot_insights::tr_format!("{error:#}")),
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.receiver = None;
                self.error =
                    Some("Laden unterbrochen. Details schließen und erneut öffnen.".into());
            }
            _ => {}
        }
    }

    pub fn total_xp(&self) -> Option<i64> {
        let result = self.document.as_ref()?.blocks.get(1)?;
        let (_, stats) = single_vehicle_result(result)?;
        stats["xp"].as_i64()
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        battle: &Battle,
        profiles: &crate::player_search::Search,
    ) {
        ui.heading(crate::i18n::rich(crate::ui::tank_name(&battle.tank)));
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::i18n::widget(&battle.map));
            ui.separator();
            ui.label(crate::i18n::widget(&battle.date));
            ui.separator();
            ui.label(crate::i18n::widget(&battle.player));
            ui.separator();
            let (result, color) = match battle.result.as_deref() {
                Some("win") => ("Sieg", crate::ui::GREEN),
                Some("loss") => ("Niederlage", crate::ui::RED),
                Some("draw") => ("Unentschieden", ui.visuals().text_color()),
                _ => ("Endergebnis offen", ui.visuals().weak_text_color()),
            };
            ui.colored_label(
                color,
                egui::RichText::from(crate::i18n::rich(
                    RichText::new(crate::i18n::text(result)).strong(),
                ))
                .strong(),
            );
        });
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in [
                (Tab::Participants, "Gefecht & Teilnehmer"),
                (Tab::Overview, "Übersicht"),
                (Tab::OwnValues, "Eigene Werte"),
                (Tab::Original, "Originaldaten"),
            ] {
                ui.selectable_value(&mut self.tab, tab, crate::i18n::widget(label));
            }
        });
        ui.separator();
        if self.tab == Tab::Overview {
            overview(ui, battle, self.total_xp());
            return;
        }
        if self.receiver.is_some() {
            ui.spinner();
            ui.label(crate::i18n::widget(
                "Vollständige Daten werden aus Replay oder Archiv geladen …",
            ));
            return;
        }
        if let Some(error) = &self.error {
            ui.label(error);
            if ui.button(crate::i18n::widget("Erneut laden")).clicked() {
                self.key.clear();
                self.error = None;
            }
            return;
        }
        let Some(document) = &self.document else {
            return;
        };
        if self.tab == Tab::OwnValues {
            own_values(ui, battle, document);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(crate::i18n::widget(if self.tab == Tab::Participants {
                        "Spieler / Panzer"
                    } else {
                        "Feldname, Wert oder Bedeutung …"
                    }))
                    .desired_width(330.),
            );
            if ui.button(crate::i18n::widget("Suche leeren")).clicked() {
                self.search.clear();
            }
            if self.tab == Tab::Participants {
                ui.checkbox(
                    &mut self.participant_sort.group_teams,
                    crate::i18n::widget("Freund und Feind getrennt halten"),
                );
            }
            if self.tab == Tab::Original
                && ui.button(crate::i18n::widget("JSON kopieren")).clicked()
            {
                ui.ctx()
                    .copy_text(serde_json::to_string_pretty(&document.blocks).unwrap_or_default());
            }
        });
        if self.tab == Tab::Participants {
            ui.horizontal(|ui| {
                ui.label(crate::i18n::widget("Erfahrung gesamt"));
                ui.strong(
                    self.total_xp()
                        .map(|n| grouped(&n.to_string()))
                        .unwrap_or_else(|| "–".into()),
                );
            });
            participant_table(
                ui,
                document,
                &self.search.trim().to_lowercase(),
                &mut self.participant_sort,
                profiles,
            );
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let mut explanations = !self.hide_explanations;
            ui.checkbox(
                &mut explanations,
                crate::i18n::widget("Erklärungen anzeigen"),
            );
            self.hide_explanations = !explanations;
        });
        let search = self.search.trim().to_lowercase();
        let options = Options {
            explanations: !self.hide_explanations,
        };
        ui.add_space(8.);
        for (index, block) in document.blocks.iter().enumerate() {
            let name = match index {
                0 => "Gefechtsbeginn, Karte, Server und Teilnehmer".to_owned(),
                1 => "Vollständige Endergebnisse – eigene Daten, Teams und alle Teilnehmer"
                    .to_owned(),
                _ => wot_insights::tr_format!("Zusätzlicher JSON-Block {index}"),
            };
            let header = egui::CollapsingHeader::new(name).id_salt(("json_block", index));
            let header = if search.is_empty() {
                header
            } else {
                header.open(Some(true))
            };
            header.show(ui, |ui| {
                tree(
                    ui,
                    &wot_insights::tr_format!("JSON-Block {index}"),
                    block,
                    &wot_insights::tr_format!("block/{index}"),
                    &search,
                    true,
                    options,
                )
            });
        }
        egui::CollapsingHeader::new(crate::i18n::widget("Dateiinformationen")).show(ui, |ui| {
            ui.label(wot_insights::tr_format!("Quelle: {}", document.source));
            ui.label(wot_insights::tr_format!("{} JSON-Blöcke · {} Bytes Originaldatei · {} Bytes binärer Rest", document.blocks.len(), grouped(&document.original_size.to_string()), grouped(&document.stream.len().to_string())));
            ui.weak(crate::i18n::rich("Unbekannte Felder, leere Listen und Nullwerte bleiben vollständig erhalten. Noch nicht geprüfte Bedeutungen sind gekennzeichnet."));
        });
        egui::CollapsingHeader::new(crate::i18n::widget("Binärer Gefechtsverlauf – Rohdaten, noch nicht vollständig entschlüsselt"))
            .id_salt("binary_stream").show(ui, |ui| {
                ui.label(crate::i18n::widget("Dieser Bereich enthält den unveränderten binären Rest der Replaydatei, einschließlich seiner Format-/Kompressionsdaten. Positionen, Kamera, Chat und Ereignisse werden daraus bisher nicht vollständig dekodiert. Die Bytes sind vollständig erhalten; eine inhaltliche Erklärung jedes Pakets ist derzeit noch nicht möglich."));
                let pages = document.stream.len().div_ceil(256).max(1);
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::widget("Zurück")).clicked() { self.binary_page = self.binary_page.saturating_sub(1); }
                    ui.label(crate::i18n::widget("Seite (ab 0)"));
                    ui.add(egui::DragValue::new(&mut self.binary_page).range(0..=pages-1));
                    if ui.button(crate::i18n::widget("Weiter")).clicked() { self.binary_page = (self.binary_page + 1).min(pages-1); }
                    ui.label(wot_insights::tr_format!("von {} Seiten", grouped(&pages.to_string())));
                });
                self.binary_page = self.binary_page.min(pages-1);
                let start = (self.binary_page * 256).min(document.stream.len());
                let end = (start + 256).min(document.stream.len());
                for (index, chunk) in document.stream[start..end].chunks(16).enumerate() {
                    ui.monospace(format!("{:08X}  {}", start + index * 16, chunk.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")));
                }
            });
    }
}

#[derive(Clone, Copy)]
struct Options {
    explanations: bool,
}

fn overview(ui: &mut egui::Ui, battle: &Battle, total_xp: Option<i64>) {
    let metrics = [
        ("Schaden", battle.damage),
        ("Assist", battle.assist),
        ("Abschüsse", battle.kills),
        ("Basis-XP", battle.base_xp),
    ];
    ui.columns(4, |columns| {
        for (column, (label, value)) in columns.iter_mut().zip(metrics) {
            egui::Frame::group(column.style())
                .fill(crate::ui::CARD)
                .inner_margin(12.)
                .show(column, |ui| {
                    ui.set_min_width((ui.available_width() - 8.).max(60.));
                    ui.weak(crate::i18n::rich(label));
                    ui.label(crate::i18n::widget(
                        RichText::new(crate::i18n::text(
                            value
                                .map(|n| grouped(&n.to_string()))
                                .unwrap_or_else(|| "–".into()),
                        ))
                        .size(26.)
                        .strong(),
                    ));
                });
        }
    });
    ui.add_space(14.);
    ui.columns(2, |columns| {
        egui::Frame::group(columns[0].style())
            .fill(crate::ui::CARD)
            .inner_margin(12.)
            .show(&mut columns[0], |ui| {
                ui.strong(crate::i18n::rich("Treffer & Überleben"));
                ui.add_space(8.);
                for (label, value) in [
                    ("Schüsse", battle.shots),
                    ("Direkte Treffer", battle.hits),
                    ("Durchschläge", battle.penetrations),
                    ("Erhaltener Schaden", battle.received),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::widget(label));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.strong(crate::i18n::rich(
                                value
                                    .map(|n| grouped(&n.to_string()))
                                    .unwrap_or_else(|| "–".into()),
                            ));
                        });
                    });
                }
                if let Some(percentage) =
                    wot_insights::accuracy::percentage(battle.hits, battle.shots)
                {
                    ui.add_space(8.);
                    ui.add(
                        egui::ProgressBar::new((percentage / 100.).clamp(0., 1.) as f32)
                            .text(wot_insights::tr_format!("Trefferquote {percentage:.1} %")),
                    );
                }
            });
        egui::Frame::group(columns[1].style())
            .fill(crate::ui::CARD)
            .inner_margin(12.)
            .show(&mut columns[1], |ui| {
                ui.strong(crate::i18n::rich("Credits-Bilanz"));
                ui.add_space(8.);
                if let Some(economy) = &battle.economy {
                    for (label, value) in [
                        ("Einnahmen", economy.gross),
                        ("Ausgaben", economy.expenses().map(|n| -n)),
                        ("Bilanz", economy.net()),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::widget(label));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let color = if value.is_some_and(|n| n < 0) {
                                        crate::ui::RED
                                    } else {
                                        ui.visuals().text_color()
                                    };
                                    ui.label(crate::i18n::widget(
                                        RichText::new(crate::i18n::text(
                                            value
                                                .map(|n| grouped(&n.to_string()))
                                                .unwrap_or_else(|| "–".into()),
                                        ))
                                        .strong()
                                        .color(color)
                                        .size(if label == "Bilanz" { 22. } else { 16. }),
                                    ));
                                },
                            );
                        });
                    }
                    ui.add_space(8.);
                    ui.weak(crate::i18n::rich(
                        "Boni sind in den Einnahmen bereits enthalten.",
                    ));
                } else {
                    ui.weak(crate::i18n::rich(
                        "Für dieses Gefecht liegt noch keine Credits-Abrechnung vor.",
                    ));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::widget("Erfahrung gesamt"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.strong(crate::i18n::rich(
                            total_xp
                                .map(|n| grouped(&n.to_string()))
                                .unwrap_or_else(|| "–".into()),
                        ));
                    });
                });
            });
    });
}

struct ParticipantSort {
    group_teams: bool,
    column: usize,
    descending: bool,
}
impl Default for ParticipantSort {
    fn default() -> Self {
        Self {
            group_teams: true,
            column: 0,
            descending: false,
        }
    }
}
impl ParticipantSort {
    fn select(&mut self, column: usize) {
        if self.column == column {
            self.descending = !self.descending;
        } else {
            self.column = column;
            self.descending = (4..=8).contains(&column);
        }
    }
}
fn participant_table(
    ui: &mut egui::Ui,
    document: &Document,
    search: &str,
    sorting: &mut ParticipantSort,
    profiles: &crate::player_search::Search,
) {
    let Some(header) = document.blocks.first() else {
        return;
    };
    let result = document
        .blocks
        .get(1)
        .map(|v| v.as_array().and_then(|a| a.first()).unwrap_or(v));
    let vehicles = header["vehicles"].as_object();
    let results = result.and_then(|r| r["vehicles"].as_object());
    let mut ids = std::collections::BTreeSet::new();
    for source in [vehicles, results].into_iter().flatten() {
        ids.extend(source.keys());
    }
    let own_team = vehicles
        .and_then(|vehicles| {
            vehicles
                .values()
                .find(|v| v["name"] == header["playerName"])
        })
        .and_then(|v| v["team"].as_i64());
    let mut ids: Vec<_> = ids.into_iter().collect();
    ids.sort_by_key(|id| {
        let team = header["vehicles"][*id]["team"].as_i64();
        (team != own_team, team, (*id).clone())
    });
    struct Row {
        profile: Option<String>,
        shown: String,
        real: String,
        relation: &'static str,
        tank: String,
        values: [Option<i64>; 5],
        survived: Option<bool>,
        own: bool,
        group: usize,
        fill: egui::Color32,
    }
    let text = |v: &Value, field: &str| {
        v[field]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let mut visible = Vec::new();
    let mut stripes = [0usize; 3];
    for id in ids {
        let h = &header["vehicles"][id];
        let records = results.and_then(|r| r.get(id)).unwrap_or(&Value::Null);
        let rows: Vec<&Value> = match records.as_array() {
            Some(rows) => rows.iter().collect(),
            None if records.is_object() => vec![records],
            _ => Vec::new(),
        };
        let total = |field: &str| -> Option<i64> {
            if rows.is_empty() {
                return None;
            }
            rows.iter().try_fold(0i64, |sum, row| {
                sum.checked_add(row[field].as_i64().filter(|v| *v >= 0)?)
            })
        };
        let account = rows
            .first()
            .and_then(|r| r["accountDBID"].as_u64())
            .or_else(|| h["accountDBID"].as_u64());
        let player = account.and_then(|id| result.map(|r| &r["players"][id.to_string()]));
        let shown = player
            .and_then(|p| text(p, "name"))
            .or_else(|| text(h, "fakeName"))
            .or_else(|| text(h, "name"))
            .unwrap_or_else(|| "–".into());
        let real = player
            .and_then(|p| text(p, "realName"))
            .unwrap_or_else(|| "–".into());
        let team = h["team"]
            .as_i64()
            .or_else(|| rows.first().and_then(|r| r["team"].as_i64()))
            .or_else(|| player.and_then(|p| p["team"].as_i64()));
        let (relation, group) = match (own_team, team) {
            (Some(own), Some(team)) if own == team => ("Mitspieler", 0),
            (Some(_), Some(_)) => ("Gegner", 1),
            _ => ("–", 2),
        };
        let tank_id = h["vehicleType"]
            .as_str()
            .unwrap_or("–")
            .replacen(':', "-", 1);
        let tank = crate::ui::tank_name(&tank_id);
        let searchable = format!("{shown} {real} {tank_id} {tank} {relation}").to_lowercase();
        if !search.is_empty() && !searchable.contains(search) {
            continue;
        }
        let darker = stripes[group] % 2 == 1;
        stripes[group] += 1;
        let fill = participant_fill(group, darker);
        let assist = total("damageAssistedRadio")
            .and_then(|radio| radio.checked_add(total("damageAssistedTrack")?))
            .and_then(|assist| assist.checked_add(total("damageAssistedStun")?));
        let own = h["name"].as_str().is_some() && h["name"] == header["playerName"];
        let profile = if matches!(group, 0 | 1) && !own {
            let name = if real != "–" {
                &real
            } else if text(h, "fakeName").is_some() {
                ""
            } else {
                &shown
            };
            profiles.url(name, account)
        } else {
            None
        };
        visible.push(Row {
            profile,
            shown,
            real,
            relation,
            tank,
            values: [
                total("damageDealt"),
                assist,
                total("kills"),
                total("xp"),
                total("mileage"),
            ],
            survived: replay_data::survived(records),
            own,
            group,
            fill,
        });
    }
    // Team grouping is independent of the chosen column and sort direction.
    visible.sort_by(|a, b| {
        let order = match sorting.column {
            0 => a.shown.to_lowercase().cmp(&b.shown.to_lowercase()),
            1 => a.real.to_lowercase().cmp(&b.real.to_lowercase()),
            2 => a.relation.cmp(b.relation),
            3 => a.tank.to_lowercase().cmp(&b.tank.to_lowercase()),
            4..=8 => compare_optional(
                a.values[sorting.column - 4],
                b.values[sorting.column - 4],
                sorting.descending,
            ),
            9 => compare_optional(a.survived, b.survived, sorting.descending),
            _ => std::cmp::Ordering::Equal,
        };
        let order = if sorting.descending && sorting.column < 4 {
            order.reverse()
        } else {
            order
        };
        let team_order = if sorting.group_teams {
            a.group.cmp(&b.group)
        } else {
            std::cmp::Ordering::Equal
        };
        team_order.then(order).then_with(|| a.shown.cmp(&b.shown))
    });
    let mut stripes = [0usize; 3];
    for row in &mut visible {
        row.fill = participant_fill(row.group, stripes[row.group] % 2 == 1);
        stripes[row.group] += 1;
    }
    ui.strong(crate::i18n::rich("Teilnehmervergleich"));
    ui.weak(crate::i18n::rich(
        "Fahrstrecke laut Ergebnisdaten. Einheit noch nicht bestätigt; fehlende Werte: –.",
    ));
    let row_colors: Vec<_> = visible.iter().map(|row| row.fill).collect();
    let heading_color = egui::Color32::WHITE;
    let mut clicked_column = None;
    egui::ScrollArea::horizontal()
        .id_salt("participant_comparison_scroll")
        .show(ui, |ui| {
            egui::Grid::new("participant_comparison")
                .num_columns(10)
                .min_row_height(30.)
                .spacing([16., 8.])
                .with_row_color(move |row, _| {
                    if row == 0 {
                        Some(crate::ui::SIDEBAR)
                    } else {
                        row_colors.get(row - 1).copied()
                    }
                })
                .show(ui, |ui| {
                    ui.spacing_mut().button_padding = egui::vec2(5., 4.);
                    for (column, title) in [
                        "Name im Gefecht",
                        "Klartextname",
                        "Team",
                        "Panzer",
                        "Schaden",
                        "Assist",
                        "Abschüsse",
                        "Basis-XP",
                        "Fahrstrecke",
                        "Überlebt",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let arrow = if sorting.column == column {
                            if sorting.descending { " ▼" } else { " ▲" }
                        } else {
                            ""
                        };
                        let label = format!("{}{arrow}", crate::i18n::text(title));
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(label).strong().color(heading_color),
                                )
                                .fill(crate::ui::CARD),
                            )
                            .clicked()
                        {
                            clicked_column = Some(column);
                        }
                    }
                    ui.end_row();
                    ui.visuals_mut().override_text_color = Some(egui::Color32::WHITE);
                    for row in visible {
                        let color = match row.group {
                            0 => crate::ui::GREEN,
                            1 => crate::ui::RED,
                            _ => egui::Color32::WHITE,
                        };
                        for name in [&row.shown, &row.real] {
                            let label = RichText::new(name).color(color);
                            if let Some(url) = row.profile.as_ref().filter(|_| name != "–") {
                                if ui
                                    .add(
                                        egui::Label::new(label.underline())
                                            .sense(egui::Sense::click()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(url)
                                    .clicked()
                                {
                                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                                }
                            } else if row.own && name != "–" {
                                ui.label(label.strong().underline());
                            } else {
                                ui.label(label);
                            }
                        }
                        ui.label(
                            RichText::new(crate::i18n::text(row.relation))
                                .strong()
                                .color(color),
                        );
                        ui.label(row.tank);
                        for value in row.values {
                            ui.label(
                                value
                                    .map(|v| grouped(&v.to_string()))
                                    .unwrap_or_else(|| "–".into()),
                            );
                        }
                        ui.label(crate::i18n::widget(match row.survived {
                            Some(true) => "Ja",
                            Some(false) => "Nein",
                            None => "–",
                        }));
                        ui.end_row();
                    }
                });
        });
    if let Some(column) = clicked_column {
        sorting.select(column);
        ui.ctx().request_repaint();
    }
    ui.add_space(12.);
}

fn compare_optional<T: Ord>(a: Option<T>, b: Option<T>, descending: bool) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            if descending {
                b.cmp(&a)
            } else {
                a.cmp(&b)
            }
        }
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}
fn participant_fill(group: usize, darker: bool) -> egui::Color32 {
    match (group, darker) {
        (0, false) => egui::Color32::from_rgb(22, 52, 38),
        (0, true) => egui::Color32::from_rgb(28, 66, 48),
        (1, false) => egui::Color32::from_rgb(62, 30, 36),
        (1, true) => egui::Color32::from_rgb(78, 36, 44),
        (_, false) => egui::Color32::from_rgb(32, 38, 48),
        (_, true) => egui::Color32::from_rgb(40, 48, 60),
    }
}

fn own_values(ui: &mut egui::Ui, battle: &Battle, document: &Document) {
    let stats = document
        .blocks
        .get(1)
        .and_then(single_vehicle_result)
        .map(|(_, stats)| stats);
    let stat = |key: &str| stats.and_then(|values| values[key].as_i64());
    let economy = battle.economy.as_ref();
    let combat = [
        ("Schaden", battle.damage),
        ("Abschüsse", battle.kills),
        ("Schüsse", battle.shots),
        ("Direkte Treffer", battle.hits),
        ("Durchschläge", battle.penetrations),
        (
            "Sprengwirkungstreffer",
            battle.explosion_hits.or_else(|| stat("explosionHits")),
        ),
        ("Erhaltener Schaden", battle.received),
        ("Durch Panzerung geblockt", stat("damageBlockedByArmor")),
    ];
    let assistance = [
        ("Assist", battle.assist),
        ("Assist durch Aufklärung", stat("damageAssistedRadio")),
        ("Assist durch Ketten", stat("damageAssistedTrack")),
        ("Assist durch Betäubung", stat("damageAssistedStun")),
        ("Aufgeklärte Gegner", stat("spotted")),
    ];
    let earnings = [
        ("Basis-XP", battle.base_xp),
        ("Erfahrung gesamt", stat("xp")),
        ("Freie Erfahrung", stat("freeXP")),
        ("Einnahmen", economy.and_then(|e| e.gross)),
        ("Ausgaben", economy.and_then(|e| e.expenses()).map(|n| -n)),
        ("Bilanz", economy.and_then(|e| e.net())),
    ];
    ui.add_space(8.);
    let sections = [
        ("Treffer & Überleben", combat.as_slice()),
        ("Assist", assistance.as_slice()),
        ("Erfahrung & Verdienst", earnings.as_slice()),
    ];
    let render_section = |ui: &mut egui::Ui, title, values: &[(&str, Option<i64>)]| {
        ui.strong(crate::i18n::rich(title));
        ui.add_space(4.);
        egui::Grid::new(("own_values", title))
            .num_columns(2)
            .min_row_height(24.)
            .striped(true)
            .show(ui, |ui| {
                for &(label, value) in values {
                    ui.label(crate::i18n::widget(label));
                    ui.strong(
                        value
                            .map(|n| grouped(&n.to_string()))
                            .unwrap_or_else(|| "–".into()),
                    );
                    ui.end_row();
                }
            });
    };
    if ui.available_width() >= 780. {
        ui.columns(sections.len(), |columns| {
            for (column, (title, values)) in columns.iter_mut().zip(sections) {
                render_section(column, title, values);
            }
        });
    } else {
        for (title, values) in sections {
            render_section(ui, title, values);
            ui.add_space(8.);
        }
    }
}

fn label(key: &str) -> &str {
    match key {
        "damageDealt" => "Verursachter Schaden",
        "damageReceived" => "Erhaltener Schaden",
        "damageBlockedByArmor" => "Durch Panzerung geblockt",
        "damageAssistedRadio" => "Assist durch Aufklärung",
        "damageAssistedTrack" => "Assist durch Ketten",
        "damageAssistedStun" => "Assist durch Betäubung",
        "shots" => "Abgegebene Schüsse",
        "directEnemyHits" => "Direkte Gegnertreffer",
        "piercingEnemyHits" => "Durchschläge bei Gegnern",
        "explosionHits" => "Sprengwirkungstreffer",
        "kills" => "Abschüsse",
        "spotted" => "Aufgeklärte Gegner",
        "health" => "Verbleibende Lebenspunkte",
        "maxHealth" => "Maximale Lebenspunkte",
        "lifeTime" => "Überlebenszeit",
        "mileage" => "Fahrstrecke (Originaleinheit)",
        "credits" => "Einnahmen brutto",
        "originalCredits" => "Basisverdienst",
        "subtotalCredits" => "Credits-Zwischensumme",
        "factualCredits" => "Credits vor Aufgabenbonus",
        "boosterCredits" => "Persönliche Booster",
        "orderCredits" => "Clan-/Kampfreserven",
        "eventCredits" => "Aufgaben & Ereignisse",
        "autoRepairCost" => "Fahrzeugreparatur",
        "autoLoadCost" => "Munitionsauffüllung",
        "autoEquipCost" => "Verbrauchsmaterial auffüllen",
        "repair" => "Interner Reparaturwert",
        "originalXP" => "Basis-XP",
        "xp" => "Erfahrung gesamt",
        "freeXP" => "Freie Erfahrung",
        "tmenXP" => "Besatzungserfahrung",
        "dailyXPFactor10" => "Tages-/Erstsiegfaktor",
        "capturePoints" => "Eroberungspunkte",
        "droppedCapturePoints" => "Zurückgesetzte Eroberungspunkte",
        "deathReason" => "Todesursache (Code)",
        "killerID" => "Zerstört durch (Kennung)",
        "isPrematureLeave" => "Vorzeitig verlassen",
        "watchedBattleToTheEnd" => "Bis zum Ende verfolgt",
        "achievements" => "Auszeichnungen",
        "inBattleAchievements" => "Auszeichnungen im Gefecht",
        "markOfMastery" => "Meisterschaftsabzeichen",
        "marksOnGun" => "Geschützmarkierungen",
        "movingAvgDamage" => "Gleitender Schadenswert",
        "battlePassPoints" => "Battle-Pass-Punkte",
        "questsProgress" => "Aufgabenfortschritt",
        "PM2Progress" => "Kampagnenfortschritt",
        "details" => "Begegnungen mit einzelnen Gegnern",
        "personal" => "Eigene Ergebnisdaten",
        "common" => "Allgemeines Gefechtsergebnis",
        "players" => "Spieler",
        "vehicles" => "Fahrzeuge",
        "avatar" => "Spielerbezogene Werte",
        "dateTime" => "Gefechtszeit",
        "mapDisplayName" => "Karte",
        "mapName" => "Kartenkennung",
        "serverName" => "Server",
        "playerName" => "Spielername",
        "playerVehicle" => "Fahrzeugkennung",
        "winnerTeam" => "Siegerteam",
        "duration" => "Gefechtsdauer",
        "team" => "Team",
        "gold" => "Gold",
        "crystal" => "Anleihen",
        "isPremium" => "Premiumstatus",
        _ => key,
    }
}

fn grouped(raw: &str) -> String {
    let (sign, digits) = raw.strip_prefix('-').map_or(("", raw), |s| ("−", s));
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return raw.into();
    }
    let mut output = String::from(sign);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            output.push('.');
        }
        output.push(ch);
    }
    output
}

fn display(value: &Value) -> String {
    match value {
        Value::Null => "Nicht übermittelt (null)".into(),
        Value::Bool(true) => "Ja (true)".into(),
        Value::Bool(false) => "Nein (false)".into(),
        Value::Number(number) => grouped(&number.to_string()),
        Value::String(text) if text.is_empty() => "Leere Zeichenfolge (\"\")".into(),
        Value::String(text) => text.clone(),
        _ => value.to_string(),
    }
}

fn matches(key: &str, value: &Value, search: &str) -> bool {
    if search.is_empty()
        || key.to_lowercase().contains(search)
        || label(key).to_lowercase().contains(search)
        || replay_data::explanation(key)
            .to_lowercase()
            .contains(search)
    {
        return true;
    }
    match value {
        Value::Object(fields) => fields
            .iter()
            .any(|(key, value)| matches(key, value, search)),
        Value::Array(values) => values.iter().any(|value| matches("", value, search)),
        _ => {
            display(value).to_lowercase().contains(search)
                || value.to_string().to_lowercase().contains(search)
        }
    }
}

fn tree(
    ui: &mut egui::Ui,
    key: &str,
    value: &Value,
    path: &str,
    search: &str,
    open: bool,
    options: Options,
) {
    if !matches(key, value, search) {
        return;
    }
    let children = match value {
        Value::Object(fields) => fields.len(),
        Value::Array(values) => values.len(),
        _ => 0,
    };
    if children > 0 {
        let header = egui::CollapsingHeader::new(wot_insights::tr_format!(
            "{} · {children} Einträge",
            label(key)
        ))
        .id_salt(path)
        .default_open(open);
        let header = if search.is_empty() {
            header
        } else {
            header.open(Some(true))
        };
        header.show(ui, |ui| {
            if options.explanations {
                ui.weak(crate::i18n::rich(replay_data::explanation(key)));
            }
            if label(key) != key {
                ui.monospace(key);
            }
            let child_search = if !search.is_empty()
                && (key.to_lowercase().contains(search)
                    || replay_data::explanation(key)
                        .to_lowercase()
                        .contains(search))
            {
                ""
            } else {
                search
            };
            match value {
                Value::Object(fields) => {
                    for (child, value) in fields {
                        tree(
                            ui,
                            child,
                            value,
                            &wot_insights::tr_format!("{path}/{child}"),
                            child_search,
                            key == "personal",
                            options,
                        );
                    }
                }
                Value::Array(values) => {
                    for (index, value) in values.iter().enumerate() {
                        tree(
                            ui,
                            &wot_insights::tr_format!("[{index}]"),
                            value,
                            &wot_insights::tr_format!("{path}/{index}"),
                            child_search,
                            false,
                            options,
                        );
                    }
                }
                _ => {}
            }
        });
    } else {
        ui.push_id(path, |ui| {
            ui.add_space(5.);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() * 0.42).clamp(160., 350.));
                    ui.label(crate::i18n::widget(
                        RichText::new(crate::i18n::text(label(key))).strong(),
                    ))
                    .on_hover_text(crate::i18n::widget(key));
                    if label(key) != key {
                        ui.label(crate::i18n::widget(
                            RichText::new(crate::i18n::text(key))
                                .small()
                                .monospace()
                                .weak(),
                        ));
                    }
                });
                ui.add(
                    egui::Label::new(crate::i18n::widget(
                        RichText::new(crate::i18n::text(display(value))).strong(),
                    ))
                    .wrap()
                    .selectable(true),
                );
            });
            if options.explanations {
                ui.add(
                    egui::Label::new(crate::i18n::widget(
                        RichText::new(crate::i18n::text(replay_data::explanation(key)))
                            .small()
                            .weak(),
                    ))
                    .wrap(),
                );
            }
            ui.add_space(3.);
            ui.separator();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn participant_tab_renders_table_and_filters_without_raw_tree() {
        let header = serde_json::json!({"dateTime":"10.11.2026 19:00:00","playerID":42,"playerName":"Me","playerVehicle":"usa-A07_T20","mapName":"map","mapDisplayName":"Map","battleType":1,"vehicles":{"10":{"name":"Me","team":1,"vehicleType":"usa:A07_T20"},"20":{"name":"HiddenFox","fakeName":"HiddenFox","team":2,"vehicleType":"usa:A07_T20"},"30":{"name":"Friend","accountDBID":88,"team":1,"vehicleType":"usa:A07_T20"},"40":{"name":"EnemyTwo","team":2,"vehicleType":"usa:A07_T20"}}});
        let result = serde_json::json!([{"vehicles":{"10":[{"health":123,"damageDealt":500,"kills":1,"mileage":300}],"20":[{"accountDBID":77,"health":0,"damageDealt":200,"kills":0,"xp":321,"mileage":600}]},"players":{"77":{"name":"HiddenFox","realName":"Enemy","team":2}},"internalOnly":"raw-secret"}]);
        let battle = wot_insights::replay::from_json(
            &header,
            Some(&result),
            &wot_insights::vehicles::Catalog::new(),
        )
        .unwrap();
        for size in [egui::vec2(1000., 620.), egui::vec2(1280., 820.)] {
            for search in ["", "enemy", "hiddenfox"] {
                let mut state = State {
                    tab: Tab::Participants,
                    search: search.into(),
                    document: Some(Document {
                        source: "test".into(),
                        blocks: vec![header.clone(), result.clone()],
                        stream: vec![],
                        original_size: 0,
                    }),
                    ..Default::default()
                };
                let ctx = egui::Context::default();
                crate::ui::configure(&ctx);
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .show(ctx, |ui| state.show(ui, &battle, &Default::default()));
                    },
                );
                let text = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::epaint::Shape::Text(t) => Some(t.galley.job.text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                assert!(text.contains("Basis-XP"));
                assert!(text.contains("321"));
                assert!(text.contains("Enemy"));
                assert!(text.contains("HiddenFox"));
                if search.is_empty() {
                    for maximized in [false, true] {
                        state.maximized = maximized;
                        let ctx = egui::Context::default();
                        crate::ui::configure(&ctx);
                        let mut frame = |events| {
                            ctx.run(
                                egui::RawInput {
                                    screen_rect: Some(egui::Rect::from_min_size(
                                        egui::Pos2::ZERO,
                                        size,
                                    )),
                                    events,
                                    ..Default::default()
                                },
                                |ctx| {
                                    state.window(ctx, &battle, &Default::default());
                                },
                            )
                        };
                        frame(vec![]);
                        frame(vec![]);
                        let output = frame(vec![]);
                        for (name, expected) in [
                            ("Friend", "https://en.wot-life.com/eu/player/Friend-88/"),
                            ("HiddenFox", "https://en.wot-life.com/eu/player/Enemy-77/"),
                        ] {
                            let pos = output
                                .shapes
                                .iter()
                                .find_map(|shape| match &shape.shape {
                                    egui::epaint::Shape::Text(t) if t.galley.job.text == name => {
                                        Some(t.pos + t.galley.size() * 0.5)
                                    }
                                    _ => None,
                                })
                                .unwrap();
                            let button = |pressed| egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: Default::default(),
                            };
                            frame(vec![egui::Event::PointerMoved(pos), button(true)]);
                            let click = frame(vec![button(false)]);
                            assert!(click.platform_output.commands.iter().any(|cmd|
                            matches!(cmd, egui::OutputCommand::OpenUrl(link) if link.url == expected)
                        ), "size={size:?}, maximized={maximized}, pos={pos:?}, name={name}");
                        }
                    }
                }
                assert!(text.contains("Klartextname"));
                if search.is_empty() {
                    let fills = output
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::epaint::Shape::Rect(r) => Some(r.fill),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    for rgb in [[22, 52, 38], [28, 66, 48], [62, 30, 36], [78, 36, 44]] {
                        assert!(fills.contains(&egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])));
                    }
                }
                assert!(!text.contains("raw-secret"));
                assert!(!text.contains("Technische Feldnamen"));
                assert!(output.shapes.iter().all(|s| s.clip_rect.is_finite()));
            }
        }
    }
    #[test]
    fn all_columns_sort_inside_teams_and_keep_unknown_numbers_last() {
        let document = Document {
            source: "test".into(),
            stream: vec![],
            original_size: 0,
            blocks: vec![
                serde_json::json!({"playerName":"Me","vehicles":{"1":{"name":"Me","team":1,"vehicleType":"usa:A07_T20"},"2":{"name":"Friend","team":1,"vehicleType":"usa:A07_T20"},"3":{"name":"EnemyA","team":2,"vehicleType":"usa:A07_T20"},"4":{"name":"EnemyB","team":2,"vehicleType":"usa:A07_T20"}}}),
                serde_json::json!([{"vehicles":{"1":[{"damageDealt":500,"xp":80,"health":100}],"2":[{"damageDealt":50,"xp":0,"health":0}],"3":[{"damageDealt":200,"xp":100,"health":0}],"4":[{"damageDealt":900,"health":100}]}}]),
            ],
        };
        assert!(ParticipantSort::default().group_teams);
        for group_teams in [true, false] {
            for column in 0..10 {
                for descending in [false, true] {
                    let mut sorting = ParticipantSort {
                        column,
                        descending,
                        group_teams,
                    };
                    let ctx = egui::Context::default();
                    crate::ui::configure(&ctx);
                    let mut output = None;
                    // A second frame also verifies the header after grid layout caching.
                    for _ in 0..2 {
                        output = Some(ctx.run(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(1600., 800.),
                                )),
                                ..Default::default()
                            },
                            |ctx| {
                                egui::CentralPanel::default().show(ctx, |ui| {
                                    participant_table(
                                        ui,
                                        &document,
                                        "",
                                        &mut sorting,
                                        &Default::default(),
                                    )
                                });
                            },
                        ));
                    }
                    let output = output.unwrap();
                    let texts: Vec<_> = output
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::epaint::Shape::Text(t) => Some(t),
                            _ => None,
                        })
                        .collect();
                    let names: Vec<_> = texts
                        .iter()
                        .map(|t| t.galley.job.text.as_str())
                        .filter(|t| ["Me", "Friend", "EnemyA", "EnemyB"].contains(t))
                        .collect();
                    assert_eq!(names.len(), 4);
                    if !group_teams {
                        match (column, descending) {
                            (4, true) => assert_eq!(names, ["EnemyB", "Me", "EnemyA", "Friend"]),
                            (4, false) => assert_eq!(names, ["Friend", "EnemyA", "Me", "EnemyB"]),
                            (7, true) => assert_eq!(names, ["EnemyA", "Me", "Friend", "EnemyB"]),
                            (7, false) => assert_eq!(names, ["Friend", "Me", "EnemyA", "EnemyB"]),
                            _ => {}
                        }
                        continue;
                    }
                    assert!(names[..2].iter().all(|n| ["Me", "Friend"].contains(n)));
                    assert!(names[2..].iter().all(|n| ["EnemyA", "EnemyB"].contains(n)));
                    if column == 4 {
                        assert_eq!(
                            names,
                            if descending {
                                vec!["Me", "Friend", "EnemyB", "EnemyA"]
                            } else {
                                vec!["Friend", "Me", "EnemyA", "EnemyB"]
                            }
                        );
                    }
                    if column == 7 {
                        assert_eq!(
                            names,
                            if descending {
                                vec!["Me", "Friend", "EnemyA", "EnemyB"]
                            } else {
                                vec!["Friend", "Me", "EnemyA", "EnemyB"]
                            }
                        );
                    }
                    let heading = texts
                        .iter()
                        .find(|t| t.galley.job.text.starts_with("Schaden"))
                        .unwrap();
                    assert!(
                        heading
                            .galley
                            .job
                            .sections
                            .iter()
                            .all(|s| s.format.color == egui::Color32::WHITE)
                    );
                }
            }
        }
        assert_eq!(
            compare_optional(Some(1), None, true),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_optional(Some(1), None, false),
            std::cmp::Ordering::Less
        );
        let mut sorting = ParticipantSort::default();
        sorting.select(4);
        assert!(sorting.descending);
        sorting.select(4);
        assert!(!sorting.descending);
    }
    #[test]
    fn large_ids_remain_exact_and_search_reaches_nested_fields() {
        assert_eq!(
            display(&serde_json::json!(18446744073709551615u64)),
            "18.446.744.073.709.551.615"
        );
        assert_ne!(display(&Value::Null), display(&serde_json::json!(0)));
        assert!(matches(
            "personal",
            &serde_json::json!({"1":{"damageBlockedByArmor":1234}}),
            "panzerung"
        ));
        assert!(matches(
            "personal",
            &serde_json::json!({"future":{"deep":"seltener Wert"}}),
            "seltener wert"
        ));
    }
}
