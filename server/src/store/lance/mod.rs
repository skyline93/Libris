//! The vector engine on `LanceDB`, an embedded columnar store.
//!
//! A snapshot is one `LanceDB` directory. Its rows live in one table per vector
//! width (`w768`, ...), so a search only ever sees rows as wide as its query,
//! and in a `meta` table that records the model they were built with. The
//! kind of row and the reader's position are filtered inside the search, not
//! by the caller.

mod worker;

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::TryStreamExt;
use lancedb::arrow::arrow_array::builder::{ListBuilder, StringBuilder};
use lancedb::arrow::arrow_array::types::Float32Type;
use lancedb::arrow::arrow_array::{
    Array, FixedSizeListArray, Float32Array, Int64Array, ListArray, RecordBatch, StringArray,
};
use lancedb::arrow::arrow_schema::{DataType, Field, Schema};
use lancedb::query::{ExecutableQuery, QueryBase};
use lancedb::{Connection, DistanceType, Table};

use super::model::{BookId, VectorHit, VectorKind, VectorRow};
use super::scope::Scope;
use super::vectors::Vectors;
use crate::error::{AppError, Result};

/// Table holding the model the rows were built with.
const META: &str = "meta";
/// Prefix of the tables holding rows of one width.
const WIDTH_PREFIX: &str = "w";
/// Rows the first search asks for beyond `k`. Rows as near as the k-th are
/// ordered by id, as the memory engine orders them, so the search has to hold
/// every row tied at the edge of its result; it widens the window until it
/// does.
const TIE_MARGIN: usize = 64;

/// One book's vector snapshot in a `LanceDB` directory.
pub struct LanceVectors {
    book: BookId,
    path: PathBuf,
}

impl LanceVectors {
    /// Open the snapshot stored at `path`. The directory is read on first use.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be opened.
    pub fn open(book: BookId, path: &Path) -> Result<Self> {
        Ok(Self {
            book,
            path: path.to_path_buf(),
        })
    }

    /// Close the handle this process holds on a snapshot that is about to be
    /// deleted.
    pub fn release(path: &Path) {
        if !worker::started() {
            return;
        }
        let path = path.to_path_buf();
        let _ = worker::call(move |state| {
            state.forget(&path);
            Ok(())
        });
    }
}

impl Vectors for LanceVectors {
    fn write(&self, model: &str, rows: &[VectorRow]) -> Result<()> {
        let path = self.path.clone();
        let model = model.to_owned();
        let rows = rows.to_vec();
        worker::call(move |state| {
            let connection = state.connection(&path)?;
            // Everything is prepared before the first table is dropped, so a
            // batch that cannot be built leaves the snapshot as it was.
            let tables = groups(&rows)?
                .into_iter()
                .map(|(width, group)| Ok((table_name(width), batch(&group, width)?)))
                .collect::<Result<Vec<_>>>()?;
            state.block_on(async move {
                for name in connection.table_names().execute().await.or_fail()? {
                    connection.drop_table(&name, &[]).await.or_fail()?;
                }
                connection
                    .create_table(META, meta(&model))
                    .execute()
                    .await
                    .or_fail()?;
                for (name, batch) in tables {
                    connection
                        .create_table(name, batch)
                        .execute()
                        .await
                        .or_fail()?;
                }
                Ok(())
            })
        })
    }

    fn search(
        &self,
        query: &[f32],
        kind: VectorKind,
        scope: &Scope,
        k: usize,
    ) -> Result<Vec<VectorHit>> {
        if query.is_empty() || k == 0 || !scope.books().contains(&self.book) {
            return Ok(Vec::new());
        }
        if query.iter().all(|value| *value == 0.0) {
            return Ok(Vec::new());
        }
        let path = self.path.clone();
        let query = query.to_vec();
        let mut filter = format!("kind = '{}'", kind.as_str());
        if let Some(cap) = scope.cap(&self.book) {
            let _ = write!(filter, " AND section_index <= {cap}");
        }
        let mut hits = worker::call(move |state| {
            let connection = state.connection(&path)?;
            state.block_on(async move {
                let Some(table) = open(&connection, &table_name(query.len())).await? else {
                    return Ok(Vec::new());
                };
                let total = table.count_rows(Some(filter.clone())).await.or_fail()?;
                let mut window = k.saturating_add(TIE_MARGIN).min(total);
                loop {
                    let mut hits = nearest(&table, query.clone(), &filter, window).await?;
                    sort_hits(&mut hits);
                    // Every row at least as near as the k-th is in hand once
                    // the window ends on a row that is farther than it.
                    let kth = hits.get(k - 1).map(|hit| hit.score);
                    let last = hits.last().map(|hit| hit.score);
                    if window >= total || last.is_none() || last < kth {
                        return Ok(hits);
                    }
                    window = window.saturating_mul(2).min(total);
                }
            })
        })?;
        hits.truncate(k);
        Ok(hits)
    }

    fn model(&self) -> Result<String> {
        let path = self.path.clone();
        worker::call(move |state| {
            let connection = state.connection(&path)?;
            state.block_on(async move {
                let Some(table) = open(&connection, META).await? else {
                    return Ok(String::new());
                };
                let batches: Vec<RecordBatch> = table
                    .query()
                    .limit(1)
                    .execute()
                    .await
                    .or_fail()?
                    .try_collect()
                    .await
                    .or_fail()?;
                let model = batches
                    .first()
                    .and_then(|batch| batch.column_by_name("model"))
                    .and_then(|column| column.as_any().downcast_ref::<StringArray>())
                    .and_then(|values| values.iter().next())
                    .flatten()
                    .unwrap_or_default();
                Ok(model.to_owned())
            })
        })
    }

    fn counts(&self) -> Result<(usize, usize)> {
        let path = self.path.clone();
        worker::call(move |state| {
            let connection = state.connection(&path)?;
            state.block_on(async move {
                let mut passages = 0;
                let mut entities = 0;
                for name in connection.table_names().execute().await.or_fail()? {
                    if !name.starts_with(WIDTH_PREFIX) {
                        continue;
                    }
                    let table = connection.open_table(&name).execute().await.or_fail()?;
                    for kind in VectorKind::ALL {
                        let rows = table
                            .count_rows(Some(format!("kind = '{}'", kind.as_str())))
                            .await
                            .or_fail()?;
                        match kind {
                            VectorKind::Passage => passages += rows,
                            VectorKind::Entity => entities += rows,
                        }
                    }
                }
                Ok((passages, entities))
            })
        })
    }
}

/// The `limit` nearest rows of a table that match a filter, nearest first.
async fn nearest(
    table: &Table,
    query: Vec<f32>,
    filter: &str,
    limit: usize,
) -> Result<Vec<VectorHit>> {
    let stream = table
        .vector_search(query)
        .or_fail()?
        .distance_type(DistanceType::Cosine)
        .only_if(filter)
        .limit(limit)
        .execute()
        .await
        .or_fail()?;
    let batches: Vec<RecordBatch> = stream.try_collect().await.or_fail()?;
    let mut hits = Vec::new();
    for batch in &batches {
        hits.extend(hits_of(batch)?);
    }
    Ok(hits)
}

/// Nearest first, and rows that are equally near in id order.
fn sort_hits(hits: &mut [VectorHit]) {
    hits.sort_by(|left, right| {
        right
            .score
            .partial_cmp(&left.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| left.id.cmp(&right.id))
    });
}

/// A `LanceDB` failure as an application error.
trait OrFail<T> {
    fn or_fail(self) -> Result<T>;
}

impl<T> OrFail<T> for lancedb::Result<T> {
    fn or_fail(self) -> Result<T> {
        self.map_err(|error| AppError::internal("vectors", error.to_string()))
    }
}

fn table_name(width: usize) -> String {
    format!("{WIDTH_PREFIX}{width}")
}

/// Open a table, or `None` when the snapshot has no such table.
async fn open(connection: &Connection, name: &str) -> Result<Option<Table>> {
    let names = connection.table_names().execute().await.or_fail()?;
    if !names.iter().any(|known| known == name) {
        return Ok(None);
    }
    connection
        .open_table(name)
        .execute()
        .await
        .map(Some)
        .or_fail()
}

/// The rows grouped by vector width. A row without a vector cannot be
/// searched and has nothing to store it in.
fn groups(rows: &[VectorRow]) -> Result<Vec<(usize, Vec<&VectorRow>)>> {
    let mut by_width: BTreeMap<usize, Vec<&VectorRow>> = BTreeMap::new();
    for row in rows {
        if row.vector.is_empty() {
            return Err(AppError::conflict(
                "vectors_empty",
                format!("row {} has no vector", row.id),
            ));
        }
        by_width.entry(row.vector.len()).or_default().push(row);
    }
    Ok(by_width.into_iter().collect())
}

fn schema(width: i32) -> Arc<Schema> {
    Arc::new(Schema::new(vec![
        Field::new("id", DataType::Utf8, false),
        Field::new("kind", DataType::Utf8, false),
        Field::new("book_id", DataType::Utf8, false),
        Field::new("section_index", DataType::Int64, false),
        Field::new("seq", DataType::Int64, false),
        Field::new(
            "entity_ids",
            DataType::List(Arc::new(Field::new("item", DataType::Utf8, true))),
            false,
        ),
        Field::new(
            "vector",
            DataType::FixedSizeList(Arc::new(Field::new("item", DataType::Float32, true)), width),
            false,
        ),
    ]))
}

/// The rows of one width as one Arrow batch.
fn batch(rows: &[&VectorRow], width: usize) -> Result<RecordBatch> {
    let width = i32::try_from(width)
        .map_err(|_| AppError::internal("vectors_width", "the vector is too wide"))?;
    let mut entity_ids = ListBuilder::new(StringBuilder::new());
    for row in rows {
        for id in &row.entity_ids {
            entity_ids.values().append_value(id);
        }
        entity_ids.append(true);
    }
    let vectors = FixedSizeListArray::from_iter_primitive::<Float32Type, _, _>(
        rows.iter().map(|row| {
            Some(
                row.vector
                    .iter()
                    .map(|value| Some(*value))
                    .collect::<Vec<_>>(),
            )
        }),
        width,
    );
    RecordBatch::try_new(
        schema(width),
        vec![
            Arc::new(StringArray::from_iter_values(
                rows.iter().map(|row| row.id.as_str()),
            )),
            Arc::new(StringArray::from_iter_values(
                rows.iter().map(|row| row.kind.as_str()),
            )),
            Arc::new(StringArray::from_iter_values(
                rows.iter().map(|row| row.book_id.as_str()),
            )),
            Arc::new(Int64Array::from_iter_values(
                rows.iter().map(|row| row.section_index),
            )),
            Arc::new(Int64Array::from_iter_values(rows.iter().map(|row| row.seq))),
            Arc::new(entity_ids.finish()),
            Arc::new(vectors),
        ],
    )
    .map_err(|error| AppError::internal("vectors_write", error.to_string()))
}

/// The one row of the `meta` table.
fn meta(model: &str) -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![Field::new(
        "model",
        DataType::Utf8,
        false,
    )]));
    RecordBatch::try_new(schema, vec![Arc::new(StringArray::from(vec![model]))])
        .expect("a one-column batch of one row")
}

/// The hits one batch of a search holds.
fn hits_of(batch: &RecordBatch) -> Result<Vec<VectorHit>> {
    let text = |name: &str| {
        batch
            .column_by_name(name)
            .and_then(|column| column.as_any().downcast_ref::<StringArray>())
            .ok_or_else(|| AppError::internal("vectors_row", format!("{name} is not text")))
    };
    let number = |name: &str| {
        batch
            .column_by_name(name)
            .and_then(|column| column.as_any().downcast_ref::<Int64Array>())
            .ok_or_else(|| AppError::internal("vectors_row", format!("{name} is not an integer")))
    };
    let ids = text("id")?;
    let kinds = text("kind")?;
    let books = text("book_id")?;
    let sections = number("section_index")?;
    let entities = batch
        .column_by_name("entity_ids")
        .and_then(|column| column.as_any().downcast_ref::<ListArray>())
        .ok_or_else(|| AppError::internal("vectors_row", "entity_ids is not a list"))?;
    let distances = batch
        .column_by_name("_distance")
        .and_then(|column| column.as_any().downcast_ref::<Float32Array>())
        .ok_or_else(|| AppError::internal("vectors_row", "_distance is not a distance"))?;
    let mut hits = Vec::with_capacity(batch.num_rows());
    for row in 0..batch.num_rows() {
        let named = entities.value(row);
        let named = named
            .as_any()
            .downcast_ref::<StringArray>()
            .ok_or_else(|| AppError::internal("vectors_row", "entity_ids does not hold text"))?;
        let distance = distances.value(row);
        hits.push(VectorHit {
            id: ids.value(row).to_owned(),
            kind: VectorKind::parse(kinds.value(row)),
            book_id: books.value(row).to_owned(),
            section_index: sections.value(row),
            // A zero vector has no direction; the memory engine scores it 0.
            score: if distance.is_nan() {
                0.0
            } else {
                1.0 - distance
            },
            entity_ids: (0..named.len())
                .map(|at| named.value(at).to_owned())
                .collect(),
        });
    }
    Ok(hits)
}
