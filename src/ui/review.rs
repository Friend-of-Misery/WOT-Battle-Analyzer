use super::*;
use std::collections::BTreeMap;
use wot_insights::review::{self, PartnerRow, PeriodReport, SessionReport};

pub(super) fn session_view(
    ui: &mut egui::Ui,
    battles: &[Battle],
    player: &str,
    selected: &mut Option<String>,
) {
    ui.weak(crate::i18n::rich("Die letzte Sitzung endet, sobald zwischen zwei Gefechten mehr als 60 Minuten liegen. Panzer- und Datumsfilter gelten hier nicht. Der Vergleichswert ist der Schnitt desselben Panzers außerhalb dieser Sitzung."));
    let report = review::session_report(battles, player);
    let Some(start) = &report.start else {
        ui.label(crate::i18n::widget(
            "Noch keine Zufallsgefechte für diese Sitzung.",
        ));
        return;
    };
    if report.summary.count == 0 {
        ui.label(crate::i18n::widget(
            "Noch keine Zufallsgefechte für diese Sitzung.",
        ));
        return;
    }
    ui.label(wot_insights::tr_format!("Beginn {start}"));
    ui.add_space(8.);
    surface(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            stat(ui, "Gefechte", report.summary.count.to_string());
            stat(ui, "Winrate", value(report.summary.winrate(), " %"));
            stat(ui, "Ø Schaden", value(report.summary.avg_damage(), ""));
            let (text, color) = signed(report.damage_delta, "");
            ui.vertical(|ui| {
                ui.weak(crate::i18n::rich("Schaden gegen eigenen Schnitt"));
                ui.colored_label(color, egui::RichText::from(crate::i18n::rich(text)).strong());
            });
            stat(
                ui,
                "Credits netto",
                money(report.summary.economy.net.total().map(|n| n as f64)),
            );
        });
    });
    ui.add_space(8.);
    ui.strong(crate::i18n::rich("Panzer in der Sitzung"));
    session_tanks(ui, &report);
    ui.add_space(8.);
    ui.strong(crate::i18n::rich("Drei schwächste Gefechte"));
    ui.weak(crate::i18n::rich("Sortiert nach dem größten Rückstand auf deinen sonstigen Schnitt dieses Panzers. Ohne Vergleichswert zählen niedrige Schadenwerte."));
    if report.weakest.is_empty() {
        ui.label(crate::i18n::widget(
            "In der Sitzung fehlt dafür ein Schaden mit Endergebnis.",
        ));
        return;
    }
    egui::Grid::new("session_weak")
        .striped(true)
        .spacing([14., 7.])
        .show(ui, |ui| {
            for heading in ["Datum", "Panzer", "Karte", "Ergebnis", "Dauer", "Schaden", "Δ Schnitt"] {
                ui.strong(crate::i18n::rich(heading));
            }
            ui.end_row();
            for battle in &report.weakest {
                if ui
                    .selectable_label(
                        selected.as_deref() == Some(battle.key.as_str()),
                        crate::i18n::widget(&battle.date),
                    )
                    .clicked()
                {
                    *selected = Some(battle.key.clone());
                }
                ui.label(crate::i18n::widget(tank_name(&battle.tank)));
                ui.label(crate::i18n::widget(&battle.map));
                ui.label(crate::i18n::widget(match battle.result.as_deref() {
                    Some("win") => "Sieg",
                    Some("loss") => "Niederlage",
                    Some("draw") => "Unentschieden",
                    _ => "Offen",
                }));
                ui.label(crate::i18n::widget(wot_insights::replay::clock(
                    battle.duration_seconds,
                )));
                ui.label(crate::i18n::widget(integer(battle.damage)));
                let (text, color) = signed(battle.delta, "");
                ui.colored_label(color, egui::RichText::from(crate::i18n::rich(text)).strong());
                ui.end_row();
            }
        });
}

fn session_tanks(ui: &mut egui::Ui, report: &SessionReport) {
    egui::Grid::new("session_tanks")
        .striped(true)
        .spacing([14., 7.])
        .show(ui, |ui| {
            for heading in ["Panzer", "Gefechte", "WR Sitzung", "Ø Schaden", "Schnitt sonst", "Δ"] {
                ui.strong(crate::i18n::rich(heading));
            }
            ui.end_row();
            for row in &report.tanks {
                ui.label(crate::i18n::widget(tank_name(&row.tank)));
                ui.label(crate::i18n::widget(row.session.count.to_string()));
                ui.label(crate::i18n::widget(value(row.session.winrate(), " %")));
                ui.label(crate::i18n::widget(value(row.session.avg_damage(), "")));
                ui.label(crate::i18n::widget(value(row.baseline.avg_damage(), "")));
                let (text, color) = signed(
                    row.session
                        .avg_damage()
                        .zip(row.baseline.avg_damage())
                        .map(|(session, baseline)| session - baseline),
                    "",
                );
                ui.colored_label(color, egui::RichText::from(crate::i18n::rich(text)).strong());
                ui.end_row();
            }
        });
}

pub(super) fn compare_view(ui: &mut egui::Ui, battles: &[Battle], prefs: &mut Preferences) {
    ui.weak(crate::i18n::rich("Die letzten N Replays gegen die N davor. Panzer, Klasse und Karte aus dem Filter gelten, der Datumsfilter nicht. Offene Ergebnisse zählen zur Menge, nicht zu Winrate und Durchschnitt."));
    ui.horizontal(|ui| {
        ui.label(crate::i18n::widget("Gefechte je Seite"));
        ui.add(egui::DragValue::new(&mut prefs.compare_count).range(5..=500));
    });
    let mut scope = prefs.filter.clone();
    scope.days = 0;
    scope.date_from.clear();
    scope.date_to.clear();
    let rows = analysis::filter(
        battles,
        &scope,
        &prefs.favorites,
        chrono::Local::now().date_naive(),
    );
    if rows.is_empty() {
        ui.label(crate::i18n::widget(
            "Für diesen Vergleich gibt es keine Zufallsgefechte.",
        ));
        return;
    }
    let report = review::periods(&rows, prefs.compare_count);
    ui.add_space(8.);
    period_cards(ui, &report);
    ui.add_space(8.);
    ui.strong(crate::i18n::rich("Dieselben Panzer"));
    egui::ScrollArea::both().id_salt("period_tanks").show(ui, |ui| {
        egui::Grid::new("period_tanks")
            .striped(true)
            .spacing([14., 7.])
            .show(ui, |ui| {
                for heading in [
                    "Panzer",
                    "Neu",
                    "WR neu",
                    "Ø Schaden neu",
                    "Davor",
                    "WR davor",
                    "Ø Schaden davor",
                    "Δ Schaden",
                ] {
                    ui.strong(crate::i18n::rich(heading));
                }
                ui.end_row();
                for row in &report.tanks {
                    ui.label(crate::i18n::widget(tank_name(&row.tank)));
                    ui.label(crate::i18n::widget(row.recent.count.to_string()));
                    ui.label(crate::i18n::widget(value(row.recent.winrate(), " %")));
                    ui.label(crate::i18n::widget(value(row.recent.avg_damage(), "")));
                    ui.label(crate::i18n::widget(row.previous.count.to_string()));
                    ui.label(crate::i18n::widget(value(row.previous.winrate(), " %")));
                    ui.label(crate::i18n::widget(value(row.previous.avg_damage(), "")));
                    let (text, color) = signed(
                        row.recent
                            .avg_damage()
                            .zip(row.previous.avg_damage())
                            .map(|(recent, previous)| recent - previous),
                        "",
                    );
                    ui.colored_label(color, egui::RichText::from(crate::i18n::rich(text)).strong());
                    ui.end_row();
                }
            });
    });
}

fn period_cards(ui: &mut egui::Ui, report: &PeriodReport) {
    ui.columns(2, |columns| {
        for (column, title, side) in [
            (0, "Letzte", &report.recent),
            (1, "Davor", &report.previous),
        ] {
            columns[column].group(|ui| {
                ui.strong(crate::i18n::rich(title));
                match (&side.oldest, &side.newest) {
                    (Some(oldest), Some(newest)) => {
                        ui.weak(crate::i18n::rich(format!("{oldest} – {newest}")));
                    }
                    _ => {
                        ui.weak(crate::i18n::rich("Keine Gefechte in diesem Fenster."));
                    }
                }
                ui.label(wot_insights::tr_format!(
                    "{} Gefechte · {} Endergebnisse",
                    side.summary.count,
                    side.summary.known_results
                ));
                ui.label(wot_insights::tr_format!(
                    "Winrate {}",
                    value(side.summary.winrate(), " %")
                ));
                ui.label(wot_insights::tr_format!(
                    "Ø Schaden {}",
                    value(side.summary.avg_damage(), "")
                ));
                ui.label(wot_insights::tr_format!(
                    "Ø Assist {}",
                    value(side.summary.avg_assist(), "")
                ));
                ui.label(wot_insights::tr_format!(
                    "Ø Schaden + max. Assist {}",
                    value(side.summary.avg_mark(), "")
                ));
                ui.label(wot_insights::tr_format!(
                    "Credits netto {}",
                    money(side.summary.economy.net.total().map(|n| n as f64))
                ));
            });
        }
    });
}

pub(super) fn platoon_view(
    ui: &mut egui::Ui,
    battles: &[&Battle],
    prefs: &mut Preferences,
    database: &std::path::Path,
) {
    ui.weak(crate::i18n::rich("Partner teilen deine prebattleID, und die ist nicht 0. Fehlt die Spielerliste, bleibt das Gefecht unbekannt und fällt aus beiden Seiten. Unter der Mindestzahl an Endergebnissen bleibt ein Partner aus."));
    ui.horizontal(|ui| {
        ui.label(crate::i18n::widget("Mind. Endergebnisse mit dem Partner"));
        ui.add(egui::DragValue::new(&mut prefs.platoon_minimum).range(1..=500));
    });
    let rows = review::partners(battles, prefs.platoon_minimum);
    if rows.is_empty() {
        ui.label(crate::i18n::widget(
            "Kein Zugpartner erreicht die Mindestzahl. Die Zahl senken oder mehr Gefechte mit demselben Zug einlesen.",
        ));
        return;
    }
    let names = partner_names(database);
    ui.add_space(8.);
    egui::ScrollArea::both().id_salt("platoon").show(ui, |ui| {
        egui::Grid::new("platoon_table")
            .striped(true)
            .spacing([14., 7.])
            .show(ui, |ui| {
                for heading in [
                    "Partner",
                    "Mit ihm",
                    "WR mit ihm",
                    "Ø Schaden mit ihm",
                    "Ohne ihn",
                    "WR ohne ihn",
                    "Δ WR",
                ] {
                    ui.strong(crate::i18n::rich(heading));
                }
                ui.end_row();
                for row in &rows {
                    partner_line(ui, row, &names);
                }
            });
    });
}

fn partner_line(ui: &mut egui::Ui, row: &PartnerRow, names: &BTreeMap<i64, String>) {
    let name = names
        .get(&row.account_id)
        .cloned()
        .unwrap_or_else(|| format!("Konto {}", row.account_id));
    ui.label(crate::i18n::widget(name))
        .on_hover_text(crate::i18n::widget(row.account_id.to_string()));
    ui.label(crate::i18n::widget(row.with_partner.known_results.to_string()));
    ui.label(crate::i18n::widget(value(row.with_partner.winrate(), " %")));
    ui.label(crate::i18n::widget(value(
        row.with_partner.avg_damage(),
        "",
    )));
    ui.label(crate::i18n::widget(row.without.known_results.to_string()));
    ui.label(crate::i18n::widget(value(row.without.winrate(), " %")));
    let (text, color) = signed(
        row.with_partner
            .winrate()
            .zip(row.without.winrate())
            .map(|(with_partner, without)| with_partner - without),
        " %",
    );
    ui.colored_label(color, egui::RichText::from(crate::i18n::rich(text)).strong());
    ui.end_row();
}

fn partner_names(path: &std::path::Path) -> BTreeMap<i64, String> {
    let mut names = BTreeMap::new();
    let Ok(database) = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) else {
        return names;
    };
    let Ok(mut query) = database.prepare("SELECT account_id, real_name FROM players") else {
        return names;
    };
    let Ok(rows) = query.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?))
    }) else {
        return names;
    };
    for row in rows.flatten() {
        if let Some(name) = row.1.filter(|name| !name.is_empty()) {
            names.insert(row.0, name);
        }
    }
    names
}

fn stat(ui: &mut egui::Ui, label: &str, text: String) {
    ui.vertical(|ui| {
        ui.weak(crate::i18n::rich(label));
        ui.strong(crate::i18n::rich(text));
    });
}
