use std::collections::BTreeMap as BM;

use crate::bfevfl::{Bf, Flow};
use crate::byml::Byml;
use crate::error::{Error as E, Res};
use crate::flow_locations::{dict_id, path_of, StagedFile};
use crate::progressive::{add_rows, ANALYZED_TABLE, SETTING_TABLE};
use crate::romfs::Romfs;
use crate::scrub_prices::{MSG_FILE, MSG_ID};
use crate::scrubs_b::banc::point;
use crate::scrubs_b::data::{book, Book, Scrub};
use crate::scrubs_b::flow::{edit, Sale};
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::edit::Edited;
use crate::slice::flow_pool::dest_form;
use crate::slice::tcg_keys::KEY_ITEM;
use crate::staging::{rewrite, Out};
use crate::zs;

pub const KEY_LABEL: &str = "OOTRR_Scrub_TCGKey";

const HEART_LINE: &str = "Enemy_Scrub_Business_Heart_01";

fn key_msg() -> String {
    format!("{MSG_ID}:{KEY_LABEL}")
}

pub fn key_line(heart: &str) -> Res<String> {
    if !heart.contains("Piece of Heart") || !heart.contains(". Shimmery") {
        return Err(E::Format("scrubs_b: the heart piece sale line changed, the game files differ"));
    }
    Ok(heart.replacen("Piece of Heart", KEY_ITEM, 1).replacen(". Shimmery", ".\nShimmery", 1))
}

fn msbt_in(es: &[crate::sarc::Entry]) -> Res<crate::msbt::Msbt> {
    let e: &crate::sarc::Entry = crate::sarc::get(es, MSG_FILE).ok_or_else(|| E::Msg(format!("the language archive has no {MSG_FILE}")))?;
    crate::msbt::parse(&e.data)
}

fn put_key_line(raw: &[u8], line: &str) -> Res<Vec<u8>> {
    let mut es: Vec<crate::sarc::Entry> = crate::sarc::parse(raw)?;
    let mut m: crate::msbt::Msbt = msbt_in(&es)?;
    m.put_markup(KEY_LABEL, line)?;
    crate::sarc::set(&mut es, MSG_FILE, m.write()?);
    crate::sarc::write(&es)
}

pub fn stage_text(rf: &mut Romfs, jobs: &[Job], more: &mut Vec<Out>) -> Res<()> {
    if !jobs.iter().any(|j| j.item == KEY_ITEM) {
        return Ok(());
    }
    let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.read_zs(crate::required::LANGUAGE)?)?;
    let heart: String = crate::msbt::to_markup(&msbt_in(&es)?.text(HEART_LINE)?);
    let line: String = key_line(&heart)?;
    for l in crate::hints::languages(rf)? {
        crate::dungeon_grant::merge(rf, more, &l, |raw: &[u8]| put_key_line(raw, &line))?;
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub scrub: Scrub,
    pub item: String,
    pub sale: Sale,
}

pub fn jobs(d: &Data, seed: &SeedFile) -> Res<Vec<Job>> {
    let b: &Book = book()?;
    let mut out: Vec<Job> = Vec::new();
    let tiers: BM<String, String> = if seed.placements.iter().any(|(l, i)| d.family(i).is_some() && d.flow.by_name(l).is_some_and(crate::scrubs_b::is_b)) {
        crate::slice::tier_order::fixed_actors(d, seed)?.assign
    } else {
        BM::new()
    };
    for (loc, item) in &seed.placements {
        let Some(l) = d.flow.by_name(loc) else {
            continue;
        };
        if !crate::scrubs_b::is_b(l) {
            continue;
        }
        let s: &Scrub = b.by_location(loc).ok_or_else(|| E::Msg(format!("{loc} has no scrub entry in data/scrubs_b.json")))?;
        if d.vanilla_of(loc) == Some(item.as_str()) {
            continue;
        }
        let i = d.item(item).ok_or_else(|| E::Msg(format!("unknown item {item}")))?;
        if !crate::scrubs_b::fits(d, loc, i) {
            return Err(E::Msg(format!("{loc} cannot sell {item}")));
        }
        // An upgrade sells the next tier the player lacks (flow::add wraps the sale), or the tier
        // the reach order fixed when the family's chain cannot be used (crate::slice::tier_order).
        let (a, family): (String, Option<&'static str>) = match (d.family(item), tiers.get(loc)) {
            (Some(_), Some(t)) => (t.clone(), None),
            (Some(f), None) => (crate::progressive::tiers(f)?.first().map(|t| t.to_string()).ok_or_else(|| E::Msg(format!("{f} has no tier")))?, Some(f)),
            (None, _) => (i.actor.clone().ok_or_else(|| E::Msg(format!("{item} has no remake item actor and cannot be placed")))?, None),
        };
        let forms: Vec<String> = family.map(|f| crate::ocarina_hold::forms(d, loc, f)).unwrap_or_default();
        let actor: String = dest_form(d, item, loc, a);
        let msg: String = if item == KEY_ITEM { key_msg() } else { b.label.clone() };
        out.push(Job { scrub: s.clone(), item: item.clone(), sale: Sale { entry: s.entry(), flag: s.flag.clone(), actor, price: s.price, family, forms, msg } });
    }
    out.sort_by(|x, y| x.scrub.key.cmp(&y.scrub.key));
    Ok(out)
}

pub fn banc(rf: &mut Romfs, jobs: &[Job], edits: &mut Vec<Edited>) -> Res<usize> {
    let mut by: BM<&str, Vec<(&crate::scrubs_b::Spot, String)>> = BM::new();
    for j in jobs {
        for sp in &j.scrub.spots {
            by.entry(sp.file.as_str()).or_default().push((sp, j.sale.entry.clone()));
        }
    }
    let mut n: usize = 0;
    for (f, list) in by {
        let at: Option<usize> = edits.iter().position(|e| e.file == f);
        let (raw, old): (Vec<u8>, usize) = match at {
            Some(i) => (edits[i].bytes.clone(), edits[i].old_len),
            None => {
                let b: Vec<u8> = rf.read_zs(f)?;
                let l: usize = b.len();
                (b, l)
            }
        };
        let mut y: Byml = Byml::parse(&raw)?;
        for (sp, entry) in list {
            if !point(&mut y, sp, &entry)? {
                return Err(E::Msg(format!("scrub {} was not found in {f}, the game files differ", sp.hash)));
            }
            n += 1;
        }
        let bytes: Vec<u8> = y.write()?;
        match at {
            Some(i) => edits[i].bytes = bytes,
            None => edits.push(Edited {
                file: f.to_string(),
                old_len: old,
                bytes,
                hits: Vec::new(),
                used: Vec::new(),
                hearts: Vec::new(),
                wraps: Vec::new(),
                touched: Vec::new(),
            }),
        }
    }
    Ok(n)
}

fn edit_flow(raw: &[u8], jobs: &[Job]) -> Res<Vec<u8>> {
    let mut bf: Bf = Bf::parse(raw)?;
    let f: &mut Flow = bf.flows.first_mut().ok_or(E::Format("scrubs_b: the scrub flow file holds no flow"))?;
    let sales: Vec<Sale> = jobs.iter().map(|j| j.sale.clone()).collect();
    edit(f, &sales)?;
    bf.write()
}

pub fn flow(rf: &mut Romfs, jobs: &[Job], files: &mut Vec<StagedFile>) -> Res<()> {
    if jobs.is_empty() {
        return Ok(());
    }
    let b: &Book = book()?;
    let path: String = path_of(&b.flow);
    match files.iter().position(|x| x.path == path) {
        Some(i) => {
            let id: Option<u32> = dict_id(&files[i].z);
            let raw: Vec<u8> = rf.zs.decompress(&files[i].z)?;
            let out: Vec<u8> = edit_flow(&raw, jobs)?;
            files[i].new = out.len();
            files[i].z = zs::compress_raw(&out, id)?;
        }
        None => {
            let o: Out = rewrite(rf, &path, |raw: &[u8]| edit_flow(raw, jobs))?;
            files.push(StagedFile { path: o.path, z: o.z, old: o.old, new: o.new });
        }
    }
    Ok(())
}

/// Adds the Death Mountain Crater scrub's bag check ([`crate::scrubs_b::flow::guard_shared`]) when
/// the scrub flow was staged. Runs after every other edit of the scrub sales.
pub fn shared_ammo(rf: &mut Romfs, files: &mut [StagedFile]) -> Res<()> {
    let path: String = path_of(crate::scrubs_b::flow::FILE);
    let Some(s) = files.iter_mut().find(|x| x.path == path) else {
        return Ok(());
    };
    let mut bf: Bf = Bf::parse(&rf.zs.decompress(&s.z)?)?;
    let f: &mut Flow = bf.flows.first_mut().ok_or(E::Format("scrubs_b: the scrub flow file holds no flow"))?;
    if crate::scrubs_b::flow::guard_shared(f)? {
        let out: Vec<u8> = bf.write()?;
        s.z = zs::compress_raw(&out, dict_id(&s.z))?;
        s.new = out.len();
    }
    Ok(())
}

fn add(raw: &[u8], template: &str, rows: &[(String, Option<String>)]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    add_rows(&mut y, template, rows)?;
    y.write()
}

pub fn rows(rf: &mut Romfs, jobs: &[Job], outs: &mut Vec<Out>, missing: bool) -> Res<usize> {
    if jobs.is_empty() {
        return Ok(0);
    }
    let b: &Book = book()?;
    let mut n: usize = 0;
    for table in [SETTING_TABLE, ANALYZED_TABLE] {
        let entry = |j: &Job| if table == SETTING_TABLE { Some(j.sale.entry.clone()) } else { None };
        let rs: Vec<(String, Option<String>)> = jobs.iter().map(|j| (j.sale.entry.clone(), entry(j))).collect();
        match outs.iter().position(|o| o.path == table) {
            Some(i) => {
                let id: Option<u32> = dict_id(&outs[i].z);
                let raw: Vec<u8> = rf.zs.decompress(&outs[i].z)?;
                let out: Vec<u8> = add(&raw, &b.template, &rs)?;
                outs[i].new = out.len();
                outs[i].z = zs::compress_raw(&out, id)?;
                n += 1;
            }
            None if missing => {
                outs.push(rewrite(rf, table, |raw: &[u8]| add(raw, &b.template, &rs))?);
                n += 1;
            }
            None => {}
        }
    }
    Ok(n)
}

pub fn notes(jobs: &[Job]) -> Vec<String> {
    if jobs.is_empty() {
        return Vec::new();
    }
    let mut v: Vec<String> = vec![format!("{} Business Scrubs became one time sales with a new event row each:", jobs.len())];
    for j in jobs {
        v.push(format!("  {} | {} | {} for {} rupees | sold flag {}", j.scrub.location, j.sale.entry, j.sale.actor, j.sale.price, j.sale.flag));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::{Kind, Val};
    use crate::msbt::{self, Msbt};
    use crate::sarc;
    use crate::settings::{Settings, Value};
    use crate::slice::edit::Built;
    use crate::slice::generate::{generate_data, GenOpts, Generated};
    use crate::slice::tcg_keys::{KEY_ACTOR, KEY_ITEM};
    use std::collections::BTreeSet as BS;
    use std::path::PathBuf as PB;
    use std::sync::OnceLock;

    const KEY_LABEL: &str = "OOTRR_Scrub_TCGKey";
    const KEY_MSG: &str = "EventFlowMsg/Enemy_Event:OOTRR_Scrub_TCGKey";
    const MSG_FILE: &str = "EventFlowMsg/Enemy_Event.msbt";
    const HEART: &str = "Enemy_Scrub_Business_Heart_01";
    const REAR: &str = "LW Deku Scrub Grotto Rear";
    const JABU: &str = "Jabu Jabus Belly Deku Scrub";
    const CHU: &str = "Bombchus (10)";
    const RED: &str = "Rupees (20)";
    const TAG: &str = "{2.12:100053696d706c6553686f705f5072696365ffff}";

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn on_data() -> Data {
        crate::slice::tcg_keys::with(Data::load().unwrap(), true)
    }

    fn seed(p: &[(&str, &str)]) -> SeedFile {
        let m: BM<String, String> = p.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        SeedFile::new("s", &Settings::default(), "g", m).unwrap()
    }

    fn settings(tcg: bool) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(crate::slice::treasure::SETTING, Value::s(if tcg { crate::slice::treasure::KEYS } else { crate::slice::treasure::OFF })).unwrap();
        s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
        s.set("shuffle_rewards", Value::s("supported")).unwrap();
        s.finish().unwrap()
    }

    #[test]
    fn the_key_line_names_the_key_and_breaks_before_shimmery() {
        let heart: String = format!("{{3.0:0f0000}}Look, a {{0.3:0000}}Piece of Heart{{0.3:ffff}}. Shimmery stuff! Only\n{TAG} rupees.");
        let want: String = format!("{{3.0:0f0000}}Look, a {{0.3:0000}}Small Key (Treasure Chest Game){{0.3:ffff}}.\nShimmery stuff! Only\n{TAG} rupees.");
        assert_eq!(key_line(&heart).unwrap(), want);
    }

    #[test]
    fn the_key_line_refuses_a_line_with_no_heart_piece_or_no_shimmery() {
        for heart in [format!("Look, a Heart Container. Shimmery! {TAG} rupees."), format!("Look, a Piece of Heart, shimmery! {TAG} rupees.")] {
            let e: String = key_line(&heart).expect_err(&heart).to_string();
            assert!(e.contains("the game files differ"), "{heart}: {e}");
        }
    }

    #[test]
    fn a_menu_scrub_sale_of_the_key_has_its_own_message_and_every_other_sale_keeps_the_book_label() {
        let d: Data = on_data();
        let s: SeedFile = seed(&[(REAR, KEY_ITEM), (JABU, CHU)]);
        let js: Vec<Job> = jobs(&d, &s).unwrap();
        let rear: &Job = js.iter().find(|j| j.scrub.location == REAR).unwrap();
        let jabu: &Job = js.iter().find(|j| j.scrub.location == JABU).unwrap();
        assert_eq!(rear.sale.actor, KEY_ACTOR);
        assert_eq!(rear.sale.msg, KEY_MSG);
        assert_eq!(jabu.sale.msg, book().unwrap().label);
        let plain: Vec<Job> = jobs(&d, &seed(&[(REAR, CHU)])).unwrap();
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].sale.msg, book().unwrap().label);
        let off: Vec<Job> = jobs(&Data::load().unwrap(), &seed(&[(REAR, CHU), (JABU, CHU)])).unwrap();
        assert_eq!(off.len(), 2);
        assert!(off.iter().all(|j| j.sale.msg == book().unwrap().label), "{off:?}");
    }

    struct Build {
        seed: SeedFile,
        b: Built,
    }

    fn make(r: &PB, s: &Settings, plando: &[String], tag: &str) -> Build {
        let d: Data = Data::load().unwrap();
        let o: GenOpts = GenOpts { plando: plando.iter().map(|p| crate::slice::plando::parse(p).unwrap()).collect(), ..GenOpts::default() };
        let g: Generated = generate_data(&d, s, "scrub tcg text", &o).unwrap();
        let out: PB = std::env::temp_dir().join(format!("osbk{tag}{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let b: Built = crate::slice::edit::build_for(&g.seed_file, r, &out, "sbk", crate::modpack::Host::Eden).unwrap();
        Build { seed: g.seed_file, b }
    }

    fn keyed() -> Option<(PB, &'static Build)> {
        let r: PB = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| make(&r, &settings(true), &[format!("{REAR}={KEY_ITEM}"), format!("{JABU}={CHU}")], "key"));
        Some((r, b))
    }

    fn unkeyed() -> Option<(PB, &'static Build)> {
        let r: PB = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| make(&r, &settings(true), &[format!("{REAR}={CHU}"), format!("{JABU}={RED}")], "chu"));
        Some((r, b))
    }

    fn mod_raw(rf: &mut Romfs, b: &Built, rel: &str) -> Option<Vec<u8>> {
        let p: PB = rel.split('/').fold(b.root.join("romfs"), |a, s| a.join(s));
        if !p.is_file() {
            return None;
        }
        Some(rf.zs.decompress(&std::fs::read(&p).unwrap()).unwrap())
    }

    fn enemy_event(raw: &[u8]) -> Msbt {
        let es: Vec<sarc::Entry> = sarc::parse(raw).unwrap();
        msbt::parse(&sarc::get(&es, MSG_FILE).unwrap().data).unwrap()
    }

    fn sale_msgs(rf: &mut Romfs, b: &Built) -> Vec<(String, String)> {
        let raw: Vec<u8> = mod_raw(rf, b, &path_of(crate::scrubs_b::FILE)).expect("the mod has no scrub flow");
        let bf: Bf = Bf::parse(&raw).unwrap();
        let mut out: Vec<(String, String)> = Vec::new();
        for e in &bf.flows[0].events {
            let Kind::Sub { params: Some(c), .. } = &e.kind else { continue };
            if let (Some(Val::Str(a)), Some(Val::Str(m))) = (c.get("SaleActor"), c.get("SaleMsg")) {
                out.push((a.clone(), m.clone()));
            }
        }
        out
    }

    fn scrub_labels(d: &Data, s: &SeedFile) -> BS<String> {
        s.placements
            .keys()
            .filter(|l| d.flow.by_name(l).is_some_and(|x| x.cat == "scrub_sale"))
            .map(|l| format!("OOTRR_Scrub_{}", l.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>()))
            .collect()
    }

    #[test]
    fn a_key_at_a_menu_scrub_sells_with_the_new_label_written_in_every_language() {
        let Some((r, x)) = keyed() else { return };
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let msgs: Vec<(String, String)> = sale_msgs(&mut rf, &x.b);
        let keys: Vec<&(String, String)> = msgs.iter().filter(|(a, _)| a == KEY_ACTOR).collect();
        assert!(!keys.is_empty(), "no key sale in {msgs:?}");
        assert!(keys.iter().all(|(_, m)| m == KEY_MSG), "{msgs:?}");
        assert!(msgs.iter().filter(|(a, _)| a != KEY_ACTOR).all(|(_, m)| m != KEY_MSG), "{msgs:?}");
        let fresh: Vec<&(String, String)> = msgs.iter().filter(|(a, _)| a != KEY_ACTOR && a != "Obj_Heart_Piece").collect();
        assert!(!fresh.is_empty(), "no Jabu sale in {msgs:?}");
        assert!(fresh.iter().all(|(_, m)| *m == book().unwrap().label), "{msgs:?}");
        let us: Msbt = enemy_event(&rf.read_zs("Mals/USen.Product.110.sarc.zs").unwrap());
        let heart: String = msbt::to_markup(&us.text(HEART).unwrap());
        assert!(heart.contains("Piece of Heart") && heart.contains(". Shimmery"), "{heart}");
        let want: String = heart.replace("Piece of Heart", KEY_ITEM).replace(". Shimmery", ".\nShimmery");
        assert_eq!(key_line(&heart).unwrap(), want);
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(langs.len() > 1, "{langs:?}");
        let extra: BS<String> = scrub_labels(&d, &x.seed);
        for l in &langs {
            let game: Msbt = enemy_event(&rf.read_zs(l).unwrap());
            let raw: Vec<u8> = mod_raw(&mut rf, &x.b, l).unwrap_or_else(|| panic!("the mod has no {l}"));
            let m: Msbt = enemy_event(&raw);
            let got: String = msbt::to_markup(&m.text(KEY_LABEL).unwrap_or_else(|e| panic!("{l} has no {KEY_LABEL}: {e}")));
            assert_eq!(got, want, "{l}");
            assert!(got.contains(TAG), "{l}: {got}");
            let old: BS<String> = game.names().into_iter().map(|(n, _)| n.to_string()).collect();
            for n in &old {
                assert_eq!(m.raw(n), game.raw(n), "{l} changed {n}");
            }
            let now: BS<String> = m.names().into_iter().map(|(n, _)| n.to_string()).collect();
            let added: BS<String> = now.difference(&old).cloned().collect();
            let mut want_added: BS<String> = extra.clone();
            want_added.insert(KEY_LABEL.to_string());
            assert_eq!(added, want_added, "{l}");
        }
    }

    #[test]
    fn no_key_at_a_menu_scrub_leaves_the_label_out_and_every_sale_on_the_book_label() {
        let Some((r, x)) = unkeyed() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let msgs: Vec<(String, String)> = sale_msgs(&mut rf, &x.b);
        assert!(!msgs.is_empty());
        let label: String = book().unwrap().label.clone();
        let fresh: Vec<&(String, String)> = msgs.iter().filter(|(a, _)| a != "Obj_Heart_Piece").collect();
        assert!(!fresh.is_empty(), "{msgs:?}");
        assert!(fresh.iter().all(|(_, m)| *m == label), "{msgs:?}");
        assert!(msgs.iter().all(|(_, m)| m != KEY_MSG), "{msgs:?}");
        for l in crate::hints::languages(&rf).unwrap() {
            if let Some(raw) = mod_raw(&mut rf, &x.b, &l) {
                assert!(enemy_event(&raw).find(KEY_LABEL).is_none(), "{l}");
            }
        }
    }
}
