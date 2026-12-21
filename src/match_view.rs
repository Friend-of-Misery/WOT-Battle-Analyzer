use eframe::egui;
use rusqlite::{Connection, OpenFlags};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
    sync::mpsc,
};
use wot_insights::replay::Battle;

const PAGE_SIZE: usize = 40;
#[derive(Default)]
pub struct State {
    receiver: Option<mpsc::Receiver<anyhow::Result<HashMap<String, Match>>>>,
    report: Option<anyhow::Result<HashMap<String, Match>>>,
    page: usize,
    tank: Option<String>,
    selection: Option<(Option<u8>, Option<i16>)>,
}

#[derive(Default)]
struct Match {
    tiers: Option<(u8, u8)>,
    vehicle_tiers: Vec<u8>,
    seconds: Option<u64>,
    score: Option<(usize, usize)>,
}

impl Match {
    fn tier_differences(&self, own: u8) -> impl Iterator<Item = i16> {
        self.tiers
            .filter(move |&(min, max)| own > 0 && (min..=max).contains(&own))
            .into_iter()
            .flat_map(move |(min, max)| {
                let lower = i16::from(min) - i16::from(own);
                let higher = i16::from(max) - i16::from(own);
                [
                    (lower < 0 || higher == 0).then_some(lower),
                    (higher > 0).then_some(higher),
                ]
                .into_iter()
                .flatten()
            })
    }
}

fn load(db: &Connection) -> anyhow::Result<HashMap<String, Match>> {
    // Participant tiers and survival are populated by the replay projection.
    // The score counts destroyed vehicles, with the player's team on the left.
    let mut query = db.prepare("
        WITH teams AS (
            SELECT p.battle_id, min(p.tier) AS low, max(p.tier) AS high,
                   group_concat(DISTINCT p.tier) AS vehicle_tiers,
                   count(CASE WHEN p.tier > 0 THEN 1 END) = count(*) AS tiers_known,
                   count(CASE WHEN p.team IN (1, 2) AND p.survived IN (0, 1) THEN 1 END) = count(*) AS score_known,
                   count(CASE WHEN p.team = 1 THEN 1 END) AS team_one,
                   count(CASE WHEN p.team = 2 THEN 1 END) AS team_two,
                   count(CASE WHEN p.team = 1 AND p.survived = 0 THEN 1 END) AS lost_one,
                   count(CASE WHEN p.team = 2 AND p.survived = 0 THEN 1 END) AS lost_two,
                   min(CASE WHEN p.player_id = b.own_player_id THEN p.team END) AS own_min,
                   max(CASE WHEN p.player_id = b.own_player_id THEN p.team END) AS own_max
            FROM battle_participants p JOIN battles b ON b.battle_id = p.battle_id
            WHERE b.mode = 1
            GROUP BY p.battle_id
        ),
        durations AS (
            SELECT r.identity,
                   coalesce(json_extract(d.payload, '$[0].common.duration'),
                            json_extract(d.payload, '$.common.duration')) AS seconds
            FROM replay_documents d
            JOIN replay_archive_battles r ON r.path = d.replay_path
            WHERE d.block_index = 1
        ),
        elapsed AS (
            SELECT identity, max(CAST(seconds AS INTEGER)) AS seconds
            FROM durations WHERE typeof(seconds) IN ('integer', 'real') AND seconds > 0
            GROUP BY identity
        )
        SELECT b.battle_id,
               CASE WHEN t.tiers_known AND t.team_one > 0 AND t.team_two > 0 THEN t.low END,
               CASE WHEN t.tiers_known AND t.team_one > 0 AND t.team_two > 0 THEN t.high END,
               e.seconds,
               CASE WHEN t.score_known AND t.team_one > 0 AND t.team_two > 0
                         AND t.own_min = t.own_max THEN t.own_min END,
               t.lost_one, t.lost_two,
               CASE WHEN t.tiers_known AND t.team_one > 0 AND t.team_two > 0 THEN t.vehicle_tiers END
        FROM battles b
        LEFT JOIN teams t ON t.battle_id = b.battle_id
        LEFT JOIN elapsed e ON e.identity = b.battle_id
        WHERE b.mode = 1
    ")?;
    let rows = query.query_map([], |r| {
        let low: Option<u8> = r.get(1)?;
        let high: Option<u8> = r.get(2)?;
        let score = match r.get::<_, Option<u8>>(4)? {
            Some(1) => Some((r.get(6)?, r.get(5)?)),
            Some(2) => Some((r.get(5)?, r.get(6)?)),
            _ => None,
        };
        let vehicle_tiers: Option<String> = r.get(7)?;
        Ok((
            r.get(0)?,
            Match {
                tiers: low.zip(high),
                vehicle_tiers: vehicle_tiers
                    .iter()
                    .flat_map(|tiers| tiers.split(','))
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|error| {
                        rusqlite::Error::FromSqlConversionFailure(
                            7,
                            rusqlite::types::Type::Text,
                            Box::new(error),
                        )
                    })?,
                seconds: r.get(3)?,
                score,
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[derive(Default)]
struct Summary {
    count: usize,
    differences: BTreeMap<i16, usize>,
    unknown: usize,
    duration: u64,
    timed: u64,
    results: [usize; 4],
}

impl Summary {
    fn add(&mut self, battle: &Battle, data: &Match) {
        self.count += 1;
        let mut differences = data.tier_differences(battle.tier).peekable();
        if differences.peek().is_none() {
            self.unknown += 1;
        }
        for difference in differences {
            *self.differences.entry(difference).or_default() += 1;
        }
        if let Some(seconds) = data.seconds {
            self.duration += seconds;
            self.timed += 1;
        }
        let index = match battle.result.as_deref() {
            Some("win") => 0,
            Some("loss") => 1,
            Some("draw") => 2,
            _ => 3,
        };
        self.results[index] += 1;
    }
}

fn duration(seconds: Option<u64>) -> String {
    seconds.map_or_else(|| "–".into(), |n| format!("{}:{:02}", n / 60, n % 60))
}

fn difference_label(difference: i16) -> String {
    match difference {
        ..=-1 => format!("−{}", difference.unsigned_abs()),
        0 => "0".into(),
        _ => format!("+{difference}"),
    }
}

fn tier(tier: Option<u8>) -> String {
    tier.map_or_else(|| "–".into(), |n| n.to_string())
}

fn score_label(score: Option<(usize, usize)>, missing: &str) -> String {
    score.map_or_else(
        || crate::i18n::text(missing),
        |(own, enemy)| format!("{own}:{enemy}"),
    )
}

impl State {
    pub fn invalidate(&mut self) {
        self.receiver = None;
        self.report = None;
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        database: &Path,
        battles: &[&Battle],
        selected: &mut Option<String>,
    ) {
        if self.report.is_none() && self.receiver.is_none() {
            let (sender, receiver) = mpsc::channel();
            let database = database.to_owned();
            let ctx = ui.ctx().clone();
            self.receiver = Some(receiver);
            std::thread::spawn(move || {
                let result =
                    Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)
                        .map_err(anyhow::Error::from)
                        .and_then(|db| load(&db));
                let _ = sender.send(result);
                ctx.request_repaint();
            });
        }
        if let Some(receiver) = &self.receiver {
            self.report = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err(anyhow::anyhow!("Auswertung unterbrochen.")))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if self.report.is_some() {
                self.receiver = None;
            }
        }
        let data = match &self.report {
            None => {
                ui.spinner();
                ui.label(crate::i18n::widget("Gefechtsauswertung wird geladen …"));
                return;
            }
            Some(Err(error)) => {
                ui.label(error.to_string());
                if ui.button(crate::i18n::widget("Erneut laden")).clicked() {
                    self.invalidate();
                }
                return;
            }
            Some(Ok(data)) => data,
        };

        let mut tanks: Vec<_> = battles
            .iter()
            .map(|battle| battle.tank.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|tank| (crate::ui::tank_name(tank), tank))
            .collect();
        tanks.sort_unstable();
        let previous_tank = self.tank.clone();
        if self
            .tank
            .as_deref()
            .is_some_and(|selected| !tanks.iter().any(|&(_, tank)| tank == selected))
        {
            self.tank = None;
        }
        ui.horizontal(|ui| {
            let label = ui.label(crate::i18n::rich("Panzer"));
            egui::ComboBox::from_id_salt("match_tank")
                .selected_text(
                    self.tank
                        .as_deref()
                        .map_or_else(|| crate::i18n::text("Alle Panzer"), crate::ui::tank_name),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.tank, None, crate::i18n::widget("Alle Panzer"));
                    for (name, tank) in tanks {
                        if ui
                            .selectable_label(self.tank.as_deref() == Some(tank), name)
                            .clicked()
                        {
                            self.tank = Some(tank.to_owned());
                        }
                    }
                })
                .response
                .labelled_by(label.id);
        });
        if previous_tank != self.tank {
            self.selection = None;
            self.page = 0;
        }
        let battles: Vec<_> = battles
            .iter()
            .copied()
            .filter(|battle| self.tank.as_deref().is_none_or(|tank| battle.tank == tank))
            .collect();

        let missing = Match::default();
        let mut groups = BTreeMap::<Option<u8>, Summary>::new();
        let mut total = Summary::default();
        let mut vehicle_tiers = BTreeMap::<Option<u8>, usize>::new();
        for battle in &battles {
            let entry = data.get(&battle.key).unwrap_or(&missing);
            if self.tank.is_some() {
                if entry.vehicle_tiers.is_empty() {
                    *vehicle_tiers.entry(None).or_insert(0) += 1;
                }
                for &tier in &entry.vehicle_tiers {
                    *vehicle_tiers.entry(Some(tier)).or_insert(0) += 1;
                }
            }
            groups
                .entry(entry.tiers.map(|(_, high)| high))
                .or_default()
                .add(battle, entry);
            total.add(battle, entry);
        }

        let difference_columns: BTreeSet<_> = [-2, -1, 0, 1, 2]
            .into_iter()
            .chain(total.differences.keys().copied())
            .collect();

        egui::ScrollArea::both().id_salt("match_analysis").show(ui, |ui| {
            if self.tank.is_some() {
                ui.strong(crate::i18n::rich("Fahrzeugstufen im Gefecht"));
                ui.weak(crate::i18n::rich("Jede vorkommende Fahrzeugstufe zählt einmal pro Gefecht."));
                egui::Grid::new("match_vehicle_tiers").striped(true).show(ui, |ui| {
                    for label in ["Stufe", "Gefechte", "Anteil"] {
                        ui.strong(crate::i18n::rich(label));
                    }
                    ui.end_row();
                    for (&level, &count) in vehicle_tiers.iter().rev() {
                        ui.label(level.map_or_else(|| crate::i18n::text("Unbekannt"), |level| level.to_string()));
                        ui.label(count.to_string());
                        ui.label(crate::ui::value(Some(100. * count as f64 / battles.len() as f64), " %"));
                        ui.end_row();
                    }
                });
                ui.add_space(12.);
            }
            ui.strong(crate::i18n::rich("Gefechte nach Gefechtsstufe"));
            ui.weak(crate::i18n::rich("Die Abstände beziehen sich auf deinen Panzer und zeigen die niedrigste und höchste Fahrzeugstufe im Gefecht. Ein Gefecht mit niedrigeren und höheren Stufen zählt in beiden Spalten."));
            ui.weak(crate::i18n::rich("Klicke auf eine Gefechtsstufe oder eine Zahl unter einem Stufenabstand, um die Panzerstatistik zu sehen."));
            let previous_selection = self.selection;
            egui::Grid::new("match_tier_summary").striped(true).show(ui, |ui| {
                ui.strong(crate::i18n::rich("Gefechtsstufe"));
                ui.strong(crate::i18n::rich("Gefechte"));
                for &difference in &difference_columns {
                    ui.strong(difference_label(difference));
                }
                ui.strong(crate::i18n::rich("Unbekannt"));
                for label in ["Ø Dauer", "Sieg", "Niederlage", "Unentschieden", "Offen"] {
                    ui.strong(crate::i18n::rich(label));
                }
                ui.end_row();
                for (level, is_total, row) in groups.iter().rev()
                    .map(|(&level, row)| (level, false, row))
                    .chain(std::iter::once((None, true, &total)))
                {
                    if let Some(level) = level {
                        ui.selectable_value(&mut self.selection, Some((Some(level), None)), level.to_string());
                    } else {
                        ui.strong(crate::i18n::rich(if is_total { "Gesamt" } else { "Unbekannt" }));
                    }
                    ui.label(row.count.to_string());
                    for &difference in &difference_columns {
                        let count = row.differences.get(&difference).copied().unwrap_or(0);
                        if count > 0 && (level.is_some() || is_total) {
                            ui.selectable_value(&mut self.selection, Some((level, Some(difference))), count.to_string());
                        } else {
                            ui.label(count.to_string());
                        }
                    }
                    ui.label(row.unknown.to_string());
                    ui.label(duration(row.duration.checked_div(row.timed)));
                    for count in row.results {
                        ui.label(count.to_string());
                    }
                    ui.end_row();
                }
            });
            ui.add_space(12.);
            if self.selection.is_some() && ui.button(crate::i18n::widget("Alle Gefechte anzeigen")).clicked() {
                self.selection = None;
            }
            if previous_selection != self.selection {
                self.page = 0;
            }
            let battles: Vec<_> = battles.iter().copied().filter(|battle| {
                self.selection.is_none_or(|(level, difference)| {
                    let entry = data.get(&battle.key).unwrap_or(&missing);
                    level.is_none_or(|level| entry.tiers.is_some_and(|(_, high)| high == level))
                        && difference.is_none_or(|target| entry.tier_differences(battle.tier).any(|value| value == target))
                })
            }).collect();
            if let Some((level, difference)) = self.selection {
                let mut label = level.map_or_else(
                    || crate::i18n::text("Alle Gefechtsstufen"),
                    |level| format!("{} {level}", crate::i18n::text("Gefechtsstufe")),
                );
                if let Some(difference) = difference {
                    label.push_str(&format!(" · {}", difference_label(difference)));
                }
                ui.strong(label);
                tank_breakdown(ui, &battles, data, &missing);
                ui.add_space(12.);
            }
            score_list(ui, &battles, data);
            ui.add_space(12.);
            ui.strong(crate::i18n::rich("Einzelgefechte"));
            ui.weak(crate::i18n::rich("Endstand nach zerstörten Fahrzeugen aus Sicht deines Teams. Fehlende Werte erscheinen als „–“."));

            let pages = battles.len().div_ceil(PAGE_SIZE).max(1);
            self.page = self.page.min(pages - 1);
            ui.horizontal(|ui| {
                if ui.add_enabled(self.page > 0, egui::Button::new(crate::i18n::widget("Zurück"))).clicked() {
                    self.page -= 1;
                }
                ui.label(format!("{} / {pages}", self.page + 1));
                if ui.add_enabled(self.page + 1 < pages, egui::Button::new(crate::i18n::widget("Weiter"))).clicked() {
                    self.page += 1;
                }
            });

            egui::Grid::new("match_analysis_rows").striped(true).show(ui, |ui| {
                for label in ["Datum / Details", "Karte", "Panzer", "Stufe", "Gefechtsstufe", "Stufenabstand", "Gefechtsdauer", "Ergebnis", "Endstand"] {
                    ui.strong(crate::i18n::rich(label));
                }
                ui.end_row();
                for battle in battles.iter().skip(self.page * PAGE_SIZE).take(PAGE_SIZE) {
                    let row = data.get(&battle.key).unwrap_or(&missing);
                    if ui.link(&battle.date).clicked() {
                        *selected = Some(battle.key.clone());
                    }
                    ui.label(crate::i18n::widget(&battle.map));
                    ui.label(crate::ui::tank_name(&battle.tank));
                    ui.label(tier(Some(battle.tier).filter(|&n| n > 0)));
                    ui.label(tier(row.tiers.map(|(_, high)| high)));
                    let differences: Vec<_> = row.tier_differences(battle.tier).map(difference_label).collect();
                    ui.label(if differences.is_empty() { "–".into() } else { differences.join(" / ") });
                    ui.label(duration(row.seconds));
                    ui.label(crate::i18n::widget(match battle.result.as_deref() {
                        Some("win") => "Sieg",
                        Some("loss") => "Niederlage",
                        Some("draw") => "Unentschieden",
                        _ => "Offen",
                    }));
                    ui.label(score_label(row.score, "–"));
                    ui.end_row();
                }
            });
        });
    }
}

fn tank_breakdown(
    ui: &mut egui::Ui,
    battles: &[&Battle],
    data: &HashMap<String, Match>,
    missing: &Match,
) {
    let mut tanks = BTreeMap::<(&str, u8), Summary>::new();
    for battle in battles {
        tanks
            .entry((&battle.tank, battle.tier))
            .or_default()
            .add(battle, data.get(&battle.key).unwrap_or(missing));
    }
    if tanks.is_empty() {
        ui.label(crate::i18n::widget("Keine Gefechte für diese Auswahl."));
        return;
    }
    let mut tanks: Vec<_> = tanks.into_iter().collect();
    tanks.sort_by_key(|&((tank, _), ref summary)| (std::cmp::Reverse(summary.count), tank));
    egui::Grid::new("match_tank_breakdown")
        .striped(true)
        .show(ui, |ui| {
            for label in [
                "Panzer",
                "Stufe",
                "Gefechte",
                "Ø Dauer",
                "Sieg",
                "Niederlage",
                "Unentschieden",
                "Offen",
            ] {
                ui.strong(crate::i18n::rich(label));
            }
            ui.end_row();
            for ((tank, level), row) in tanks {
                ui.label(crate::ui::tank_name(tank));
                ui.label(tier(Some(level).filter(|&n| n > 0)));
                ui.label(row.count.to_string());
                ui.label(duration(row.duration.checked_div(row.timed)));
                for count in row.results {
                    ui.label(count.to_string());
                }
                ui.end_row();
            }
        });
}

fn score_list(ui: &mut egui::Ui, battles: &[&Battle], data: &HashMap<String, Match>) {
    let mut scores = BTreeMap::new();
    for battle in battles {
        let score = data.get(&battle.key).and_then(|entry| entry.score);
        *scores.entry(score).or_insert(0usize) += 1;
    }
    let mut scores: Vec<_> = scores.into_iter().collect();
    scores.sort_by_key(|&(score, count)| {
        (
            score.is_none(),
            std::cmp::Reverse(count),
            std::cmp::Reverse(score),
        )
    });
    egui::CollapsingHeader::new(crate::i18n::widget("Endstände nach Häufigkeit"))
        .default_open(true)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("match_score_list")
                .max_height(160.)
                .show(ui, |ui| {
                    egui::Grid::new("match_scores")
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong(crate::i18n::rich("Endstand"));
                            ui.strong(crate::i18n::rich("Gefechte"));
                            ui.end_row();
                            for (score, count) in scores {
                                ui.label(score_label(score, "Unbekannt"));
                                ui.label(count.to_string());
                                ui.end_row();
                            }
                        });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_uses_own_team_for_score_and_preserves_missing_values() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(r#"
            CREATE TABLE battles (battle_id TEXT, mode INTEGER, own_player_id INTEGER);
            CREATE TABLE battle_participants (battle_id TEXT, player_id INTEGER, tier INTEGER, team INTEGER, survived INTEGER);
            CREATE TABLE replay_documents (replay_path TEXT, block_index INTEGER, payload TEXT);
            CREATE TABLE replay_archive_battles (path TEXT, identity TEXT);
            INSERT INTO battles VALUES ('complete', 1, 42), ('partial', 1, 42), ('other', 2, 42);
            INSERT INTO battle_participants VALUES
                ('complete', 42, 8, 2, 1), ('complete', 43, 7, 2, 0),
                ('complete', 44, 9, 1, 0), ('complete', 45, 8, 1, 0),
                ('partial', 42, 8, 1, 0), ('partial', 43, NULL, 2, NULL);
            INSERT INTO replay_archive_battles VALUES ('fixture', 'complete');
            INSERT INTO replay_documents VALUES ('fixture', 1, '[{"common":{"duration":321}}]');
        "#).unwrap();

        let data = load(&db).unwrap();
        let complete = &data["complete"];
        assert_eq!(complete.tiers, Some((7, 9)));
        let mut vehicle_tiers = complete.vehicle_tiers.clone();
        vehicle_tiers.sort_unstable();
        assert_eq!(vehicle_tiers, [7, 8, 9]);
        assert_eq!(complete.tier_differences(9).collect::<Vec<_>>(), [-2]);
        assert_eq!(complete.tier_differences(8).collect::<Vec<_>>(), [-1, 1]);
        assert_eq!(complete.tier_differences(7).collect::<Vec<_>>(), [2]);
        assert_eq!(complete.score, Some((2, 1)));
        assert_eq!(duration(complete.seconds), "5:21");
        let same_tier = Match {
            tiers: Some((8, 8)),
            ..Match::default()
        };
        assert_eq!(same_tier.tier_differences(8).collect::<Vec<_>>(), [0]);
        let partial = &data["partial"];
        assert_eq!(partial.tier_differences(8).count(), 0);
        assert_eq!(partial.tiers, None);
        assert!(partial.vehicle_tiers.is_empty());
        assert_eq!(partial.score, None);
        assert_eq!(partial.seconds, None);
        assert!(!data.contains_key("other"));
    }
}
