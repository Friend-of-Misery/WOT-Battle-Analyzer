use super::*;
use std::collections::BTreeSet;
use wot_insights::{review, stats::Summary};

pub(super) fn show(
    ui: &mut egui::Ui,
    mode: usize,
    filtered: &[&Battle],
    all: &[Battle],
    prefs: &mut Preferences,
    sorting: &mut Sorting,
) {
    match mode {
        2 => form(ui, filtered, all, prefs, sorting),
        3 => role(ui, filtered, prefs, sorting),
        4 => matchup(ui, filtered, prefs, sorting),
        _ => economy(ui, filtered, prefs, sorting),
    }
}

fn form(
    ui: &mut egui::Ui,
    filtered: &[&Battle],
    all: &[Battle],
    prefs: &mut Preferences,
    sorting: &mut Sorting,
) {
    ui.weak(crate::i18n::rich("Letzte 30 sind die neuesten Gefechte mit Ergebnis. Liegen weniger vor, gilt diese kleinere Zahl. Datums-, Sitzungs- und Kartenfilter ändern die Werte nicht, nur welche Panzer als Zeilen erscheinen."));
    let mut scope = prefs.filter.clone();
    scope.days = 0;
    scope.date_from.clear();
    scope.date_to.clear();
    scope.map.clear();
    let history = analysis::filter(
        all,
        &scope,
        &prefs.favorites,
        chrono::Local::now().date_naive(),
    );
    let visible: BTreeSet<_> = filtered.iter().map(|battle| battle.tank.clone()).collect();
    let mut rows = review::tank_form(&history, &visible);
    sort_by(&mut rows, sorting, |row| row.tank.as_str(), form_metric);
    table(ui, "tank_form", sorting, &rows, |ui, sorting| {
        sorting.heading(ui, "Panzer", Sort::Name);
        sorting.heading(ui, "Ergebnisse", Sort::Battles);
        sorting.heading(ui, "Letzte", Sort::Recent);
        sorting.heading(ui, "WR alle", Sort::Winrate);
        sorting.heading(ui, "WR letzte", Sort::RecentWinrate);
        sorting.heading(ui, "Δ WR", Sort::DeltaWinrate);
        sorting.heading(ui, "Ø Schaden", Sort::Damage);
        sorting.heading(ui, "Ø letzte", Sort::RecentDamage);
        sorting.heading(ui, "Δ Schaden", Sort::DeltaDamage);
    }, |ui, row| {
        tank_link(ui, &row.tank, prefs);
        ui.label(crate::i18n::widget(row.all.known_results.to_string()));
        ui.label(crate::i18n::widget(row.recent.known_results.to_string()))
            .on_hover_text(crate::i18n::widget("Gefechte mit Ergebnis im Fenster, höchstens 30"));
        rate(ui, row.all.winrate());
        rate(ui, row.recent.winrate());
        delta(ui, row.recent.winrate().zip(row.all.winrate()).map(|(recent, all)| recent - all), " %");
        ui.label(crate::i18n::widget(value(row.all.avg_damage(), "")));
        ui.label(crate::i18n::widget(value(row.recent.avg_damage(), "")));
        delta(
            ui,
            row.recent
                .avg_damage()
                .zip(row.all.avg_damage())
                .map(|(recent, all)| recent - all),
            "",
        );
    });
}

fn form_metric(row: &review::FormRow, column: Sort) -> Option<f64> {
    match column {
        Sort::Battles => Some(row.all.known_results as f64),
        Sort::Recent => Some(row.recent.known_results as f64),
        Sort::Winrate => row.all.winrate(),
        Sort::Damage => row.all.avg_damage(),
        Sort::RecentWinrate => row.recent.winrate(),
        Sort::RecentDamage => row.recent.avg_damage(),
        Sort::DeltaDamage => row
            .recent
            .avg_damage()
            .zip(row.all.avg_damage())
            .map(|(recent, all)| recent - all),
        Sort::DeltaWinrate => row
            .recent
            .winrate()
            .zip(row.all.winrate())
            .map(|(recent, all)| recent - all),
        _ => None,
    }
}

fn role(ui: &mut egui::Ui, battles: &[&Battle], prefs: &mut Preferences, sorting: &mut Sorting) {
    ui.weak(crate::i18n::rich("Sicht, Kette und Betäubung getrennt. Schaden + max. Assist nimmt den höchsten der drei, nicht die Summe. Fehlt ein Assist, zählt er nicht als null. Das ist kein MoE-Prozent."));
    let mut rows = analysis::tanks(battles);
    sort_by(&mut rows, sorting, |row| row.tank.as_str(), role_metric);
    table(ui, "tank_role", sorting, &rows, |ui, sorting| {
        sorting.heading(ui, "Panzer", Sort::Name);
        sorting.heading(ui, "Gefechte", Sort::Battles);
        sorting.heading(ui, "Ø Sicht", Sort::Spot);
        sorting.heading(ui, "Ø Kette", Sort::Track);
        sorting.heading(ui, "Ø Betäubung", Sort::Stun);
        sorting.heading(ui, "Ø Schaden + max. Assist", Sort::Mark);
        sorting.heading(ui, "Überleben", Sort::Survival);
        sorting.heading(ui, "Ø geblockt", Sort::Blocked);
    }, |ui, row| {
        let tank = row.tank.clone();
        let summary = &row.summary;
        let spotting = summary.avg_spotting();
        let tracking = summary.avg_tracking();
        let stun = summary.avg_stun();
        let mark = summary.avg_mark();
        let blocked = summary.avg_blocked();
        let survival = summary.survival_rate();
        let known = summary.known_results;
        tank_link(ui, &tank, prefs);
        ui.label(crate::i18n::widget(known.to_string()));
        for average in [spotting, tracking, stun, mark] {
            ui.label(crate::i18n::widget(value(average, "")));
        }
        rate(ui, survival);
        ui.label(crate::i18n::widget(value(blocked, "")));
    });
}

fn role_metric(row: &analysis::TankRow, column: Sort) -> Option<f64> {
    let summary = &row.summary;
    match column {
        Sort::Battles => Some(summary.known_results as f64),
        Sort::Spot => summary.avg_spotting(),
        Sort::Track => summary.avg_tracking(),
        Sort::Stun => summary.avg_stun(),
        Sort::Mark => summary.avg_mark(),
        Sort::Survival => summary.survival_rate(),
        Sort::Blocked => summary.avg_blocked(),
        _ => None,
    }
}

fn matchup(ui: &mut egui::Ui, battles: &[&Battle], prefs: &mut Preferences, sorting: &mut Sorting) {
    ui.weak(crate::i18n::rich("Nur Gegner mit Stufe und Klasse aus dem Fahrzeugkatalog. Unbekannte Fahrzeuge fallen heraus und gelten nicht als gleiche Stufe. Anteile sind Summen des zugeordneten Schadens, kein Mittel einzelner Gefechtsanteile."));
    let mut rows = analysis::tanks(battles);
    sort_by(&mut rows, sorting, |row| row.tank.as_str(), matchup_metric);
    table(ui, "tank_matchup", sorting, &rows, |ui, sorting| {
        sorting.heading(ui, "Panzer", Sort::Name);
        sorting.heading(ui, "Stufen", Sort::Battles);
        sorting.heading(ui, "Anteil höher", Sort::Higher);
        ui.strong(crate::i18n::rich("Anteil gleich"));
        ui.strong(crate::i18n::rich("Anteil tiefer"));
        ui.strong(crate::i18n::rich("Ø höher"));
        ui.strong(crate::i18n::rich("Ø gleich"));
        ui.strong(crate::i18n::rich("Ø tiefer"));
        ui.strong(crate::i18n::rich("Ø erlitten Light"));
        ui.strong(crate::i18n::rich("Medium"));
        ui.strong(crate::i18n::rich("Heavy"));
        ui.strong(crate::i18n::rich("TD"));
        ui.strong(crate::i18n::rich("Arty"));
    }, |ui, row| {
        let tank = row.tank.clone();
        let summary = &row.summary;
        let tier_battles = summary.tier_battles;
        let incoming_battles = summary.incoming_battles;
        let higher = summary.tier_share(summary.damage_higher);
        let same = summary.tier_share(summary.damage_same);
        let lower = summary.tier_share(summary.damage_lower);
        let averages = [
            summary.avg_damage_higher(),
            summary.avg_damage_same(),
            summary.avg_damage_lower(),
            summary.avg_incoming(summary.incoming_light),
            summary.avg_incoming(summary.incoming_medium),
            summary.avg_incoming(summary.incoming_heavy),
            summary.avg_incoming(summary.incoming_at),
            summary.avg_incoming(summary.incoming_spg),
        ];
        tank_link(ui, &tank, prefs);
        ui.label(crate::i18n::widget(tier_battles.to_string()))
            .on_hover_text(wot_insights::tr_format!(
                "{} Gefechte mit Klassenzuordnung",
                incoming_battles
            ));
        rate(ui, higher);
        rate(ui, same);
        rate(ui, lower);
        for average in averages {
            ui.label(crate::i18n::widget(value(average, "")));
        }
    });
}

fn matchup_metric(row: &analysis::TankRow, column: Sort) -> Option<f64> {
    let summary = &row.summary;
    match column {
        Sort::Battles => Some(summary.tier_battles as f64),
        Sort::Higher => summary.tier_share(summary.damage_higher),
        _ => None,
    }
}

fn economy(ui: &mut egui::Ui, battles: &[&Battle], prefs: &mut Preferences, sorting: &mut Sorting) {
    ui.weak(crate::i18n::rich("Munition ist der Creditpreis aus dem Replay. Die Geschossart fehlt, deshalb gibt es keinen Goldanteil am Schaden. Gold bleibt eine eigene Währung und wird hier nicht in Credits umgerechnet."));
    let mut rows = analysis::tanks(battles);
    sort_by(&mut rows, sorting, |row| row.tank.as_str(), economy_metric);
    table(ui, "tank_economy_quality", sorting, &rows, |ui, sorting| {
        sorting.heading(ui, "Panzer", Sort::Name);
        sorting.heading(ui, "Gefechte", Sort::Battles);
        sorting.heading(ui, "Winrate", Sort::Winrate);
        sorting.heading(ui, "Durchschläge/Treffer", Sort::PenetrationRate);
        sorting.heading(ui, "Ø Netto", Sort::Net);
        sorting.heading(ui, "Ø Munition", Sort::Ammo);
        ui.strong(crate::i18n::rich("Munition/Brutto"));
        ui.strong(crate::i18n::rich("Ø Reparatur"));
        sorting.heading(ui, "Ø geblockt", Sort::Blocked);
        sorting.heading(ui, "Überleben", Sort::Survival);
    }, |ui, row| {
        let tank = row.tank.clone();
        let summary = &row.summary;
        let known = summary.known_results;
        let winrate = summary.winrate();
        let pens = summary.accuracy.penetration_rate();
        let net = summary.economy.net.average();
        let ammunition = summary.economy.ammunition.average();
        let share = ammo_share(summary);
        let repair = summary.economy.repair.average();
        let blocked = summary.avg_blocked();
        let survival = summary.survival_rate();
        tank_link(ui, &tank, prefs);
        ui.label(crate::i18n::widget(known.to_string()));
        rate(ui, winrate);
        ui.label(crate::i18n::widget(value(pens, " %")));
        money_label(ui, net);
        money_label(ui, ammunition);
        ui.label(crate::i18n::widget(value(share, " %")));
        money_label(ui, repair);
        ui.label(crate::i18n::widget(value(blocked, "")));
        rate(ui, survival);
    });
}

fn economy_metric(row: &analysis::TankRow, column: Sort) -> Option<f64> {
    let summary = &row.summary;
    match column {
        Sort::Battles => Some(summary.known_results as f64),
        Sort::Winrate => summary.winrate(),
        Sort::PenetrationRate => summary.accuracy.penetration_rate(),
        Sort::Net => summary.economy.net.average(),
        Sort::Ammo => summary.economy.ammunition.average(),
        Sort::Blocked => summary.avg_blocked(),
        Sort::Survival => summary.survival_rate(),
        _ => None,
    }
}

fn ammo_share(summary: &Summary) -> Option<f64> {
    let gross = summary.economy.gross.average()?;
    let ammunition = summary.economy.ammunition.average()?;
    (gross > 0.).then_some(ammunition / gross * 100.)
}

fn sort_by<T>(
    rows: &mut [T],
    sorting: &Sorting,
    name: impl Fn(&T) -> &str,
    metric: impl Fn(&T, Sort) -> Option<f64>,
) {
    rows.sort_by(|left, right| {
        let order = if sorting.column == Sort::Name {
            tank_name(name(left)).cmp(&tank_name(name(right)))
        } else {
            metric(left, sorting.column)
                .partial_cmp(&metric(right, sorting.column))
                .unwrap_or(std::cmp::Ordering::Equal)
        };
        (if sorting.descending {
            order.reverse()
        } else {
            order
        })
        .then(name(left).cmp(name(right)))
    });
}

fn table<T>(
    ui: &mut egui::Ui,
    id: &str,
    sorting: &mut Sorting,
    rows: &[T],
    headings: impl FnOnce(&mut egui::Ui, &mut Sorting),
    mut cells: impl FnMut(&mut egui::Ui, &T),
) {
    egui::ScrollArea::both().id_salt(id).show(ui, |ui| {
        egui::Grid::new(id)
            .striped(true)
            .spacing([14., 7.])
            .show(ui, |ui| {
                headings(ui, sorting);
                ui.end_row();
                for row in rows {
                    cells(ui, row);
                    ui.end_row();
                }
            });
    });
}

fn tank_link(ui: &mut egui::Ui, tank: &str, prefs: &mut Preferences) {
    if ui
        .selectable_label(false, crate::i18n::widget(tank_name(tank)))
        .on_hover_text(crate::i18n::widget(tank))
        .clicked()
    {
        prefs.filter.tank = tank.to_string();
        prefs.view = 2;
    }
}

fn rate(ui: &mut egui::Ui, value_rate: Option<f64>) {
    ui.colored_label(
        wr_color(value_rate),
        egui::RichText::from(crate::i18n::rich(value(value_rate, " %"))).strong(),
    );
}

fn delta(ui: &mut egui::Ui, value_delta: Option<f64>, suffix: &str) {
    let (text, color) = signed(value_delta, suffix);
    ui.colored_label(color, egui::RichText::from(crate::i18n::rich(text)).strong());
}
