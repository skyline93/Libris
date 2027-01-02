//! Domain types of the knowledge layer.
//!
//! Nothing here mentions an engine: a graph store and a vector store receive
//! and return these types, so a snapshot can be built by one implementation
//! and read by another.

use serde::{Deserialize, Serialize};

/// Id of a book.
pub type BookId = String;
/// Id of an entity inside a book.
pub type EntityId = String;
/// Id of a passage, `<book>:<section>:<seq>`.
pub type PassageId = String;

/// One immutable knowledge-base version of a book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KbVersion(pub i64);

impl KbVersion {
    /// The version a book has before any knowledge layer exists.
    pub const NONE: Self = Self(0);

    /// Whether a knowledge layer exists at this version.
    #[must_use]
    pub fn exists(self) -> bool {
        self.0 > 0
    }
}

/// What kind of thing an entity is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    /// A person or a named character.
    Person,
    /// A place.
    Place,
    /// A group, household or institution.
    Organization,
    /// A named object.
    Object,
    /// An idea, title or event.
    Concept,
}

impl EntityKind {
    /// Every kind, for prompts and mapping.
    pub const ALL: [Self; 5] = [
        Self::Person,
        Self::Place,
        Self::Organization,
        Self::Object,
        Self::Concept,
    ];

    /// Name used on the wire and in prompts.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Place => "place",
            Self::Organization => "organization",
            Self::Object => "object",
            Self::Concept => "concept",
        }
    }

    /// Parse a kind name, falling back to [`EntityKind::Concept`].
    #[must_use]
    pub fn parse(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == name.trim().to_ascii_lowercase())
            .unwrap_or(Self::Concept)
    }
}

/// The controlled predicates a relation is mapped to. The verb the text used
/// is kept beside it as `raw`, so nothing is lost by the mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Predicate {
    /// Belongs to a group or family.
    MemberOf,
    /// Is in a place.
    LocatedIn,
    /// Owns or carries.
    Owns,
    /// Knows or is acquainted with.
    Knows,
    /// Is related by blood or marriage.
    FamilyOf,
    /// Works for or serves.
    WorksFor,
    /// Opposes or fights.
    Opposes,
    /// Helps or protects.
    Helps,
    /// Harms or threatens.
    Harms,
    /// Brings about.
    Causes,
    /// Is a part of.
    PartOf,
    /// Wants or seeks.
    Wants,
    /// Says or reveals.
    Says,
    /// Happens before.
    Before,
    /// None of the above; the raw verb says what it is.
    RelatedTo,
}

impl Predicate {
    /// Every predicate, for prompts and mapping.
    pub const ALL: [Self; 15] = [
        Self::MemberOf,
        Self::LocatedIn,
        Self::Owns,
        Self::Knows,
        Self::FamilyOf,
        Self::WorksFor,
        Self::Opposes,
        Self::Helps,
        Self::Harms,
        Self::Causes,
        Self::PartOf,
        Self::Wants,
        Self::Says,
        Self::Before,
        Self::RelatedTo,
    ];

    /// Name used on the wire and in prompts.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MemberOf => "member_of",
            Self::LocatedIn => "located_in",
            Self::Owns => "owns",
            Self::Knows => "knows",
            Self::FamilyOf => "family_of",
            Self::WorksFor => "works_for",
            Self::Opposes => "opposes",
            Self::Helps => "helps",
            Self::Harms => "harms",
            Self::Causes => "causes",
            Self::PartOf => "part_of",
            Self::Wants => "wants",
            Self::Says => "says",
            Self::Before => "before",
            Self::RelatedTo => "related_to",
        }
    }

    /// Parse a predicate name, falling back to [`Predicate::RelatedTo`].
    #[must_use]
    pub fn parse(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|predicate| predicate.as_str() == name.trim().to_ascii_lowercase())
            .unwrap_or(Self::RelatedTo)
    }
}

/// Something the book names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    /// Id inside the book snapshot.
    pub id: EntityId,
    /// Book the entity belongs to.
    pub book_id: BookId,
    /// Canonical name.
    pub name: String,
    /// What kind of thing it is.
    pub kind: EntityKind,
    /// Other names the text uses for it.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Series the entity belongs to; reserved, never set in v1.
    #[serde(default)]
    pub series_id: Option<String>,
    /// Canonical entity across a series; reserved, never set in v1.
    #[serde(default)]
    pub canonical_id: Option<String>,
}

/// A place where an entity is named, with the words that name it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mention {
    /// The entity that is named.
    pub entity_id: EntityId,
    /// Passage the mention is in.
    pub passage_id: PassageId,
    /// Spine position of that passage.
    pub section_index: i64,
    /// Verbatim quote that names the entity.
    pub quote: String,
}

/// A relation between two entities, with the passage that states it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// Source entity.
    pub from: EntityId,
    /// Target entity.
    pub to: EntityId,
    /// Controlled predicate.
    pub predicate: Predicate,
    /// The verb or phrase the text used.
    pub raw: String,
    /// Passage that states the relation.
    pub passage_id: PassageId,
    /// Spine position of that passage.
    pub section_index: i64,
    /// Verbatim quote that states it.
    pub quote: String,
    /// How sure the extraction was, 0 to 1.
    pub confidence: f32,
}

/// An entity as found by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityRef {
    /// Entity id.
    pub id: EntityId,
    /// Canonical name.
    pub name: String,
    /// What kind of thing it is.
    pub kind: EntityKind,
}

/// What the graph knows about one entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityCard {
    /// The entity.
    pub entity: Entity,
    /// Where it is named, oldest first.
    pub mentions: Vec<Mention>,
    /// Relations it takes part in, oldest first.
    pub edges: Vec<Edge>,
}

/// A set of entities and relations to store as one snapshot.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GraphBatch {
    /// Entities.
    pub entities: Vec<Entity>,
    /// Where the entities are named.
    #[serde(default)]
    pub mentions: Vec<Mention>,
    /// Relations.
    pub edges: Vec<Edge>,
}

/// What a vector row describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VectorKind {
    /// A passage of the book.
    Passage,
    /// An entity's description.
    Entity,
}

impl VectorKind {
    /// Every kind, for prompts and mapping.
    pub const ALL: [Self; 2] = [Self::Passage, Self::Entity];

    /// Name used on the wire and in storage.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passage => "passage",
            Self::Entity => "entity",
        }
    }

    /// Parse a kind name, falling back to [`VectorKind::Passage`].
    #[must_use]
    pub fn parse(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == name.trim().to_ascii_lowercase())
            .unwrap_or(Self::Passage)
    }
}

/// One embedded item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VectorRow {
    /// Passage or entity id.
    pub id: String,
    /// What the row describes.
    pub kind: VectorKind,
    /// Book the row belongs to.
    pub book_id: BookId,
    /// Spine position; zero for entities.
    pub section_index: i64,
    /// Position inside the section; zero for entities.
    pub seq: i64,
    /// The vector.
    pub vector: Vec<f32>,
    /// Entities named in the passage, for seed lookup.
    #[serde(default)]
    pub entity_ids: Vec<EntityId>,
}

/// A nearest neighbour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VectorHit {
    /// Passage or entity id.
    pub id: String,
    /// What the row describes.
    pub kind: VectorKind,
    /// Book the row belongs to.
    pub book_id: BookId,
    /// Spine position.
    pub section_index: i64,
    /// Cosine similarity.
    pub score: f32,
    /// Entities named in the passage.
    pub entity_ids: Vec<EntityId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predicates_round_trip_and_fall_back() {
        for predicate in Predicate::ALL {
            assert_eq!(Predicate::parse(predicate.as_str()), predicate);
        }
        assert_eq!(Predicate::parse("smells like"), Predicate::RelatedTo);
        assert_eq!(Predicate::parse(" WORKS_FOR "), Predicate::WorksFor);
    }

    #[test]
    fn kinds_round_trip() {
        for kind in EntityKind::ALL {
            assert_eq!(EntityKind::parse(kind.as_str()), kind);
        }
        for kind in VectorKind::ALL {
            assert_eq!(VectorKind::parse(kind.as_str()), kind);
        }
        assert_eq!(EntityKind::parse("PERSON"), EntityKind::Person);
        assert_eq!(EntityKind::parse("alien"), EntityKind::Concept);
        assert_eq!(VectorKind::parse("chapter"), VectorKind::Passage);
    }

    #[test]
    fn the_empty_version_is_none() {
        assert!(!KbVersion::NONE.exists());
        assert!(KbVersion(1).exists());
    }
}
