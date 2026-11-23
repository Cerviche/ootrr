use std::sync::OnceLock;

use crate::error::{Error as E, Res};
use crate::logic_items::ItemId;
use crate::rng::Rng;
use crate::settings::Settings;
use crate::slice::data::Data;
use crate::world::{LocId, Placement, World};

pub const SETTING: &str = "triforce_hunt";
pub const COUNT: &str = "triforce_count_per_world";
pub const GOAL: &str = "triforce_goal_per_world";
pub const ITEM: &str = "Triforce Piece";
pub const LOGIC_ITEM: &str = "Triforce_Piece";
pub const MAX: u16 = 200;

pub const JUNK: [&str; 20] = [
    "Rupee (1)",
    "Rupees (5)",
    "Rupees (20)",
    "Rupees (50)",
    "Rupees (200)",
    "Bomb (1)",
    "Bombs (5)",
    "Bombs (10)",
    "Bombs (20)",
    "Deku Nuts (5)",
    "Deku Nuts (10)",
    "Deku Stick (1)",
    "Deku Sticks (3)",
    "Arrows (5)",
    "Arrows (10)",
    "Arrows (30)",
    "Deku Seeds (30)",
    "Recovery Heart",
    "Magic Jar (Large)",
    "Business Scrub Seed",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hunt {
    pub count: u16,
    pub goal: u16,
}

impl Hunt {
    pub fn logic(&self) -> [(&'static str, &'static str); 2] {
        [(SETTING, "true"), (GOAL, num(self.goal))]
    }

    pub fn note(&self) -> String {
        format!(
            "Triforce Hunt: {} Triforce Pieces are shuffled into chests and {} of them win the game. Each piece adds one to a saved counter and says how many you have. The piece that reaches the goal saves the game and rolls the credits.",
            self.count, self.goal
        )
    }
}

pub fn num(n: u16) -> &'static str {
    static NUMS: OnceLock<Vec<String>> = OnceLock::new();
    let all: &'static Vec<String> = NUMS.get_or_init(|| (0..=MAX).map(|i| i.to_string()).collect());
    all.get(usize::from(n)).map(|s| s.as_str()).unwrap_or("0")
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Option<Hunt> {
    let on: bool = s.flag(SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    if !on {
        return None;
    }
    let get = |id: &str, bad: &mut Vec<String>| -> i64 {
        s.int(id).unwrap_or_else(|e| {
            bad.push(e.to_string());
            0
        })
    };
    let count: i64 = get(COUNT, bad);
    let goal: i64 = get(GOAL, bad);
    if count < 1 || count > i64::from(MAX) {
        bad.push(format!("{COUNT} is {count}, this build places 1 to {MAX} Triforce Pieces"));
        return None;
    }
    if goal < 1 || goal > count {
        bad.push(format!("{GOAL} is {goal}, it must be at least 1 and at most {COUNT} ({count})"));
        return None;
    }
    Some(Hunt { count: count as u16, goal: goal as u16 })
}

pub fn goal_rule(over: &[(&str, &str)]) -> Option<String> {
    if !over.iter().any(|(k, v)| *k == SETTING && *v == "true") {
        return None;
    }
    let g: &str = over.iter().find(|(k, _)| *k == GOAL).map(|(_, v)| *v)?;
    Some(format!("({LOGIC_ITEM}, {g})"))
}

pub fn spot_ok(d: &Data, name: &str) -> bool {
    name != crate::slice::treasure::LOC && d.cat.by_name(name).is_some_and(|c| c.kind == "chest") && crate::slice::dungeon_items::chest_ok(d, name)
}

pub fn fill_pool(d: &Data, w: &World, h: Hunt, free: &[LocId], base: &mut Placement, seed: &str) -> Res<String> {
    let piece: ItemId = w.item(ITEM).ok_or_else(|| E::Msg(format!("{ITEM} is not in the logic item list")))?;
    let junk: Vec<ItemId> = JUNK.iter().filter_map(|n| w.item(n)).collect();
    let spots: usize = free.iter().filter(|l| spot_ok(d, &w.locs[**l].name)).count();
    if spots < usize::from(h.count) {
        return Err(E::Msg(format!(
            "Triforce Hunt needs {} chests for its pieces but these settings shuffle only {spots} chests that can hold one; shuffle more chests or lower {COUNT}",
            h.count
        )));
    }
    let mut cand: Vec<LocId> = free.iter().copied().filter(|l| base.get(*l).is_some_and(|i| junk.contains(&i))).collect();
    if cand.len() < usize::from(h.count) {
        return Err(E::Msg(format!(
            "Triforce Hunt needs {} junk items to swap for its pieces but the shuffled locations hold only {}; shuffle more locations or lower {COUNT}",
            h.count,
            cand.len()
        )));
    }
    cand.sort_unstable();
    let mut r: Rng = Rng::from_text(&format!("{seed} triforce pieces"));
    r.shuffle(&mut cand);
    for l in cand.iter().take(usize::from(h.count)) {
        base.put(*l, piece);
    }
    Ok(h.note())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_static_and_cover_the_range() {
        assert_eq!(num(0), "0");
        assert_eq!(num(20), "20");
        assert_eq!(num(MAX), "200");
        assert!(std::ptr::eq(num(7), num(7)));
    }

    #[test]
    fn the_goal_rule_counts_pieces_only_when_the_hunt_is_on() {
        let h: Hunt = Hunt { count: 30, goal: 20 };
        assert_eq!(goal_rule(&h.logic()), Some("(Triforce_Piece, 20)".to_string()));
        assert_eq!(goal_rule(&[(GOAL, "20")]), None);
    }

    #[test]
    fn the_settings_are_read_and_checked() {
        let mut s: Settings = Settings::default();
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&s, &mut bad), None);
        assert!(bad.is_empty());
        s.set(SETTING, crate::settings::Value::Bool(true)).unwrap();
        s.set(COUNT, crate::settings::Value::Int(30)).unwrap();
        s.set(GOAL, crate::settings::Value::Int(20)).unwrap();
        assert_eq!(read(&s, &mut bad), Some(Hunt { count: 30, goal: 20 }));
        assert!(bad.is_empty());
        s.set(COUNT, crate::settings::Value::Int(500)).unwrap();
        assert_eq!(read(&s, &mut bad), None);
        assert_eq!(bad.len(), 1);
    }
}
