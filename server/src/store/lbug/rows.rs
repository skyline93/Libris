//! Reading result rows and writing parameters.

use lbug::{LogicalType, Value};

use crate::error::{AppError, Result};
use crate::store::model::{Edge, Entity, EntityKind, EntityRef, Mention, Predicate};

/// A string parameter.
pub(super) fn text(value: impl Into<String>) -> Value {
    Value::String(value.into())
}

/// A list-of-strings parameter.
pub(super) fn texts(values: Vec<String>) -> Value {
    Value::List(
        LogicalType::String,
        values.into_iter().map(Value::String).collect(),
    )
}

/// One row of a result, addressed by column position.
pub(super) struct Row<'a>(pub &'a [Value]);

impl Row<'_> {
    fn text(&self, at: usize) -> Result<String> {
        self.optional(at)
            .ok_or_else(|| AppError::internal("graph_row", format!("column {at} is not a string")))
    }

    fn optional(&self, at: usize) -> Option<String> {
        match self.0.get(at) {
            Some(Value::String(value)) => Some(value.clone()),
            _ => None,
        }
    }

    fn number(&self, at: usize) -> Result<i64> {
        match self.0.get(at) {
            Some(Value::Int64(value)) => Ok(*value),
            other => Err(AppError::internal(
                "graph_row",
                format!("column {at} is not an integer: {other:?}"),
            )),
        }
    }

    // The column was written from an `f32`, so the narrowing is exact.
    #[allow(clippy::cast_possible_truncation)]
    fn real(&self, at: usize) -> Result<f32> {
        match self.0.get(at) {
            Some(Value::Double(value)) => Ok(*value as f32),
            other => Err(AppError::internal(
                "graph_row",
                format!("column {at} is not a number: {other:?}"),
            )),
        }
    }

    fn texts(&self, at: usize) -> Result<Vec<String>> {
        match self.0.get(at) {
            Some(Value::List(_, items)) => items
                .iter()
                .map(|item| match item {
                    Value::String(value) => Ok(value.clone()),
                    other => Err(AppError::internal(
                        "graph_row",
                        format!("column {at} holds {other:?}"),
                    )),
                })
                .collect(),
            other => Err(AppError::internal(
                "graph_row",
                format!("column {at} is not a list: {other:?}"),
            )),
        }
    }

    /// Identity of a relation inside its table, for dropping repeats.
    pub(super) fn relation(&self, at: usize) -> Result<(u64, u64)> {
        match self.0.get(at) {
            Some(Value::InternalID(id)) => Ok((id.table_id, id.offset)),
            other => Err(AppError::internal(
                "graph_row",
                format!("column {at} is not a relation: {other:?}"),
            )),
        }
    }
}

/// The relation a row of an edge statement describes.
///
/// The columns are, in order: `from_id`, `to_id`, `rid`, `predicate`, `raw`,
/// `passage_id`, `section_index`, `quote`, `confidence`.
pub(super) fn edge(row: &Row<'_>) -> Result<Edge> {
    Ok(Edge {
        from: row.text(0)?,
        to: row.text(1)?,
        predicate: Predicate::parse(&row.text(3)?),
        raw: row.text(4)?,
        passage_id: row.text(5)?,
        section_index: row.number(6)?,
        quote: row.text(7)?,
        confidence: row.real(8)?,
    })
}

/// The entity a row of an entity statement describes.
pub(super) fn entity(row: &Row<'_>) -> Result<Entity> {
    Ok(Entity {
        id: row.text(0)?,
        book_id: row.text(1)?,
        name: row.text(2)?,
        kind: EntityKind::parse(&row.text(3)?),
        aliases: row.texts(4)?,
        series_id: row.optional(5),
        canonical_id: row.optional(6),
    })
}

/// The entity reference a row of a name or listing statement describes.
pub(super) fn entity_ref(row: &Row<'_>) -> Result<EntityRef> {
    Ok(EntityRef {
        id: row.text(0)?,
        name: row.text(1)?,
        kind: EntityKind::parse(&row.text(2)?),
    })
}

/// The mention a row of the mention statement describes.
pub(super) fn mention(row: &Row<'_>) -> Result<Mention> {
    Ok(Mention {
        entity_id: row.text(0)?,
        passage_id: row.text(1)?,
        section_index: row.number(2)?,
        quote: row.text(3)?,
    })
}
