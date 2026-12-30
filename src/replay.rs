use crate::vehicles::Catalog;
use anyhow::{Context, Result, ensure};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Battle {
    pub key: String,
    pub date: String,
    pub player: String,
    pub map: String,
    pub map_id: String,
    pub tank: String,
    pub class: String,
    pub tier: u8,
    #[serde(default)]
    pub role: String,
    pub mode: i64,
    pub result: Option<String>,
    pub damage: Option<i64>,
    pub assist: Option<i64>,
    pub kills: Option<i64>,
    pub base_xp: Option<i64>,
    pub credits: Option<i64>,
    #[serde(default)]
    pub economy: Option<crate::economy::Economy>,
    pub shots: Option<i64>,
    #[serde(default)]
    pub hits: Option<i64>,
    #[serde(default)]
    pub penetrations: Option<i64>,
    #[serde(default)]
    pub explosion_hits: Option<i64>,
    pub received: Option<i64>,
    /// Spotting assist. Missing stays unknown and is not treated as zero.
    #[serde(default)]
    pub spotting_assist: Option<i64>,
    #[serde(default)]
    pub tracking_assist: Option<i64>,
    #[serde(default)]
    pub stun_assist: Option<i64>,
    /// Personal `damageBlockedByArmor`, or the sum of detail rows when that total is absent.
    #[serde(default)]
    pub blocked: Option<i64>,
    /// 1 survived, 0 destroyed. Missing health or multiple records stay unknown.
    #[serde(default)]
    pub survived: Option<i64>,
    #[serde(default)]
    pub duration_seconds: Option<i64>,
    /// Damage dealt to higher, same and lower tiers. All three are set together, or all stay unknown.
    #[serde(default)]
    pub damage_higher: Option<i64>,
    #[serde(default)]
    pub damage_same: Option<i64>,
    #[serde(default)]
    pub damage_lower: Option<i64>,
    /// Incoming damage by enemy class. All five are set together, or all stay unknown.
    #[serde(default)]
    pub incoming_light: Option<i64>,
    #[serde(default)]
    pub incoming_medium: Option<i64>,
    #[serde(default)]
    pub incoming_heavy: Option<i64>,
    #[serde(default)]
    pub incoming_at: Option<i64>,
    #[serde(default)]
    pub incoming_spg: Option<i64>,
    /// `None` when the player list is missing. `Some([])` is a known solo battle.
    #[serde(default)]
    pub platoon: Option<Vec<i64>>,
}
/// Damage plus the highest of spotting, tracking and stun. The summed assist is a different number.
pub fn mark_damage(battle: &Battle) -> Option<i64> {
    let damage = battle.damage?;
    let spotting = battle.spotting_assist?;
    let tracking = battle.tracking_assist?;
    let stun = battle.stun_assist?;
    damage.checked_add(spotting.max(tracking).max(stun))
}
pub fn clock(seconds: Option<i64>) -> String {
    match seconds.filter(|value| *value >= 0) {
        Some(seconds) => format!("{}:{:02}", seconds / 60, seconds % 60),
        None => "–".into(),
    }
}
fn number(r: &mut impl Read) -> Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn json_block(r: &mut impl Read) -> Result<Value> {
    let size = number(r)? as usize;
    ensure!(size <= 16 * 1024 * 1024, "Replay JSON exceeds 16 MiB limit");
    let mut b = vec![0; size];
    r.read_exact(&mut b)?;
    Ok(serde_json::from_slice(&b)?)
}
fn text(v: &Value, key: &str) -> Result<String> {
    Ok(v[key]
        .as_str()
        .with_context(|| format!("Missing replay field: {key}"))?
        .to_owned())
}

pub fn parse(path: &Path, catalog: &Catalog) -> Result<Battle> {
    let mut reader = BufReader::new(File::open(path)?);
    ensure!(
        number(&mut reader)? == 0x1134_3212,
        "Invalid replay signature"
    );
    let count = number(&mut reader)?;
    ensure!((1..=16).contains(&count), "Invalid replay block count");
    let header = json_block(&mut reader)?;
    let results = if count >= 2 {
        Some(json_block(&mut reader)?)
    } else {
        None
    };
    from_json(&header, results.as_ref(), catalog)
}
pub fn from_json(header: &Value, result: Option<&Value>, catalog: &Catalog) -> Result<Battle> {
    let player = text(header, "playerName")?;
    let tank = text(header, "playerVehicle")?;
    let date = NaiveDateTime::parse_from_str(&text(header, "dateTime")?, "%d.%m.%Y %H:%M:%S")?
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    let map_id = text(header, "mapName")?;
    let mode = header["battleType"]
        .as_i64()
        .context("Missing battle type")?;
    let vehicle = catalog.get(&tank);
    let mut battle = Battle {
        key: serde_json::to_string(&serde_json::json!([
            date,
            header["playerID"],
            player,
            tank,
            map_id,
            mode
        ]))?,
        date,
        player,
        map: text(header, "mapDisplayName")?,
        map_id,
        tank,
        class: vehicle
            .map(|v| v.class.clone())
            .unwrap_or_else(|| "unknown".into()),
        tier: vehicle.map(|v| v.tier).unwrap_or(0),
        role: vehicle.map(|v| v.role.clone()).unwrap_or_default(),
        mode,
        result: None,
        damage: None,
        assist: None,
        kills: None,
        base_xp: None,
        credits: None,
        economy: None,
        shots: None,
        hits: None,
        penetrations: None,
        explosion_hits: None,
        received: None,
        spotting_assist: None,
        tracking_assist: None,
        stun_assist: None,
        blocked: None,
        survived: None,
        duration_seconds: None,
        damage_higher: None,
        damage_same: None,
        damage_lower: None,
        incoming_light: None,
        incoming_medium: None,
        incoming_heavy: None,
        incoming_at: None,
        incoming_spg: None,
        platoon: None,
    };
    let Some(result) = result else {
        return Ok(battle);
    };
    let Some((result, stats)) = single_vehicle_result(result) else {
        return Ok(battle);
    };
    let winner = result["common"]["winnerTeam"].as_i64();
    let team = stats["team"]
        .as_i64()
        .or_else(|| result["personal"]["avatar"]["team"].as_i64());
    battle.result = match (winner, team) {
        (Some(0), Some(1 | 2)) => Some("draw".into()),
        (Some(w @ (1 | 2)), Some(t @ (1 | 2))) => Some(if w == t { "win" } else { "loss" }.into()),
        _ => None,
    };
    battle.damage = stats["damageDealt"].as_i64();
    battle.spotting_assist = stats["damageAssistedRadio"].as_i64();
    battle.tracking_assist = stats["damageAssistedTrack"].as_i64();
    battle.stun_assist = stats["damageAssistedStun"].as_i64();
    battle.assist = battle
        .spotting_assist
        .zip(battle.tracking_assist)
        .zip(battle.stun_assist)
        .and_then(|((radio, track), stun)| radio.checked_add(track)?.checked_add(stun));
    battle.kills = stats["kills"].as_i64();
    battle.base_xp = stats["originalXP"].as_i64();
    battle.credits = stats["credits"].as_i64();
    battle.economy = Some(crate::economy::parse(stats));
    battle.shots = stats["shots"].as_i64().filter(|n| *n >= 0);
    // These are the opponent counters used by WoT's own SHOTS / HITS result records.
    battle.hits = stats["directEnemyHits"].as_i64().filter(|n| *n >= 0);
    battle.penetrations = stats["piercingEnemyHits"].as_i64().filter(|n| *n >= 0);
    battle.explosion_hits = stats["explosionHits"].as_i64().filter(|n| *n >= 0);
    battle.received = stats["damageReceived"].as_i64();
    battle.blocked = stats["damageBlockedByArmor"]
        .as_i64()
        .or_else(|| sum_detail(stats, "damageBlockedByArmor"));
    battle.duration_seconds = result["common"]["duration"].as_i64().filter(|n| *n > 0);
    battle.survived = own_records(result, header["playerID"].as_i64())
        .and_then(crate::replay_data::survived)
        .map(|alive| i64::from(alive));
    classify(&mut battle, header, stats, catalog);
    battle.platoon = platoon_partners(header, result);
    Ok(battle)
}
fn sum_detail(stats: &Value, field: &str) -> Option<i64> {
    let mut sum = 0i64;
    let mut any = false;
    for row in stats["details"].as_object()?.values() {
        if let Some(value) = row[field].as_i64() {
            any = true;
            sum = sum.saturating_add(value);
        }
    }
    any.then_some(sum)
}
fn detail_id(value: &str) -> Option<i64> {
    let value = value.trim().trim_start_matches('(').trim_end_matches(')');
    let id = value.split_once(',').map(|(id, _)| id.trim()).unwrap_or(value);
    id.parse().ok()
}
fn own_records<'a>(result: &'a Value, player_id: Option<i64>) -> Option<&'a Value> {
    let player_id = player_id?;
    result["vehicles"].as_object()?.values().find(|records| {
        let row = records
            .as_array()
            .and_then(|rows| rows.first())
            .unwrap_or(records);
        row["accountDBID"].as_i64() == Some(player_id)
    })
}
fn vehicle_of<'a>(header: &Value, id: i64, catalog: &'a Catalog) -> Option<&'a crate::vehicles::Vehicle> {
    let raw = header["vehicles"][id.to_string()]["vehicleType"].as_str()?;
    catalog.get(&raw.replacen(':', "-", 1))
}
fn classify(battle: &mut Battle, header: &Value, stats: &Value, catalog: &Catalog) {
    let Some(details) = stats["details"].as_object() else {
        return;
    };
    let mut higher = 0i64;
    let mut same = 0i64;
    let mut lower = 0i64;
    let mut tier_known = false;
    let mut incoming = [0i64; 5];
    let mut class_known = false;
    let mut tiers_complete = true;
    let mut classes_complete = true;
    for (key, row) in details {
        let vehicle = detail_id(key).and_then(|id| vehicle_of(header, id, catalog));
        let Some(vehicle) = vehicle else {
            tiers_complete &= row["damageDealt"].as_i64() == Some(0);
            classes_complete &= row["damageReceived"].as_i64() == Some(0);
            continue;
        };
        tiers_complete &= row["damageDealt"].as_i64().is_some_and(|n| n == 0 || vehicle.tier > 0);
        classes_complete &= row["damageReceived"].as_i64().is_some();
        if battle.tier > 0 && vehicle.tier > 0 {
            if let Some(dealt) = row["damageDealt"].as_i64() {
                tier_known = true;
                let bucket = if vehicle.tier > battle.tier {
                    &mut higher
                } else if vehicle.tier < battle.tier {
                    &mut lower
                } else {
                    &mut same
                };
                *bucket = bucket.saturating_add(dealt);
            }
        }
        if let Some(received) = row["damageReceived"].as_i64() {
            let index = match vehicle.class.as_str() {
                "lightTank" => Some(0),
                "mediumTank" => Some(1),
                "heavyTank" => Some(2),
                "AT-SPG" => Some(3),
                "SPG" => Some(4),
                _ => None,
            };
            if let Some(index) = index {
                class_known = true;
                incoming[index] = incoming[index].saturating_add(received);
            } else if received != 0 {
                classes_complete = false;
            }
        }
    }
    if tier_known && tiers_complete {
        battle.damage_higher = Some(higher);
        battle.damage_same = Some(same);
        battle.damage_lower = Some(lower);
    }
    if class_known && classes_complete {
        battle.incoming_light = Some(incoming[0]);
        battle.incoming_medium = Some(incoming[1]);
        battle.incoming_heavy = Some(incoming[2]);
        battle.incoming_at = Some(incoming[3]);
        battle.incoming_spg = Some(incoming[4]);
    }
}
fn platoon_partners(header: &Value, result: &Value) -> Option<Vec<i64>> {
    let players = result["players"].as_object()?;
    let own = header["playerID"].as_i64()?;
    let me = players.get(&own.to_string())?;
    let group = me["prebattleID"].as_i64()?;
    if group <= 0 {
        return Some(Vec::new());
    }
    let mut partners: Vec<i64> = players
        .iter()
        .filter_map(|(id, player)| {
            let id = id.parse::<i64>().ok()?;
            if id <= 0 || id == own {
                return None;
            }
            (player["prebattleID"].as_i64() == Some(group)).then_some(id)
        })
        .collect();
    partners.sort_unstable();
    partners.dedup();
    Some(partners)
}

pub fn single_vehicle_result(result: &Value) -> Option<(&Value, &Value)> {
    let result = if result.is_array() {
        &result[0]
    } else {
        result
    };
    let mut vehicles = result["personal"]
        .as_object()?
        .iter()
        .filter(|(key, _)| key.parse::<u32>().is_ok());
    let (_, stats) = vehicles.next()?;
    // Multi-vehicle modes need a separate aggregation model.
    if vehicles.next().is_some() {
        return None;
    }
    Some((result, stats))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn header() -> Value {
        serde_json::json!({"playerName":"Test", "playerID":42,"playerVehicle":"usa-A07_T20", "dateTime":"08.11.2026 17:00:00", "mapName":"map", "mapDisplayName":"Karte", "battleType":1})
    }
    #[test]
    fn missing_results_are_not_zero_or_loss() {
        let b = from_json(&header(), None, &Catalog::new()).unwrap();
        assert!(b.damage.is_none());
        assert!(b.result.is_none());
    }
    #[test]
    fn avatar_is_not_mistaken_for_vehicle_and_win_is_team_relative() {
        let r = serde_json::json!([{"personal":{"1569":{"team":2,"damageDealt":900,"damageAssistedRadio":50,"damageAssistedTrack":20,"damageAssistedStun":0},"avatar":{"team":2}},"common":{"winnerTeam":2}}]);
        let b = from_json(&header(), Some(&r), &Catalog::new()).unwrap();
        assert_eq!(b.result.as_deref(), Some("win"));
        assert_eq!(b.damage, Some(900));
        assert_eq!(b.assist, Some(70));
        assert_eq!(b.spotting_assist, Some(50));
        assert_eq!(b.tracking_assist, Some(20));
        assert_eq!(b.stun_assist, Some(0));
        assert_eq!(mark_damage(&b), Some(950));
        assert!(b.platoon.is_none());
    }
    #[test]
    fn partial_breakdowns_and_missing_platoon_ids_stay_unknown() {
        let mut catalog = Catalog::new();
        catalog.insert(
            "usa-A07_T20".into(),
            crate::vehicles::Vehicle {
                class: "mediumTank".into(),
                tier: 7,
                role: String::new(),
            },
        );
        catalog.insert(
            "germany-G55_E-75".into(),
            crate::vehicles::Vehicle {
                class: "heavyTank".into(),
                tier: 8,
                role: String::new(),
            },
        );
        catalog.insert(
            "ussr-R14_T-34-85".into(),
            crate::vehicles::Vehicle {
                class: "mediumTank".into(),
                tier: 6,
                role: String::new(),
            },
        );
        let header = serde_json::json!({
            "playerName":"Test","playerID":42,"playerVehicle":"usa-A07_T20",
            "dateTime":"08.11.2026 17:00:00","mapName":"map","mapDisplayName":"Karte","battleType":1,
            "vehicles":{
                "10":{"accountDBID":42,"vehicleType":"usa:A07_T20"},
                "20":{"vehicleType":"germany:G55_E-75"},
                "21":{"vehicleType":"ussr:R14_T-34-85"},
                "22":{"vehicleType":"france:unknown"}
            }
        });
        let result = serde_json::json!([{
            "common":{"winnerTeam":1,"duration":185},
            "players":{"42":{"team":1},"77":{"prebattleID":0}},
            "vehicles":{"10":{"accountDBID":42,"health":120}},
            "personal":{"1569":{
                "team":1,
                "damageDealt":150,
                "damageAssistedRadio":10,
                "damageAssistedTrack":40,
                "damageAssistedStun":0,
                "damageBlockedByArmor":80,
                "details":{
                    "(20, 0)":{"damageDealt":100,"damageReceived":40,"damageBlockedByArmor":250},
                    "(21, 0)":{"damageDealt":50,"damageReceived":15},
                    "(22, 0)":{"damageDealt":999,"damageReceived":999},
                    "(21, 1)":{"damageDealt":0,"damageReceived":5}
                }
            }}
        }]);
        let battle = from_json(&header, Some(&result), &catalog).unwrap();
        assert_eq!(battle.damage_higher, None);
        assert_eq!(battle.incoming_heavy, None);
        assert_eq!(battle.platoon, None);
        let mut result = result;
        result[0]["players"]["42"]["prebattleID"] = serde_json::json!(0);
        result[0]["personal"]["1569"]["details"].as_object_mut().unwrap().remove("(22, 0)");
        let battle = from_json(&header, Some(&result), &catalog).unwrap();
        assert_eq!(battle.damage_higher, Some(100));
        assert_eq!(battle.damage_same, Some(0));
        assert_eq!(battle.damage_lower, Some(50));
        assert_eq!(battle.incoming_heavy, Some(40));
        assert_eq!(battle.incoming_medium, Some(20));
        assert_eq!(battle.incoming_light, Some(0));
        assert_eq!(battle.blocked, Some(80));
        assert_eq!(battle.duration_seconds, Some(185));
        assert_eq!(battle.survived, Some(1));
        assert_eq!(battle.platoon, Some(vec![]));
        assert_eq!(clock(battle.duration_seconds), "3:05");
    }
    #[test]
    fn blocked_falls_back_to_detail_rows_only_when_the_personal_total_is_absent() {
        let result = serde_json::json!([{
            "personal":{"1":{"team":1,"details":{"(20, 0)":{"damageBlockedByArmor":200},"(21, 0)":{"damageBlockedByArmor":50}}}},
            "common":{"winnerTeam":1}
        }]);
        let battle = from_json(&header(), Some(&result), &Catalog::new()).unwrap();
        assert_eq!(battle.blocked, Some(250));
        assert!(battle.damage_higher.is_none());
        assert!(battle.incoming_heavy.is_none());
    }
    #[test]
    fn multiple_vehicles_are_not_silently_mixed() {
        let r = serde_json::json!([{"personal":{"1":{"damageDealt":100},"2":{"damageDealt":900}},"common":{"winnerTeam":1}}]);
        assert!(
            from_json(&header(), Some(&r), &Catalog::new())
                .unwrap()
                .damage
                .is_none()
        );
    }
}
