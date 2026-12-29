//! Typed, type-erased column storage for archetypes.

use std::any::Any;
use std::fmt;

use crate::{ArchetypeId, Component, ComponentTypeId, EntityId, type_to_component_id};

/// A column of components of a single type, erased behind a trait object so
/// that an archetype can hold columns of different types.
pub(crate) trait Column: Send + Sync {
    /// Only used by checks that release builds leave out.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    fn len(&self) -> usize;
    /// Remove and drop the value at `row`, moving the last value into its place.
    fn swap_remove(&mut self, row: usize);
    /// Remove the value at `row` (as `swap_remove`) and push it onto `dst`,
    /// which must be a column of the same type.
    fn swap_remove_into(&mut self, row: usize, dst: &mut dyn Column);
    /// An empty column of the same type.
    fn new_empty(&self) -> Box<dyn Column>;
    fn clone_box(&self) -> Box<dyn Column>;
    fn get_any(&self, row: usize) -> Option<&dyn Any>;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

pub(crate) struct TypedColumn<T>(pub(crate) Vec<T>);

impl<T: Component> Column for TypedColumn<T> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn swap_remove(&mut self, row: usize) {
        self.0.swap_remove(row);
    }

    fn swap_remove_into(&mut self, row: usize, dst: &mut dyn Column) {
        let value = self.0.swap_remove(row);
        dst.as_any_mut()
            .downcast_mut::<TypedColumn<T>>()
            .expect("archetype column type mismatch")
            .0
            .push(value);
    }

    fn new_empty(&self) -> Box<dyn Column> {
        Box::new(TypedColumn::<T>(Vec::new()))
    }

    fn clone_box(&self) -> Box<dyn Column> {
        Box::new(TypedColumn(self.0.clone()))
    }

    fn get_any(&self, row: usize) -> Option<&dyn Any> {
        self.0.get(row).map(|v| v as &dyn Any)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// All entities that have exactly the same set of component types.
///
/// Invariants: `component_types` is sorted and deduplicated; `columns[i]`
/// stores components of `component_types[i]`; every column has exactly
/// `entities.len()` values, and row `r` of every column belongs to
/// `entities[r]`.
pub struct Archetype {
    pub(crate) id: ArchetypeId,
    pub(crate) component_types: Vec<ComponentTypeId>,
    pub(crate) entities: Vec<EntityId>,
    pub(crate) columns: Vec<Box<dyn Column>>,
}

impl Clone for Archetype {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            component_types: self.component_types.clone(),
            entities: self.entities.clone(),
            columns: self.columns.iter().map(|c| c.clone_box()).collect(),
        }
    }
}

impl fmt::Debug for Archetype {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Archetype")
            .field("id", &self.id)
            .field("component_types", &self.component_types)
            .field("entities", &self.entities)
            .finish_non_exhaustive()
    }
}

impl Archetype {
    pub fn id(&self) -> ArchetypeId {
        self.id
    }

    /// Sorted component type IDs stored in this archetype.
    pub fn component_types(&self) -> &[ComponentTypeId] {
        &self.component_types
    }

    pub fn entities(&self) -> &[EntityId] {
        &self.entities
    }

    pub fn entity_count(&self) -> u32 {
        self.entities.len() as u32
    }

    pub fn has_component(&self, type_id: ComponentTypeId) -> bool {
        self.column_index(type_id).is_some()
    }

    /// Type-erased access to one component, e.g. for checksums.
    pub fn component_any(&self, type_id: ComponentTypeId, row: usize) -> Option<&dyn Any> {
        self.columns[self.column_index(type_id)?].get_any(row)
    }

    pub(crate) fn column_index(&self, type_id: ComponentTypeId) -> Option<usize> {
        self.component_types.binary_search(&type_id).ok()
    }

    pub(crate) fn column<T: Component>(&self) -> Option<&[T]> {
        let idx = self.column_index(type_to_component_id::<T>())?;
        self.columns[idx]
            .as_any()
            .downcast_ref::<TypedColumn<T>>()
            .map(|c| c.0.as_slice())
    }

    pub(crate) fn column_mut<T: Component>(&mut self) -> Option<&mut Vec<T>> {
        let idx = self.column_index(type_to_component_id::<T>())?;
        self.columns[idx]
            .as_any_mut()
            .downcast_mut::<TypedColumn<T>>()
            .map(|c| &mut c.0)
    }

    #[cfg(debug_assertions)]
    pub(crate) fn assert_consistent(&self) {
        debug_assert_eq!(self.component_types.len(), self.columns.len());
        for col in &self.columns {
            debug_assert_eq!(col.len(), self.entities.len());
        }
    }
}

/// Iterator over `(entity, &component)` for every entity that has `T`.
pub struct QueryIter<'a, T> {
    archetypes: std::slice::Iter<'a, Archetype>,
    current: Option<std::iter::Zip<std::slice::Iter<'a, EntityId>, std::slice::Iter<'a, T>>>,
}

impl<'a, T> QueryIter<'a, T> {
    pub(crate) fn new(archetypes: &'a [Archetype]) -> Self {
        Self {
            archetypes: archetypes.iter(),
            current: None,
        }
    }
}

impl<'a, T: Component> Iterator for QueryIter<'a, T> {
    type Item = (EntityId, &'a T);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(iter) = &mut self.current
                && let Some((&entity, component)) = iter.next()
            {
                return Some((entity, component));
            }
            let arch = self.archetypes.next()?;
            self.current = arch
                .column::<T>()
                .map(|col| arch.entities.iter().zip(col.iter()));
        }
    }
}
