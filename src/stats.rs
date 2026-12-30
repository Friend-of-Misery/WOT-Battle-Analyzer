use crate::replay::Battle;
use std::collections::BTreeMap;

#[derive(Default, Debug, Clone)]
pub struct Summary {
    pub count: usize,
    pub known_results: usize,
    pub wins: usize,
    pub damage: i64,
    pub damage_count: usize,
    pub assist: i64,
    pub assist_count: usize,
    pub base_xp: i64,
    pub xp_count: usize,
    pub kills: i64,
    pub kills_count: usize,
    pub credits: i64,
    pub credits_count: usize,
    pub paired_damage: i64,
    pub paired_received: i64,
    pub economy: crate::economy::EconomySummary,
    pub accuracy: crate::accuracy::AccuracySummary,
    pub spotting: i64,
    pub spotting_count: usize,
    pub tracking: i64,
    pub tracking_count: usize,
    pub stun: i64,
    pub stun_count: usize,
    pub blocked: i64,
    pub blocked_count: usize,
    pub survived: usize,
    pub survived_known: usize,
    pub mark: i64,
    pub mark_count: usize,
    pub damage_higher: i64,
    pub damage_same: i64,
    pub damage_lower: i64,
    pub tier_battles: usize,
    pub incoming_light: i64,
    pub incoming_medium: i64,
    pub incoming_heavy: i64,
    pub incoming_at: i64,
    pub incoming_spg: i64,
    pub incoming_battles: usize,
}
impl Summary {
    pub fn add(&mut self, b: &Battle) {
        self.count += 1;
        if let Some(r) = &b.result {
            self.known_results += 1;
            self.wins += usize::from(r == "win");
        }
        // End-result metrics only: incomplete replays must not bias the averages.
        if b.result.is_none() {
            return;
        }
        if let Some(economy) = &b.economy {
            self.economy.add(economy);
        }
        self.accuracy.add(b);
        if let Some(v) = b.damage {
            self.damage += v;
            self.damage_count += 1;
        }
        if let Some(v) = b.assist {
            self.assist += v;
            self.assist_count += 1;
        }
        if let Some(v) = b.base_xp {
            self.base_xp += v;
            self.xp_count += 1;
        }
        if let Some(v) = b.kills {
            self.kills += v;
            self.kills_count += 1;
        }
        if let Some(v) = b.credits {
            self.credits += v;
            self.credits_count += 1;
        }
        if let (Some(damage), Some(received)) = (b.damage, b.received) {
            self.paired_damage += damage;
            self.paired_received += received;
        }
        add_value(&mut self.spotting, &mut self.spotting_count, b.spotting_assist);
        add_value(&mut self.tracking, &mut self.tracking_count, b.tracking_assist);
        add_value(&mut self.stun, &mut self.stun_count, b.stun_assist);
        add_value(&mut self.blocked, &mut self.blocked_count, b.blocked);
        if let Some(survived) = b.survived {
            self.survived_known += 1;
            self.survived += usize::from(survived == 1);
        }
        if let Some(mark) = crate::replay::mark_damage(b) {
            self.mark += mark;
            self.mark_count += 1;
        }
        if let (Some(higher), Some(same), Some(lower)) =
            (b.damage_higher, b.damage_same, b.damage_lower)
        {
            self.damage_higher += higher;
            self.damage_same += same;
            self.damage_lower += lower;
            self.tier_battles += 1;
        }
        if let (Some(light), Some(medium), Some(heavy), Some(at), Some(spg)) = (
            b.incoming_light,
            b.incoming_medium,
            b.incoming_heavy,
            b.incoming_at,
            b.incoming_spg,
        ) {
            self.incoming_light += light;
            self.incoming_medium += medium;
            self.incoming_heavy += heavy;
            self.incoming_at += at;
            self.incoming_spg += spg;
            self.incoming_battles += 1;
        }
    }
    pub fn winrate(&self) -> Option<f64> {
        ratio(self.wins as f64 * 100., self.known_results)
    }
    pub fn avg_damage(&self) -> Option<f64> {
        ratio(self.damage as f64, self.damage_count)
    }
    pub fn avg_assist(&self) -> Option<f64> {
        ratio(self.assist as f64, self.assist_count)
    }
    pub fn avg_xp(&self) -> Option<f64> {
        ratio(self.base_xp as f64, self.xp_count)
    }
    pub fn avg_kills(&self) -> Option<f64> {
        ratio(self.kills as f64, self.kills_count)
    }
    pub fn avg_credits(&self) -> Option<f64> {
        ratio(self.credits as f64, self.credits_count)
    }
    pub fn damage_ratio(&self) -> Option<f64> {
        (self.paired_received > 0).then(|| self.paired_damage as f64 / self.paired_received as f64)
    }
    pub fn avg_spotting(&self) -> Option<f64> {
        ratio(self.spotting as f64, self.spotting_count)
    }
    pub fn avg_tracking(&self) -> Option<f64> {
        ratio(self.tracking as f64, self.tracking_count)
    }
    pub fn avg_stun(&self) -> Option<f64> {
        ratio(self.stun as f64, self.stun_count)
    }
    pub fn avg_blocked(&self) -> Option<f64> {
        ratio(self.blocked as f64, self.blocked_count)
    }
    pub fn survival_rate(&self) -> Option<f64> {
        (self.survived_known > 0).then(|| self.survived as f64 * 100. / self.survived_known as f64)
    }
    pub fn avg_mark(&self) -> Option<f64> {
        ratio(self.mark as f64, self.mark_count)
    }
    pub fn avg_damage_higher(&self) -> Option<f64> {
        ratio(self.damage_higher as f64, self.tier_battles)
    }
    pub fn avg_damage_same(&self) -> Option<f64> {
        ratio(self.damage_same as f64, self.tier_battles)
    }
    pub fn avg_damage_lower(&self) -> Option<f64> {
        ratio(self.damage_lower as f64, self.tier_battles)
    }
    pub fn tier_share(&self, part: i64) -> Option<f64> {
        let total = self.damage_higher + self.damage_same + self.damage_lower;
        (self.tier_battles > 0 && total > 0).then(|| part as f64 * 100. / total as f64)
    }
    pub fn avg_incoming(&self, part: i64) -> Option<f64> {
        ratio(part as f64, self.incoming_battles)
    }
}
fn add_value(sum: &mut i64, count: &mut usize, value: Option<i64>) {
    if let Some(value) = value {
        *sum += value;
        *count += 1;
    }
}
fn ratio(value: f64, count: usize) -> Option<f64> {
    (count > 0).then(|| value / count as f64)
}

pub fn summarize<'a>(battles: impl IntoIterator<Item = &'a Battle>) -> Summary {
    let mut s = Summary::default();
    for b in battles {
        s.add(b);
    }
    s
}
pub fn maps_by_class<'a>(
    battles: impl IntoIterator<Item = &'a Battle>,
) -> BTreeMap<(String, String), Summary> {
    let mut rows = BTreeMap::<_, Summary>::new();
    for b in battles {
        rows.entry((b.map.clone(), b.class.clone()))
            .or_default()
            .add(b);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::from_json;
    #[test]
    fn unknown_results_do_not_change_winrate_or_average() {
        let h = serde_json::json!({"playerName":"A","playerID":1,"playerVehicle":"T","dateTime":"08.11.2026 12:00:00","mapName":"M","mapDisplayName":"M","battleType":1});
        let mut win = from_json(&h, None, &Default::default()).unwrap();
        win.result = Some("win".into());
        win.damage = Some(1000);
        let unknown = from_json(&h, None, &Default::default()).unwrap();
        let s = summarize([&win, &unknown]);
        assert_eq!(s.count, 2);
        assert_eq!(s.known_results, 1);
        assert_eq!(s.winrate(), Some(100.));
        assert_eq!(s.avg_damage(), Some(1000.));
    }
    #[test]
    fn damage_ratio_uses_only_pairs_and_does_not_invent_infinite_values() {
        let h = serde_json::json!({"playerName":"A","playerID":1,"playerVehicle":"T","dateTime":"08.11.2026 12:00:00","mapName":"M","mapDisplayName":"M","battleType":1});
        let mut a = from_json(&h, None, &Default::default()).unwrap();
        a.result = Some("win".into());
        a.damage = Some(1000);
        a.received = Some(500);
        let mut missing = a.clone();
        missing.damage = Some(9000);
        missing.received = None;
        let s = summarize([&a, &missing]);
        assert_eq!(s.damage_ratio(), Some(2.));
        a.received = Some(0);
        assert_eq!(summarize([&a]).damage_ratio(), None);
    }
    #[test]
    fn missing_assist_split_is_not_zero_and_mark_uses_the_highest_component() {
        let h = serde_json::json!({"playerName":"A","playerID":1,"playerVehicle":"T","dateTime":"08.11.2026 12:00:00","mapName":"M","mapDisplayName":"M","battleType":1});
        let mut known = from_json(&h, None, &Default::default()).unwrap();
        known.result = Some("win".into());
        known.damage = Some(100);
        known.spotting_assist = Some(10);
        known.tracking_assist = Some(40);
        known.stun_assist = Some(0);
        known.survived = Some(1);
        let mut missing = known.clone();
        missing.stun_assist = None;
        missing.survived = None;
        missing.result = Some("loss".into());
        let summary = summarize([&known, &missing]);
        assert_eq!(summary.avg_mark(), Some(140.));
        assert_eq!(summary.mark_count, 1);
        assert_eq!(summary.avg_tracking(), Some(40.));
        assert_eq!(summary.stun_count, 1);
        assert_eq!(summary.survival_rate(), Some(100.));
        assert_eq!(summary.survived_known, 1);
    }
}
