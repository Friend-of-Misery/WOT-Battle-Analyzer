//! Form, session, period and platoon summaries. No UI and no official expected values.
use crate::{replay::Battle, stats::Summary};
use std::collections::{BTreeMap, BTreeSet};

pub const RECENT_BATTLES: usize = 30;

#[derive(Clone, Debug)]
pub struct FormRow {
    pub tank: String,
    pub class: String,
    pub tier: u8,
    pub role: String,
    pub all: Summary,
    pub recent: Summary,
}

#[derive(Clone, Debug)]
pub struct SessionTank {
    pub tank: String,
    pub session: Summary,
    pub baseline: Summary,
}

#[derive(Clone, Debug)]
pub struct WeakBattle {
    pub key: String,
    pub date: String,
    pub tank: String,
    pub map: String,
    pub result: Option<String>,
    pub damage: Option<i64>,
    pub delta: Option<f64>,
    pub duration_seconds: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct SessionReport {
    pub start: Option<String>,
    pub summary: Summary,
    pub tanks: Vec<SessionTank>,
    pub weakest: Vec<WeakBattle>,
    /// Mean of damage minus that tank's average outside this session.
    pub damage_delta: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct PeriodSide {
    pub summary: Summary,
    pub newest: Option<String>,
    pub oldest: Option<String>,
}

#[derive(Clone, Debug)]
pub struct TankCompare {
    pub tank: String,
    pub recent: Summary,
    pub previous: Summary,
}

#[derive(Clone, Debug, Default)]
pub struct PeriodReport {
    pub recent: PeriodSide,
    pub previous: PeriodSide,
    pub tanks: Vec<TankCompare>,
}

#[derive(Clone, Debug)]
pub struct PartnerRow {
    pub account_id: i64,
    pub with_partner: Summary,
    pub without: Summary,
}

pub fn tank_form(history: &[&Battle], visible: &BTreeSet<String>) -> Vec<FormRow> {
    let mut groups = BTreeMap::<(String, String, u8, String), Vec<&Battle>>::new();
    for battle in newest_first(history) {
        if !visible.contains(&battle.tank) {
            continue;
        }
        groups
            .entry((
                battle.tank.clone(),
                battle.class.clone(),
                battle.tier,
                battle.role.clone(),
            ))
            .or_default()
            .push(battle);
    }
    groups
        .into_iter()
        .map(|((tank, class, tier, role), battles)| {
            let mut all = Summary::default();
            let mut recent = Summary::default();
            let mut recent_count = 0usize;
            for battle in &battles {
                all.add(battle);
                if recent_count < RECENT_BATTLES && battle.result.is_some() {
                    recent.add(battle);
                    recent_count += 1;
                }
            }
            FormRow {
                tank,
                class,
                tier,
                role,
                all,
                recent,
            }
        })
        .collect()
}

pub fn session_report(battles: &[Battle], player: &str) -> SessionReport {
    let start = crate::analysis::latest_session_start(battles, player);
    let Some(start) = start else {
        return SessionReport {
            start: None,
            summary: Summary::default(),
            tanks: Vec::new(),
            weakest: Vec::new(),
            damage_delta: None,
        };
    };
    let session: Vec<&Battle> = newest_first(
        &battles
            .iter()
            .filter(|battle| {
                battle.mode == 1
                    && (player.is_empty() || battle.player == player)
                    && battle.date >= start
            })
            .collect::<Vec<_>>(),
    );
    let keys: BTreeSet<_> = session.iter().map(|battle| battle.key.as_str()).collect();
    let mut summary = Summary::default();
    let mut session_tanks = BTreeMap::<String, Summary>::new();
    for battle in &session {
        summary.add(battle);
        session_tanks.entry(battle.tank.clone()).or_default().add(battle);
    }
    let mut baselines = BTreeMap::<String, Summary>::new();
    for battle in battles {
        if battle.mode == 1
            && (player.is_empty() || battle.player == player)
            && !keys.contains(battle.key.as_str())
            && session_tanks.contains_key(&battle.tank)
        {
            baselines.entry(battle.tank.clone()).or_default().add(battle);
        }
    }
    let mut deltas = Vec::new();
    let mut weakest = Vec::new();
    for battle in &session {
        if battle.result.is_none() {
            continue;
        }
        let Some(damage) = battle.damage else {
            continue;
        };
        let delta = baselines
            .get(&battle.tank)
            .and_then(|baseline| baseline.avg_damage())
            .map(|average| damage as f64 - average);
        if let Some(delta) = delta {
            deltas.push(delta);
        }
        weakest.push(WeakBattle {
            key: battle.key.clone(),
            date: battle.date.clone(),
            tank: battle.tank.clone(),
            map: battle.map.clone(),
            result: battle.result.clone(),
            damage: Some(damage),
            delta,
            duration_seconds: battle.duration_seconds,
        });
    }
    weakest.sort_by(|left, right| {
        match (left.delta, right.delta) {
            (Some(left_delta), Some(right_delta)) => left_delta
                .partial_cmp(&right_delta)
                .unwrap_or(std::cmp::Ordering::Equal),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => left
                .damage
                .unwrap_or(0)
                .cmp(&right.damage.unwrap_or(0)),
        }
        .then(left.date.cmp(&right.date))
    });
    weakest.truncate(3);
    let tanks = session_tanks
        .into_iter()
        .map(|(tank, session)| SessionTank {
            baseline: baselines.remove(&tank).unwrap_or_default(),
            tank,
            session,
        })
        .collect();
    SessionReport {
        start: Some(start),
        summary,
        tanks,
        weakest,
        damage_delta: (!deltas.is_empty()).then(|| deltas.iter().sum::<f64>() / deltas.len() as f64),
    }
}

pub fn periods(battles: &[&Battle], count: usize) -> PeriodReport {
    let count = count.max(1);
    let ordered = newest_first(battles);
    let split = count.min(ordered.len());
    let recent = &ordered[..split];
    let previous = &ordered[split..(split + count).min(ordered.len())];
    let mut report = PeriodReport {
        recent: side(recent),
        previous: side(previous),
        tanks: Vec::new(),
    };
    let mut tanks = BTreeMap::<String, (Summary, Summary)>::new();
    for battle in recent {
        tanks.entry(battle.tank.clone()).or_default().0.add(battle);
    }
    for battle in previous {
        tanks.entry(battle.tank.clone()).or_default().1.add(battle);
    }
    report.tanks = tanks
        .into_iter()
        .map(|(tank, (recent, previous))| TankCompare {
            tank,
            recent,
            previous,
        })
        .collect();
    report
}

pub fn partners(battles: &[&Battle], minimum: usize) -> Vec<PartnerRow> {
    let known: Vec<&Battle> = battles
        .iter()
        .copied()
        .filter(|battle| battle.platoon.is_some())
        .collect();
    let mut ids = BTreeMap::<i64, usize>::new();
    for battle in &known {
        if let Some(partners) = &battle.platoon {
            for &id in partners {
                *ids.entry(id).or_default() += usize::from(battle.result.is_some());
            }
        }
    }
    let mut rows = Vec::new();
    for (account_id, games) in ids {
        if games < minimum {
            continue;
        }
        let mut with_partner = Summary::default();
        let mut without = Summary::default();
        for battle in &known {
            let partners = battle.platoon.as_ref().map(Vec::as_slice).unwrap_or(&[]);
            if partners.contains(&account_id) {
                with_partner.add(battle);
            } else {
                without.add(battle);
            }
        }
        if with_partner.known_results >= minimum {
            rows.push(PartnerRow {
                account_id,
                with_partner,
                without,
            });
        }
    }
    rows.sort_by(|left, right| {
        right
            .with_partner
            .known_results
            .cmp(&left.with_partner.known_results)
            .then(left.account_id.cmp(&right.account_id))
    });
    rows
}

fn side(battles: &[&Battle]) -> PeriodSide {
    let mut summary = Summary::default();
    for battle in battles {
        summary.add(battle);
    }
    PeriodSide {
        summary,
        newest: battles.first().map(|battle| battle.date.clone()),
        oldest: battles.last().map(|battle| battle.date.clone()),
    }
}

fn newest_first<'a>(battles: &[&'a Battle]) -> Vec<&'a Battle> {
    let mut rows = battles.to_vec();
    rows.sort_unstable_by(|left, right| right.date.cmp(&left.date).then(left.key.cmp(&right.key)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::from_json;

    fn battle(date: &str, tank: &str) -> Battle {
        from_json(
            &serde_json::json!({
                "playerName":"P","playerID":1,"playerVehicle":tank,
                "dateTime":date,"mapName":"map","mapDisplayName":"Karte","battleType":1
            }),
            None,
            &Default::default(),
        )
        .unwrap()
    }

    #[test]
    fn last_window_uses_known_results_and_reports_a_shorter_sample() {
        let mut rows = Vec::new();
        for index in 0..31 {
            let mut row = battle(&format!("01.11.2026 12:{index:02}:00"), "A");
            row.result = Some(if index == 0 { "loss" } else { "win" }.into());
            row.damage = Some(index);
            row.key = index.to_string();
            rows.push(row);
        }
        let refs: Vec<_> = rows.iter().collect();
        let mut visible = BTreeSet::new();
        visible.insert("A".into());
        let form = tank_form(&refs, &visible);
        assert_eq!(form.len(), 1);
        assert_eq!(form[0].all.known_results, 31);
        assert_eq!(form[0].recent.known_results, 30);
        assert_eq!(form[0].recent.avg_damage(), Some((1..=30).sum::<i64>() as f64 / 30.));
        assert!(form[0].all.avg_damage().unwrap() < form[0].recent.avg_damage().unwrap());
    }

    #[test]
    fn session_compares_with_the_tank_average_outside_the_session() {
        let mut early = battle("08.11.2026 12:00:00", "A");
        early.result = Some("win".into());
        early.damage = Some(1000);
        early.key = "early".into();
        let mut first = battle("08.11.2026 16:10:00", "A");
        first.result = Some("loss".into());
        first.damage = Some(100);
        first.key = "first".into();
        let mut second = battle("08.11.2026 16:40:00", "A");
        second.result = Some("win".into());
        second.damage = Some(900);
        second.key = "second".into();
        let report = session_report(&[early, first, second], "P");
        assert_eq!(report.start.as_deref(), Some("2026-11-08 16:10:00"));
        assert_eq!(report.summary.count, 2);
        assert_eq!(report.tanks[0].baseline.avg_damage(), Some(1000.));
        assert_eq!(report.weakest[0].key, "first");
        assert_eq!(report.weakest[0].delta, Some(-900.));
        assert!(report.damage_delta.unwrap() < 0.);
    }

    #[test]
    fn periods_keep_the_newest_window_and_the_one_before_it() {
        let rows: Vec<_> = (0..5)
            .map(|index| {
                let mut row = battle(&format!("0{}.11.2026 12:00:00", index + 1), "A");
                row.key = index.to_string();
                row.result = Some("win".into());
                row.damage = Some(index * 10);
                row
            })
            .collect();
        let refs: Vec<_> = rows.iter().collect();
        let report = periods(&refs, 2);
        assert_eq!(report.recent.summary.count, 2);
        assert_eq!(report.recent.summary.avg_damage(), Some(35.));
        assert_eq!(report.previous.summary.avg_damage(), Some(15.));
        assert_eq!(report.tanks.len(), 1);
    }

    #[test]
    fn partners_below_the_minimum_stay_hidden_and_unknown_platoons_are_excluded() {
        let mut rows = Vec::new();
        for index in 0..4 {
            let mut row = battle(&format!("0{}.11.2026 12:00:00", index + 1), "A");
            row.key = index.to_string();
            row.result = Some("win".into());
            row.platoon = Some(if index < 3 { vec![5] } else { vec![] });
            rows.push(row);
        }
        rows.push({
            let mut row = battle("06.11.2026 12:00:00", "A");
            row.key = "unknown".into();
            row.result = Some("loss".into());
            row.platoon = None;
            row
        });
        let refs: Vec<_> = rows.iter().collect();
        assert!(partners(&refs, 4).is_empty());
        let shown = partners(&refs, 3);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].account_id, 5);
        assert_eq!(shown[0].with_partner.known_results, 3);
        assert_eq!(shown[0].without.known_results, 1);
    }
}
