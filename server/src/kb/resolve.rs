//! Deciding which mentions are the same entity.
//!
//! Exact names and aliases merge, and so does a name whose content words are a
//! subset of a name already seen ("Mira" inside "Mira Voss"). A subset match
//! can be wrong, so it is only used when exactly one entity matches; anything
//! ambiguous gets a new id, because a duplicate lowers recall while a wrong
//! merge puts one character's deeds in another's file.

use std::collections::{HashMap, HashSet};

use crate::store::model::EntityId;

/// Assigns stable ids to names as a book is read.
#[derive(Debug, Default)]
pub struct Resolver {
    /// Lowercased name or alias to the entity that claimed it.
    claimed: HashMap<String, EntityId>,
    /// Normalised name to id.
    names: HashMap<String, EntityId>,
    /// Ids handed out, to keep new ids unique.
    taken: HashSet<EntityId>,
}

impl Resolver {
    /// Resolve a name that may be new.
    ///
    /// An exact name or alias that one entity already claimed resolves to
    /// that entity. Anything else gets a new id derived from the name.
    pub fn resolve(&mut self, name: &str, aliases: &[String]) -> EntityId {
        let keys = std::iter::once(name)
            .chain(aliases.iter().map(String::as_str))
            .map(key)
            .filter(|key| !key.is_empty())
            .collect::<Vec<_>>();
        if let Some(id) = keys
            .iter()
            .find_map(|key| self.claimed.get(key))
            .cloned()
            .or_else(|| self.unique_subset(name))
        {
            for key in keys {
                self.claim(&key, &id);
            }
            self.names.insert(key(name), id.clone());
            return id;
        }

        let id = self.fresh(name);
        for key in keys {
            self.claim(&key, &id);
        }
        self.names.insert(key(name), id.clone());
        id
    }

    /// Point every name and alias of one entity at another entity.
    ///
    /// Used by similarity merging: the absorbed id disappears and its names
    /// resolve to the survivor.
    pub fn merge(&mut self, name: &str, into: &str) {
        let Some(from) = self.names.get(&key(name)).cloned() else {
            return;
        };
        if from == into {
            return;
        }
        for value in self.names.values_mut() {
            if *value == from {
                into.clone_into(value);
            }
        }
        for value in self.claimed.values_mut() {
            if *value == from {
                into.clone_into(value);
            }
        }
    }

    /// The id a name resolved to, if it has been seen.
    #[must_use]
    pub fn id_of(&self, name: &str) -> Option<&EntityId> {
        let key = key(name);
        self.names.get(&key).or_else(|| self.claimed.get(&key))
    }

    /// A single entity whose content words contain this name's content words.
    fn unique_subset(&self, name: &str) -> Option<EntityId> {
        let words = content_words(name);
        if words.is_empty() {
            return None;
        }
        let mut found: Option<EntityId> = None;
        for (known, id) in &self.names {
            let known_words = content_words(known);
            if !words.is_subset(&known_words) || words.len() == known_words.len() {
                continue;
            }
            match &found {
                Some(existing) if existing != id => return None,
                Some(_) => {}
                None => found = Some(id.clone()),
            }
        }
        found
    }

    fn claim(&mut self, key: &str, id: &EntityId) {
        self.claimed
            .entry(key.to_owned())
            .or_insert_with(|| id.clone());
    }

    fn fresh(&mut self, name: &str) -> EntityId {
        let base = slug(name);
        let mut id = format!("entity:{base}");
        let mut suffix = 2;
        while !self.taken.insert(id.clone()) {
            id = format!("entity:{base}-{suffix}");
            suffix += 1;
        }
        id
    }
}

/// Words carrying identity, without articles and prepositions.
fn content_words(name: &str) -> HashSet<String> {
    const IGNORED: [&str; 6] = ["the", "a", "an", "of", "de", "la"];
    name.split_whitespace()
        .map(|word| {
            word.trim_matches(|ch: char| !ch.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|word| !word.is_empty() && !IGNORED.contains(&word.as_str()))
        .collect()
}

/// Lowercase, collapse whitespace and punctuation.
#[must_use]
pub fn key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// A stable, readable id fragment.
#[must_use]
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let out = out.trim_matches('-').chars().take(48).collect::<String>();
    if out.is_empty() {
        "unnamed".to_owned()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_names_and_aliases_merge() {
        let mut resolver = Resolver::default();
        let first = resolver.resolve("Mira Voss", &["Captain Voss".to_owned()]);
        let second = resolver.resolve("mira  voss", &[]);
        let third = resolver.resolve("Captain Voss", &[]);
        assert_eq!(first, second);
        assert_eq!(first, third);
        assert_eq!(resolver.id_of("MIRA VOSS").cloned(), Some(first));
    }

    #[test]
    fn a_new_name_gets_a_stable_unique_id() {
        let mut resolver = Resolver::default();
        let first = resolver.resolve("Old Tam", &[]);
        let second = resolver.resolve("Anselm Reid", &[]);
        assert_eq!(first, "entity:old-tam");
        assert_eq!(second, "entity:anselm-reid");
        assert_eq!(resolver.resolve("Old Tam", &[]), first);
    }

    #[test]
    fn a_colliding_slug_gets_a_suffix() {
        let mut resolver = Resolver::default();
        let first = resolver.resolve("J. Doe", &[]);
        let second = resolver.resolve("J Doe", &[]);
        assert_ne!(first, second);
        assert_eq!(first, "entity:j-doe");
        assert_eq!(second, "entity:j-doe-2");
    }

    #[test]
    fn merging_rewrites_every_name_of_the_absorbed_entity() {
        let mut resolver = Resolver::default();
        let first = resolver.resolve("Mira Voss", &["Captain Voss".to_owned()]);
        let second = resolver.resolve("M. Voss", &[]);
        assert_ne!(first, second);
        resolver.merge("M. Voss", &first);
        assert_eq!(resolver.id_of("M. Voss").cloned(), Some(first.clone()));
        assert_eq!(resolver.id_of("Captain Voss").cloned(), Some(first));
    }

    #[test]
    fn a_name_inside_a_longer_name_merges() {
        let mut resolver = Resolver::default();
        let full = resolver.resolve("Mira Voss", &[]);
        assert_eq!(resolver.resolve("Mira", &[]), full);
        assert_eq!(resolver.resolve("Old Tam", &[]), "entity:old-tam");
        assert_eq!(resolver.resolve("Tam", &[]), "entity:old-tam");
    }

    #[test]
    fn an_ambiguous_subset_is_not_merged() {
        let mut resolver = Resolver::default();
        let first = resolver.resolve("Mira Voss", &[]);
        let second = resolver.resolve("Mira Holt", &[]);
        assert_ne!(first, second);
        let third = resolver.resolve("Mira", &[]);
        assert_ne!(third, first, "two candidates leave the name unresolved");
        assert_ne!(third, second);
    }

    #[test]
    fn function_words_do_not_create_a_subset() {
        let mut resolver = Resolver::default();
        let keeper = resolver.resolve("the harbour master", &[]);
        assert_ne!(resolver.resolve("the light", &[]), keeper);
    }

    #[test]
    fn an_alias_merges_a_later_mention() {
        let mut resolver = Resolver::default();
        let first = resolver.resolve("Tom", &["the keeper".to_owned()]);
        assert_eq!(resolver.resolve("the keeper", &[]), first);
        assert_eq!(resolver.resolve("The Keeper", &[]), first);
    }

    #[test]
    fn slugs_are_readable_and_bounded() {
        assert_eq!(slug("  Old   Tam "), "old-tam");
        assert_eq!(slug("Corrow Point"), "corrow-point");
        assert_eq!(slug("!!!"), "unnamed");
        assert!(slug(&"a".repeat(100)).len() <= 48);
    }
}
