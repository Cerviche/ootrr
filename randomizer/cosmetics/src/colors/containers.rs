//! Manual cosmetic slots for the body and accent of each container reward class.
//! Their order is also used by the editor's share strings. Append future slots
//! without moving existing ones.

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Category {
    SmallKey,
    BossKey,
    Piece,
    Heart,
    Skull,
    Major,
    Junk,
}

impl Category {
    pub const ALL: [Self; 7] = [
        Self::SmallKey,
        Self::BossKey,
        Self::Piece,
        Self::Heart,
        Self::Skull,
        Self::Major,
        Self::Junk,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::SmallKey => "Small keys",
            Self::BossKey => "Boss keys",
            Self::Piece => "Pieces of Heart",
            Self::Heart => "Heart Containers",
            Self::Skull => "Gold Skulltula Tokens",
            Self::Major => "Major items",
            Self::Junk => "Other items",
        }
    }
}

pub const GROUPS: [(&str, &str, &str); 3] = [
    ("pot", "Pots", "Shoulder"),
    ("crate", "Crates", "Crossbeam"),
    ("chest", "Chests", "Trim"),
];

/// Stable key shared by the editor, CLI, build requests and color strings.
pub fn part_id(group: &str, category: Category, accent: bool) -> String {
    let reward = [
        "small_key",
        "boss_key",
        "piece",
        "heart",
        "skull",
        "major",
        "junk",
    ][category as usize];
    format!(
        "container_{group}_{reward}_{}",
        if accent { "accent" } else { "body" }
    )
}

pub fn is_part(id: &str) -> bool {
    GROUPS.iter().any(|(group, _, _)| {
        Category::ALL.into_iter().any(|category| {
            id == part_id(group, category, false) || id == part_id(group, category, true)
        })
    })
}
