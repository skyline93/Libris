//! The vector engine on a brute-force scan.

use std::path::PathBuf;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use super::file;
use crate::error::Result;
use crate::store::model::{BookId, VectorHit, VectorKind, VectorRow};
use crate::store::scope::Scope;
use crate::store::vectors::Vectors;

/// What the snapshot file holds.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    model: String,
    #[serde(default)]
    rows: Vec<VectorRow>,
}

/// One book's vector snapshot, held in memory and stored as JSON.
pub struct MemoryVectors {
    book: BookId,
    path: PathBuf,
    data: RwLock<Stored>,
}

impl MemoryVectors {
    /// Open the snapshot stored at `path`, or an empty one.
    ///
    /// # Errors
    ///
    /// Returns an error when the file exists but cannot be read.
    pub fn open(book: BookId, path: PathBuf) -> Result<Self> {
        let data = file::read::<Stored>(&path)?.unwrap_or_default();
        Ok(Self {
            book,
            path,
            data: RwLock::new(data),
        })
    }
}

impl Vectors for MemoryVectors {
    fn write(&self, model: &str, rows: &[VectorRow]) -> Result<()> {
        let stored = Stored {
            model: model.to_owned(),
            rows: rows.to_vec(),
        };
        file::write(&self.path, &stored)?;
        *self.data.write().expect("vector lock") = stored;
        Ok(())
    }

    fn search(
        &self,
        query: &[f32],
        kind: VectorKind,
        scope: &Scope,
        k: usize,
    ) -> Result<Vec<VectorHit>> {
        if query.is_empty() || k == 0 {
            return Ok(Vec::new());
        }
        let norm = norm(query);
        if norm == 0.0 {
            return Ok(Vec::new());
        }
        let data = self.data.read().expect("vector lock");
        let mut hits = data
            .rows
            .iter()
            .filter(|row| row.kind == kind && scope.sees(&self.book, row.section_index))
            .filter(|row| row.vector.len() == query.len())
            .map(|row| VectorHit {
                id: row.id.clone(),
                kind: row.kind,
                book_id: row.book_id.clone(),
                section_index: row.section_index,
                score: cosine(query, norm, &row.vector),
                entity_ids: row.entity_ids.clone(),
            })
            .collect::<Vec<_>>();
        hits.sort_by(|left, right| {
            right
                .score
                .partial_cmp(&left.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| left.id.cmp(&right.id))
        });
        hits.truncate(k);
        Ok(hits)
    }

    fn model(&self) -> Result<String> {
        Ok(self.data.read().expect("vector lock").model.clone())
    }

    fn counts(&self) -> Result<(usize, usize)> {
        let data = self.data.read().expect("vector lock");
        let passages = data
            .rows
            .iter()
            .filter(|row| row.kind == VectorKind::Passage)
            .count();
        let entities = data.rows.len() - passages;
        Ok((passages, entities))
    }
}

fn norm(vector: &[f32]) -> f32 {
    vector.iter().map(|value| value * value).sum::<f32>().sqrt()
}

fn cosine(query: &[f32], query_norm: f32, vector: &[f32]) -> f32 {
    let vector_norm = norm(vector);
    if vector_norm == 0.0 {
        return 0.0;
    }
    query
        .iter()
        .zip(vector)
        .map(|(left, right)| left * right)
        .sum::<f32>()
        / (query_norm * vector_norm)
}
