use std::path::Path as P;

use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const SETTING: &str = "winter_hyrule_field";
pub const NUM: u16 = 1225;
pub const LABEL: &str = "Winter Hyrule Field";
pub const TIP: &str = "Snow falls over Hyrule Field, and its grass, moss, ground, small rocks, plants and trees turn wintry. Untested in game.";

pub struct Swap {
    pub layer: &'static str,
    pub list: &'static str,
    pub key: &'static str,
    pub to: &'static str,
}

pub const SWAPS: [Swap; 5] = [
    Swap { layer: "Turf", list: "Foliage/ResTurfList/Default.game__foliage__ResTurfList.bgyml", key: "TurfList", to: "/Icy.game__foliage__ResTurf.gyml" },
    Swap { layer: "Moss", list: "Foliage/ResMossList/Default.game__foliage__ResMossList.bgyml", key: "MossList", to: "/IcyMoss.game__foliage__ResMoss.gyml" },
    Swap { layer: "Stone", list: "Foliage/ResStoneList/Default.game__foliage__ResStoneList.bgyml", key: "StoneList", to: "/Stone_IceCavern_A.game__foliage__ResStone.gyml" },
    Swap { layer: "Forest", list: "Foliage/ResForestList/Default.game__foliage__ResForestList.bgyml", key: "ForestList", to: "/ZoraFountain_ConiferTree_A.game__foliage__ResForest.gyml" },
    Swap { layer: "Undergrowth4", list: "Foliage/ResShootLeafUndergrowthList/Default4Leaf.game__foliage__ResShootLeafUndergrowthList.bgyml", key: "ShootLeafList", to: "/FoliageUndergrowth_14.game__foliage__ResShootLeafUndergrowth.gyml" },
];
pub const AGES: [&str; 2] = ["Adult", "Child"];

pub const PARAMS: [&str; 2] = ["Banc/GameBancParam/HyruleField_Adult.game__banc__GameBancParam.bgyml", "Banc/GameBancParam/HyruleField_Child.game__banc__GameBancParam.bgyml"];
pub const ENV_KEY: &str = "EnvEffectType";
pub const SNOW_ENV: &str = "ZoraFountain_Adult";

pub const TERRAIN: &str = "TerrainArc/HyruleField_02";
pub const SNOW_MATERIAL: u8 = 44;
const NO_MATERIAL: u8 = 127;

pub const SNOW_FROM: &str = "Banc/ZoraFountain/ZoraFountain_Adult_Static.bcett.byml.zs";
pub const SNOW_GYAML: &str = "EftLoc_CameraEnvSnowEffect";
pub const FIELDS: [&str; 2] = ["Banc/HyruleField/HyruleField_Adult_Dynamic.bcett.byml.zs", "Banc/HyruleField/HyruleField_Child_Dynamic.bcett.byml.zs"];
pub const SNOW_HASH: u64 = 0x5749_4E54_4552_0001;
pub const SNOW_AT: [f32; 3] = [-90.0, 190.0, 235.0];
pub const SNOW_SIZE: [f32; 3] = [1100.0, 450.0, 1000.0];

const FLNT_VERSION: u32 = 4;
const FLNT_HEAD: usize = 0x20;
const FLNT_ROW: usize = 12;
const FLNT_KIND: usize = 5;

const TARB: &[u8; 4] = b"TARB";
const TARB_HEAD: usize = 0x14;
const MATE_HEAD: usize = 0x34;

fn u32_at(b: &[u8], o: usize) -> Res<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or(Error::Format("winter: a file ends early"))
}

pub fn index_of(list: &Byml, key: &str, tail: &str) -> Res<u8> {
    let l: &[Node] = list.root.get(key).and_then(|n| n.as_arr()).ok_or(Error::Format("winter: a foliage list has no entries"))?;
    let i: usize = l.iter().position(|n| n.as_str().is_some_and(|s| s.ends_with(tail))).ok_or(Error::Format("winter: a foliage list lacks its icy preset"))?;
    u8::try_from(i).map_err(|_| Error::Format("winter: an icy preset sits past 255"))
}

pub fn icy_foliage(b: &mut [u8], kind: u8) -> Res<usize> {
    if u32_at(b, 0)? != FLNT_VERSION {
        return Err(Error::Format("winter: a foliage file has an unknown version"));
    }
    let cells: usize = u32_at(b, 4)? as usize;
    let table: usize = FLNT_HEAD + 4 * cells;
    let base: usize = table + 4 * (cells + 1);
    let n: usize = u32_at(b, table + 4 * cells)? as usize;
    if b.len() != base + FLNT_ROW * n {
        return Err(Error::Format("winter: a foliage file does not have the expected layout"));
    }
    for i in 0..n {
        b[base + FLNT_ROW * i + FLNT_KIND] = kind;
    }
    Ok(n)
}

pub fn snowy_ground(d: &mut [u8]) -> Res<usize> {
    let n: usize = u32_at(d, MATE_HEAD - 4)? as usize;
    if d.len() != MATE_HEAD + n || n % 8 != 0 {
        return Err(Error::Format("winter: a terrain material map has an unexpected size"));
    }
    let mut out: usize = 0;
    for v in &mut d[MATE_HEAD..MATE_HEAD + n / 2] {
        if *v < NO_MATERIAL {
            *v = SNOW_MATERIAL;
            out += 1;
        }
    }
    Ok(out)
}

pub fn unwrap_tarb(rf: &mut Romfs, b: &[u8]) -> Res<Vec<u8>> {
    if b.len() < TARB_HEAD || &b[..4] != TARB || u16::from_le_bytes([b[10], b[11]]) as usize != TARB_HEAD {
        return Err(Error::Format("winter: a terrain file is not TARB"));
    }
    let size: usize = u32_at(b, 0x0c)? as usize;
    let packed: usize = u32_at(b, 0x10)? as usize;
    if b.len() != TARB_HEAD + packed {
        return Err(Error::Format("winter: a terrain file has the wrong packed size"));
    }
    let d: Vec<u8> = rf.zs.decompress(&b[TARB_HEAD..])?;
    if d.len() != size {
        return Err(Error::Format("winter: a terrain file unpacks to the wrong size"));
    }
    Ok(d)
}

pub fn wrap_tarb(head: &[u8], d: &[u8]) -> Res<Vec<u8>> {
    let z: Vec<u8> = crate::title_logo::compress(d)?;
    let size: u32 = u32::try_from(d.len()).map_err(|_| Error::Format("winter: a terrain file is too large"))?;
    let packed: u32 = u32::try_from(z.len()).map_err(|_| Error::Format("winter: a terrain file is too large"))?;
    let mut out: Vec<u8> = head[..TARB_HEAD].to_vec();
    out[0x0c..0x10].copy_from_slice(&size.to_le_bytes());
    out[0x10..0x14].copy_from_slice(&packed.to_le_bytes());
    out.extend_from_slice(&z);
    Ok(out)
}

pub fn layer_path(age: &str, layer: &str) -> String {
    format!("Foliage/Placement/Scene/HyruleField/HyruleField_{age}.HyruleField_{age}.{layer}.flnt.zs")
}

pub fn snow_env(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    if !matches!(y.root.get(ENV_KEY), None | Some(Node::U32(_))) {
        return Err(Error::Format("winter: the field's effect type is not a hash"));
    }
    y.root.set(ENV_KEY, Node::U32(crate::murmur::murmur3_32(SNOW_ENV.as_bytes(), 0)));
    y.write()
}

pub fn snow_actor(from: &Byml) -> Res<Node> {
    let l: &[Node] = from.root.get("Actors").and_then(|n| n.as_arr()).ok_or(Error::Format("winter: the fountain map has no actors"))?;
    let a: &Node = l.iter().find(|a| a.get("Gyaml").and_then(|g| g.as_str()) == Some(SNOW_GYAML)).ok_or(Error::Format("winter: the fountain map has no snowfall"))?;
    let mut out: Node = a.clone();
    out.set("Hash", Node::U64(SNOW_HASH));
    out.set("Phive", Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(SNOW_HASH))]))]));
    out.set("SRTHash", Node::U32(SNOW_HASH as u32));
    out.set("Translate", Node::Arr(SNOW_AT.iter().map(|v| Node::F32(*v)).collect()));
    out.set("Scale", Node::Arr(SNOW_SIZE.iter().map(|v| Node::F32(*v)).collect()));
    out.remove("Rotate");
    Ok(out)
}

pub fn add_snow(raw: &[u8], a: &Node) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let l: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|n| n.as_arr_mut()).ok_or(Error::Format("winter: the field map has no actors"))?;
    if l.iter().any(|x| matches!(x.get("Hash"), Some(Node::U64(h)) if *h == SNOW_HASH)) {
        return Err(Error::Format("winter: the field map already holds the snowfall"));
    }
    l.push(a.clone());
    y.write()
}

fn foliage(rf: &mut Romfs, more: &mut Vec<Out>, path: &str, kind: u8) -> Res<()> {
    let mut b: Vec<u8> = rf.read_zs(path)?;
    icy_foliage(&mut b, kind)?;
    let n: usize = b.len();
    more.push(Out { path: path.to_string(), z: crate::title_logo::compress(&b)?, old: n, new: n });
    Ok(())
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, work: &P) -> Res<()> {
    for w in &SWAPS {
        let kind: u8 = index_of(&Byml::parse(&rf.read(w.list)?)?, w.key, w.to)?;
        for a in AGES {
            foliage(rf, more, &layer_path(a, w.layer), kind)?;
        }
    }
    for p in PARAMS {
        crate::staging::edit_staged(rf, more, work, p, false, snow_env)?;
    }
    let mut maps: Vec<String> = rf.list(TERRAIN)?;
    maps.retain(|f| f.ends_with(".mate"));
    maps.sort();
    if maps.is_empty() {
        return Err(Error::Format("winter: Hyrule Field has no terrain material maps"));
    }
    for p in maps {
        let b: Vec<u8> = rf.read(&p)?;
        let mut d: Vec<u8> = unwrap_tarb(rf, &b)?;
        snowy_ground(&mut d)?;
        let n: usize = d.len();
        more.push(Out { path: p, z: wrap_tarb(&b, &d)?, old: n, new: n });
    }
    let a: Node = snow_actor(&Byml::parse(&rf.read_zs(SNOW_FROM)?)?)?;
    for p in FIELDS {
        crate::staging::edit_staged(rf, more, work, p, true, |r| add_snow(r, &a))?;
    }
    Ok(())
}
