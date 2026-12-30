//! Typed access to the single relational battle model. No Battle JSON is stored.
use crate::{economy::Economy, replay::Battle};
use anyhow::Result;
use rusqlite::{Connection, params};
pub const TABLE: &str = r#"CREATE TABLE IF NOT EXISTS battles (battle_id TEXT PRIMARY KEY,date TEXT NOT NULL DEFAULT '',player TEXT NOT NULL DEFAULT '',map TEXT NOT NULL DEFAULT '',map_id TEXT NOT NULL DEFAULT '',tank TEXT NOT NULL DEFAULT '',class TEXT NOT NULL DEFAULT '',tier INTEGER NOT NULL DEFAULT 0,role TEXT NOT NULL DEFAULT '',mode INTEGER NOT NULL DEFAULT 0,result TEXT,damage INTEGER,assist INTEGER,kills INTEGER,base_xp INTEGER,credits INTEGER,shots INTEGER,hits INTEGER,penetrations INTEGER,explosion_hits INTEGER,received INTEGER,own_player_id INTEGER,results_available INTEGER NOT NULL DEFAULT 0,summary_available INTEGER NOT NULL DEFAULT 0,spotting_assist INTEGER,tracking_assist INTEGER,stun_assist INTEGER,blocked INTEGER,survived INTEGER,duration_seconds INTEGER,damage_higher INTEGER,damage_same INTEGER,damage_lower INTEGER,incoming_light INTEGER,incoming_medium INTEGER,incoming_heavy INTEGER,incoming_at INTEGER,incoming_spg INTEGER,platoon_known INTEGER);
CREATE INDEX IF NOT EXISTS battles_date ON battles(date DESC,battle_id);
CREATE INDEX IF NOT EXISTS battles_tank ON battles(tank);
CREATE TABLE IF NOT EXISTS battle_economy(battle_id TEXT PRIMARY KEY REFERENCES battles(battle_id),gross INTEGER,base INTEGER,premium INTEGER,personal_reserve INTEGER,clan_reserve INTEGER,missions INTEGER,other INTEGER,repair INTEGER,ammunition INTEGER,consumables INTEGER,gold_expenses INTEGER,bond_expenses INTEGER);"#;
pub fn save(db: &Connection, b: &Battle) -> Result<bool> {
    let platoon_known = b.platoon.is_some().then_some(1i64);
    let changed=db.execute("INSERT INTO battles(battle_id,date,player,map,map_id,tank,class,tier,role,mode,result,damage,assist,kills,base_xp,credits,shots,hits,penetrations,explosion_hits,received,summary_available,spotting_assist,tracking_assist,stun_assist,blocked,survived,duration_seconds,damage_higher,damage_same,damage_lower,incoming_light,incoming_medium,incoming_heavy,incoming_at,incoming_spg,platoon_known) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,1,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36) ON CONFLICT(battle_id) DO UPDATE SET date=excluded.date,player=excluded.player,map=excluded.map,map_id=excluded.map_id,tank=excluded.tank,class=excluded.class,tier=excluded.tier,role=excluded.role,mode=excluded.mode,result=excluded.result,damage=excluded.damage,assist=excluded.assist,kills=excluded.kills,base_xp=excluded.base_xp,credits=excluded.credits,shots=excluded.shots,hits=excluded.hits,penetrations=excluded.penetrations,explosion_hits=excluded.explosion_hits,received=excluded.received,summary_available=1,spotting_assist=excluded.spotting_assist,tracking_assist=excluded.tracking_assist,stun_assist=excluded.stun_assist,blocked=excluded.blocked,survived=excluded.survived,duration_seconds=excluded.duration_seconds,damage_higher=excluded.damage_higher,damage_same=excluded.damage_same,damage_lower=excluded.damage_lower,incoming_light=excluded.incoming_light,incoming_medium=excluded.incoming_medium,incoming_heavy=excluded.incoming_heavy,incoming_at=excluded.incoming_at,incoming_spg=excluded.incoming_spg,platoon_known=excluded.platoon_known WHERE battles.summary_available=0 OR battles.result IS NULL OR excluded.result IS NOT NULL",params![b.key,b.date,b.player,b.map,b.map_id,b.tank,b.class,b.tier,b.role,b.mode,b.result,b.damage,b.assist,b.kills,b.base_xp,b.credits,b.shots,b.hits,b.penetrations,b.explosion_hits,b.received,b.spotting_assist,b.tracking_assist,b.stun_assist,b.blocked,b.survived,b.duration_seconds,b.damage_higher,b.damage_same,b.damage_lower,b.incoming_light,b.incoming_medium,b.incoming_heavy,b.incoming_at,b.incoming_spg,platoon_known])? > 0;
    if changed {
        if let Some(e) = &b.economy {
            db.execute("INSERT INTO battle_economy VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13) ON CONFLICT(battle_id) DO UPDATE SET gross=excluded.gross,base=excluded.base,premium=excluded.premium,personal_reserve=excluded.personal_reserve,clan_reserve=excluded.clan_reserve,missions=excluded.missions,other=excluded.other,repair=excluded.repair,ammunition=excluded.ammunition,consumables=excluded.consumables,gold_expenses=excluded.gold_expenses,bond_expenses=excluded.bond_expenses",params![b.key,e.gross,e.base,e.premium,e.personal_reserve,e.clan_reserve,e.missions,e.other,e.repair,e.ammunition,e.consumables,e.gold_expenses,e.bond_expenses])?;
        } else {
            db.execute("DELETE FROM battle_economy WHERE battle_id=?1", [&b.key])?;
        }
    }
    Ok(changed)
}
const SELECT: &str = "SELECT b.battle_id,b.date,b.player,b.map,b.map_id,b.tank,b.class,b.tier,b.role,b.mode,b.result,b.damage,b.assist,b.kills,b.base_xp,b.credits,b.shots,b.hits,b.penetrations,b.explosion_hits,b.received,e.battle_id,e.gross,e.base,e.premium,e.personal_reserve,e.clan_reserve,e.missions,e.other,e.repair,e.ammunition,e.consumables,e.gold_expenses,e.bond_expenses,b.spotting_assist,b.tracking_assist,b.stun_assist,b.blocked,b.survived,b.duration_seconds,b.damage_higher,b.damage_same,b.damage_lower,b.incoming_light,b.incoming_medium,b.incoming_heavy,b.incoming_at,b.incoming_spg,b.platoon_known,(SELECT group_concat(partner_account_id, ',') FROM (SELECT partner_account_id FROM battle_platoon WHERE battle_id=b.battle_id ORDER BY partner_account_id)) FROM battles b LEFT JOIN battle_economy e USING(battle_id)";
fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Battle> {
    let platoon_known: Option<i64> = r.get(48)?;
    let partners: Option<String> = r.get(49)?;
    Ok(Battle {
        key: r.get(0)?,
        date: r.get(1)?,
        player: r.get(2)?,
        map: r.get(3)?,
        map_id: r.get(4)?,
        tank: r.get(5)?,
        class: r.get(6)?,
        tier: r.get(7)?,
        role: r.get(8)?,
        mode: r.get(9)?,
        result: r.get(10)?,
        damage: r.get(11)?,
        assist: r.get(12)?,
        kills: r.get(13)?,
        base_xp: r.get(14)?,
        credits: r.get(15)?,
        shots: r.get(16)?,
        hits: r.get(17)?,
        penetrations: r.get(18)?,
        explosion_hits: r.get(19)?,
        received: r.get(20)?,
        economy: if r.get::<_, Option<String>>(21)?.is_some() {
            Some(Economy {
                gross: r.get(22)?,
                base: r.get(23)?,
                premium: r.get(24)?,
                personal_reserve: r.get(25)?,
                clan_reserve: r.get(26)?,
                missions: r.get(27)?,
                other: r.get(28)?,
                repair: r.get(29)?,
                ammunition: r.get(30)?,
                consumables: r.get(31)?,
                gold_expenses: r.get(32)?,
                bond_expenses: r.get(33)?,
            })
        } else {
            None
        },
        spotting_assist: r.get(34)?,
        tracking_assist: r.get(35)?,
        stun_assist: r.get(36)?,
        blocked: r.get(37)?,
        survived: r.get(38)?,
        duration_seconds: r.get(39)?,
        damage_higher: r.get(40)?,
        damage_same: r.get(41)?,
        damage_lower: r.get(42)?,
        incoming_light: r.get(43)?,
        incoming_medium: r.get(44)?,
        incoming_heavy: r.get(45)?,
        incoming_at: r.get(46)?,
        incoming_spg: r.get(47)?,
        platoon: (platoon_known == Some(1)).then(|| {
            partners
                .unwrap_or_default()
                .split(',')
                .filter(|part| !part.is_empty())
                .filter_map(|part| part.parse().ok())
                .collect()
        }),
    })
}
pub fn all(db: &Connection) -> Result<Vec<Battle>> {
    let mut stmt = db.prepare(&format!(
        "{SELECT} WHERE b.summary_available=1 ORDER BY b.date DESC,b.battle_id"
    ))?;
    let values = stmt
        .query_map([], row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(values)
}
pub fn get(db: &Connection, key: &str) -> Result<Option<Battle>> {
    use rusqlite::OptionalExtension;
    Ok(db
        .query_row(
            &format!("{SELECT} WHERE b.battle_id=?1 AND b.summary_available=1"),
            [key],
            row,
        )
        .optional()?)
}
pub const JSON_VIEW: &str = "CREATE VIEW battle_json AS SELECT b.battle_id AS identity,b.date,json_object('key',b.battle_id,'date',b.date,'player',b.player,'map',b.map,'map_id',b.map_id,'tank',b.tank,'class',b.class,'tier',b.tier,'role',b.role,'mode',b.mode,'result',b.result,'damage',b.damage,'assist',b.assist,'kills',b.kills,'base_xp',b.base_xp,'credits',b.credits,'shots',b.shots,'hits',b.hits,'penetrations',b.penetrations,'explosion_hits',b.explosion_hits,'received',b.received,'spotting_assist',b.spotting_assist,'tracking_assist',b.tracking_assist,'stun_assist',b.stun_assist,'blocked',b.blocked,'survived',b.survived,'duration_seconds',b.duration_seconds,'damage_higher',b.damage_higher,'damage_same',b.damage_same,'damage_lower',b.damage_lower,'incoming_light',b.incoming_light,'incoming_medium',b.incoming_medium,'incoming_heavy',b.incoming_heavy,'incoming_at',b.incoming_at,'incoming_spg',b.incoming_spg,'platoon_known',b.platoon_known,'economy',json(CASE WHEN e.battle_id IS NULL THEN 'null' ELSE json_object('gross',e.gross,'base',e.base,'premium',e.premium,'personal_reserve',e.personal_reserve,'clan_reserve',e.clan_reserve,'missions',e.missions,'other',e.other,'repair',e.repair,'ammunition',e.ammunition,'consumables',e.consumables,'gold_expenses',e.gold_expenses,'bond_expenses',e.bond_expenses) END)) AS payload FROM battles b LEFT JOIN battle_economy e USING(battle_id) WHERE b.summary_available=1;";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::from_json;
    use crate::vehicles::{Catalog, Vehicle};

    #[test]
    fn extended_fields_and_platoon_roundtrip() {
        let db = Connection::open_in_memory().unwrap();
        crate::migrations::initialize(&db).unwrap();
        let mut catalog = Catalog::new();
        catalog.insert(
            "usa-A07_T20".into(),
            Vehicle {
                class: "mediumTank".into(),
                tier: 7,
                role: String::new(),
            },
        );
        catalog.insert(
            "germany-G55_E-75".into(),
            Vehicle {
                class: "heavyTank".into(),
                tier: 8,
                role: String::new(),
            },
        );
        let header = serde_json::json!({
            "playerName":"Test","playerID":42,"playerVehicle":"usa-A07_T20",
            "dateTime":"08.11.2026 17:00:00","mapName":"map","mapDisplayName":"Karte","battleType":1,
            "vehicles":{"10":{"accountDBID":42,"vehicleType":"usa:A07_T20","health":0},"20":{"vehicleType":"germany:G55_E-75"}}
        });
        let result = serde_json::json!([{
            "common":{"winnerTeam":1,"duration":90},
            "players":{"42":{"team":1,"prebattleID":7},"77":{"prebattleID":7},"88":{"prebattleID":1}},
            "vehicles":{"10":{"accountDBID":42,"health":0}},
            "personal":{"1569":{"team":1,"damageDealt":400,"damageAssistedRadio":30,"damageAssistedTrack":0,"damageAssistedStun":5,"damageBlockedByArmor":12,"credits":1000,"originalCredits":800,"autoRepairCost":10,"autoLoadCost":[20,0],"autoEquipCost":[0,0,0],"shots":4,"directEnemyHits":2,"piercingEnemyHits":1,"details":{"(20, 0)":{"damageDealt":400,"damageReceived":50}}}}
        }]);
        let battle = from_json(&header, Some(&result), &catalog).unwrap();
        assert_eq!(battle.platoon, Some(vec![77]));
        save(&db, &battle).unwrap();
        for partner in battle.platoon.as_deref().unwrap_or(&[]) {
            db.execute(
                "INSERT INTO battle_platoon(battle_id,partner_account_id) VALUES (?1,?2)",
                params![battle.key, partner],
            )
            .unwrap();
        }
        let loaded = all(&db).unwrap();
        assert_eq!(loaded.len(), 1);
        let loaded = &loaded[0];
        assert_eq!(loaded.spotting_assist, Some(30));
        assert_eq!(loaded.tracking_assist, Some(0));
        assert_eq!(loaded.stun_assist, Some(5));
        assert_eq!(loaded.blocked, Some(12));
        assert_eq!(loaded.survived, Some(0));
        assert_eq!(loaded.duration_seconds, Some(90));
        assert_eq!(loaded.damage_higher, Some(400));
        assert_eq!(loaded.damage_same, Some(0));
        assert_eq!(loaded.damage_lower, Some(0));
        assert_eq!(loaded.incoming_heavy, Some(50));
        assert_eq!(loaded.platoon, Some(vec![77]));
        assert_eq!(loaded.economy.as_ref().and_then(|e| e.ammunition), Some(20));
        assert_eq!(loaded.credits, Some(1000));
    }
}
