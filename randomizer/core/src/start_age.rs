use crate::error::{Error, Res};
use crate::rng::Rng;
use crate::settings::{Settings, Value};
use crate::start_state::Ops;

pub const SETTING: &str = "starting_age";
pub const NOTE: &str = "You start as an adult in the Temple of Time with the Master Sword. Rauru's reward is given when a new game starts.";
const SWORD: &str = "Weapon_Sword_Master";
const INTRO: [&str; 2] = ["HavePlayedEvent.Dm_Kokiri_0000", "HavePlayedEvent.Dm_Kokiri_0030"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    Child,
    Adult,
    Unsettled,
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Age {
    match s.text(SETTING) {
        Ok("child") => Age::Child,
        Ok("adult") => Age::Adult,
        Ok("random") => Age::Unsettled,
        Ok(v) => {
            bad.push(format!("{SETTING} is {v}, which is not a known choice"));
            Age::Child
        }
        Err(e) => {
            bad.push(e.to_string());
            Age::Child
        }
    }
}

pub fn door(age: Age, open: bool, bad: &mut Vec<String>) {
    if age != Age::Child && !open {
        bad.push(format!("{SETTING} is not child while the Door of Time is closed, set Door of Time to Open or Starting Age to Child"));
    }
}

pub fn child_only(s: &Settings) -> Res<()> {
    let mut bad: Vec<String> = Vec::new();
    match read(s, &mut bad) {
        Age::Child if bad.is_empty() => Ok(()),
        Age::Child => Err(Error::Msg(bad.join("\n"))),
        _ => Err(Error::Msg(format!("only a child start works with Archipelago, set {SETTING} to child"))),
    }
}

pub fn settle(s: &Settings, seed: &str) -> Res<Settings> {
    let mut out: Settings = s.clone();
    if s.text(SETTING)? == "random" {
        let n: u64 = Rng::from_text(&format!("{seed}/starting age")).below(2);
        out.set(SETTING, Value::s(if n == 0 { "child" } else { "adult" }))?;
    }
    Ok(out)
}

pub fn ops(rauru: &[String]) -> Ops {
    let mut flags: Vec<(String, bool)> = crate::story_skip::DRAW_FLAGS.iter().chain(INTRO.iter()).map(|n| (n.to_string(), true)).collect();
    flags.push(("Sequence_IsChildhood".to_string(), false));
    let mut steps: Vec<(String, String)> = Vec::new();
    for (c, st) in crate::story_skip::DRAW_STEPS {
        steps.push((c.to_string(), "Ready".to_string()));
        steps.push((c.to_string(), st.to_string()));
    }
    let enums: Vec<(String, String)> = crate::story_skip::DRAW_STEPS.iter().map(|(c, st)| (format!("Step_{c}"), st.to_string())).collect();
    let mut items: Vec<String> = vec![SWORD.to_string()];
    items.extend(rauru.iter().cloned());
    let (banc, start): (&str, &str) = crate::qol::navi_return::HOME_ADULT;
    Ops {
        steps,
        enums,
        flags,
        items,
        strs: vec![("PlayerStatus.EquipWeapon".to_string(), SWORD.to_string())],
        warp: Some((banc.to_string(), start.to_string())),
        ..Ops::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::model::Value;
    use crate::settings::Settings;
    use crate::start_state::Ops;

    fn with(age: &str) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::s(age)).unwrap();
        s
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    #[test]
    fn the_setting_id_is_starting_age() {
        assert_eq!(SETTING, "starting_age");
    }

    #[test]
    fn default_settings_read_as_a_child_start_with_no_complaint() {
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&Settings::default(), &mut bad), Age::Child);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn adult_and_random_read_as_adult_and_unsettled() {
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&with("child"), &mut bad), Age::Child);
        assert_eq!(read(&with("adult"), &mut bad), Age::Adult);
        assert_eq!(read(&with("random"), &mut bad), Age::Unsettled);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn a_child_start_needs_no_open_door_of_time() {
        let mut bad: Vec<String> = Vec::new();
        door(Age::Child, false, &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn an_adult_or_random_start_with_a_closed_door_asks_for_an_open_door_of_time() {
        for age in [Age::Adult, Age::Unsettled] {
            let mut bad: Vec<String> = Vec::new();
            door(age, false, &mut bad);
            assert_eq!(bad.len(), 1, "{age:?} {bad:?}");
            let m: &str = &bad[0];
            assert!(m.contains("starting_age"), "{m}");
            assert!(m.contains("Door of Time"), "{m}");
            assert!(m.contains("Open"), "{m}");
        }
    }

    #[test]
    fn an_open_door_of_time_accepts_every_age() {
        for age in [Age::Child, Age::Adult, Age::Unsettled] {
            let mut bad: Vec<String> = Vec::new();
            door(age, true, &mut bad);
            assert!(bad.is_empty(), "{age:?} {bad:?}");
        }
    }

    #[test]
    fn archipelago_accepts_only_a_child_start() {
        assert!(child_only(&Settings::default()).is_ok());
        assert!(child_only(&with("child")).is_ok());
        for age in ["adult", "random"] {
            let e: String = child_only(&with(age)).unwrap_err().to_string();
            assert!(e.contains("Archipelago"), "{age}: {e}");
        }
    }

    #[test]
    fn a_fixed_age_settles_to_the_same_settings_for_any_seed() {
        for age in ["child", "adult"] {
            let s: Settings = with(age);
            for seed in ["0", "1", "abc", "63", ""] {
                assert_eq!(settle(&s, seed).unwrap(), s, "{age} {seed}");
            }
        }
    }

    #[test]
    fn a_random_age_settles_to_child_or_adult_and_keeps_every_other_setting() {
        let mut s: Settings = with("random");
        s.set("open_door_of_time", Value::Bool(true)).unwrap();
        for i in 0..16 {
            let seed: String = i.to_string();
            let out: Settings = settle(&s, &seed).unwrap();
            let age: String = out.text(SETTING).unwrap().to_string();
            assert!(age == "child" || age == "adult", "{seed}: {age}");
            let mut back: Settings = out.clone();
            back.set(SETTING, Value::s("random")).unwrap();
            assert_eq!(back, s, "{seed}");
        }
    }

    #[test]
    fn a_random_age_settles_the_same_way_for_the_same_seed() {
        let s: Settings = with("random");
        for seed in ["0", "7", "hello", "ABCDEF123"] {
            let a: Settings = settle(&s, seed).unwrap();
            let b: Settings = settle(&s, seed).unwrap();
            assert_eq!(a.text(SETTING).unwrap(), b.text(SETTING).unwrap(), "{seed}");
            assert_ne!(a.text(SETTING).unwrap(), "random", "{seed}");
        }
    }

    #[test]
    fn a_random_age_picks_both_ages_often_over_sixty_four_seeds() {
        let s: Settings = with("random");
        let mut child: usize = 0;
        let mut adult: usize = 0;
        for i in 0..64 {
            let out: Settings = settle(&s, &i.to_string()).unwrap();
            match out.text(SETTING).unwrap() {
                "child" => child += 1,
                "adult" => adult += 1,
                v => panic!("{i}: {v}"),
            }
        }
        assert!(child >= 16, "child {child} adult {adult}");
        assert!(adult >= 16, "child {child} adult {adult}");
    }

    #[test]
    fn the_adult_ops_write_the_first_draw_state_sword_medal_and_temple_warp() {
        let o: Ops = ops(&["Item_Medal_Light".to_string()]);
        for n in crate::story_skip::DRAW_FLAGS {
            assert!(o.flags.contains(&(n.to_string(), true)), "{n}");
        }
        assert!(o.flags.contains(&("HavePlayedEvent.Dm_Kokiri_0000".to_string(), true)));
        assert!(o.flags.contains(&("HavePlayedEvent.Dm_Kokiri_0030".to_string(), true)));
        assert!(o.flags.contains(&("Sequence_IsChildhood".to_string(), false)));
        assert_eq!(
            o.steps,
            vec![
                pair("SageOfLight", "Ready"),
                pair("SageOfLight", "Complete"),
                pair("AllSage", "Ready"),
                pair("AllSage", "Step01"),
                pair("SageOfForest", "Ready"),
                pair("SageOfForest", "Step01"),
            ]
        );
        assert_eq!(o.enums, vec![pair("Step_SageOfLight", "Complete"), pair("Step_AllSage", "Step01"), pair("Step_SageOfForest", "Step01")]);
        assert_eq!(o.strs, vec![pair("PlayerStatus.EquipWeapon", "Weapon_Sword_Master")]);
        assert_eq!(o.items, vec!["Weapon_Sword_Master".to_string(), "Item_Medal_Light".to_string()]);
        let home: (String, String) = pair(crate::qol::navi_return::HOME_ADULT.0, crate::qol::navi_return::HOME_ADULT.1);
        assert_eq!(home, pair("Market_Adult", "LightPrelude"));
        assert_eq!(o.warp, Some(home));
    }

    #[test]
    fn the_adult_ops_keep_the_door_of_time_and_era_change_untouched() {
        let o: Ops = ops(&[]);
        assert!(!o.flags.is_empty() && !o.steps.is_empty() && !o.enums.is_empty() && !o.strs.is_empty());
        let bad = |n: &str| n.contains("DoorOfTime") || n.contains("AnotherEra");
        for (n, _) in &o.flags {
            assert!(!bad(n), "{n}");
        }
        for (a, b) in o.steps.iter().chain(o.enums.iter()).chain(o.strs.iter()) {
            assert!(!bad(a) && !bad(b), "{a} {b}");
        }
    }

    #[test]
    fn every_adult_flag_and_enum_is_a_known_game_data_name() {
        let rows: &str = include_str!("../../../data/flags.json");
        let o: Ops = ops(&["Item_Medal_Light".to_string()]);
        let names: Vec<&String> = o.flags.iter().map(|(n, _)| n).chain(o.enums.iter().map(|(n, _)| n)).collect();
        assert!(!names.is_empty());
        for n in names {
            assert!(rows.contains(&format!("\"name\":\"{n}\"")), "{n} is not in flags.json");
        }
    }

    #[test]
    fn the_quests_the_adult_start_readies_have_no_dependency_in_the_game() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped the quest table check, no romfs at {}", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(crate::start_state::QUEST_TABLE).unwrap();
        let y: crate::byml::Byml = crate::byml::Byml::parse(&raw).unwrap();
        let rows: &[crate::byml::Node] = y.root.as_arr().unwrap();
        let mut deps: Vec<(String, String)> = Vec::new();
        for q in ["SageOfLight", "AllSage", "SageOfForest"] {
            let id: String = format!("Work/Challenge/{q}.game__challenge__Challenge.gyml");
            let row: &crate::byml::Node = rows.iter().find(|r| r.get("__RowId").and_then(|v| v.as_str()) == Some(id.as_str())).unwrap_or_else(|| panic!("no row {id}"));
            let dep: String = match row.get("DependFlagName") {
                None => String::new(),
                Some(crate::byml::Node::Str(s)) => s.clone(),
                Some(v) => panic!("{q} DependFlagName is not text: {v:?}"),
            };
            eprintln!("{q} DependFlagName={dep:?}");
            deps.push(pair(q, &dep));
        }
        assert_eq!(deps, vec![pair("SageOfLight", ""), pair("AllSage", ""), pair("SageOfForest", "")]);
    }
}
