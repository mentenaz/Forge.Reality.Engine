// SPDX-License-Identifier: GPL-3.0-or-later
//! Stable object identifiers and the arena that hands them out.
//!
//! A list index is a poor name for an object: remove one entry and every
//! later index shifts. An [`ObjectId`] is a slot number plus a *generation*.
//! Removing an object bumps its slot's generation, so an old id that pointed
//! at the removed object stops matching, even after the slot is reused for a
//! different object. Selection, parent links and undo history can therefore
//! hold ids safely: a stale id simply finds nothing.
//!
//! ```
//! use forge_reality_engine::ObjectArena;
//!
//! let mut objects = ObjectArena::new();
//! let cube = objects.insert("cube").unwrap();
//! objects.remove(cube);
//! let pyramid = objects.insert("pyramid").unwrap(); // reuses the slot
//! assert_eq!(objects.get(cube), None); // the stale id finds nothing
//! assert_eq!(objects.get(pyramid), Some(&"pyramid"));
//! ```

use std::fmt;
use std::num::NonZeroU32;

/// A stable name for one object in an [`ObjectArena`].
///
/// Ids are cheap to copy and compare, can key hash maps, and `Option<ObjectId>`
/// is the same size as `ObjectId`. An id is only ever created by an arena (or
/// by [`ObjectId::from_bits`], which a stale or forged value cannot misuse:
/// lookups validate it).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId {
    index: u32,
    generation: NonZeroU32,
}

impl ObjectId {
    /// The slot number. Only meaningful together with the generation; do not
    /// use it as a stable name by itself.
    pub fn index(self) -> u32 {
        self.index
    }

    /// How many times the slot has been reused (starts at 1).
    pub fn generation(self) -> u32 {
        self.generation.get()
    }

    /// The id as one number, for saving or sending. Round-trips through
    /// [`ObjectId::from_bits`].
    pub fn to_bits(self) -> u64 {
        (u64::from(self.generation.get()) << 32) | u64::from(self.index)
    }

    /// The id for a number made by [`ObjectId::to_bits`]. `None` when the
    /// generation part is zero, which no arena ever hands out. A number that
    /// was never an id of a given arena is harmless: that arena's lookups
    /// return `None` for it.
    pub fn from_bits(bits: u64) -> Option<Self> {
        let generation = NonZeroU32::new(u32::try_from(bits >> 32).ok()?)?;
        let index = u32::try_from(bits & u64::from(u32::MAX)).ok()?;
        Some(Self { index, generation })
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "ObjectId({}v{})", self.index, self.generation)
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "#{}v{}", self.index, self.generation)
    }
}

/// The arena has run out of slot numbers (more than `u32::MAX` objects).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArenaFull;

impl fmt::Display for ArenaFull {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the object arena is full")
    }
}

impl std::error::Error for ArenaFull {}

#[derive(Clone, Debug)]
struct Slot<T> {
    /// The generation of the object in this slot, or of the next one to be
    /// stored here while it is empty. Never zero.
    generation: u32,
    value: Option<T>,
}

/// Stores objects and names them with [`ObjectId`]s.
///
/// Lookup, insert and remove are O(1). Iteration is in slot order, which is
/// deterministic for a given sequence of operations. Freed slots are reused
/// last-freed first.
#[derive(Clone, Debug)]
pub struct ObjectArena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    len: usize,
}

impl<T> Default for ObjectArena<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ObjectArena<T> {
    /// An empty arena.
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            len: 0,
        }
    }

    /// An empty arena with room for `capacity` values before it has to grow.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            free: Vec::new(),
            len: 0,
        }
    }

    /// Number of objects stored.
    pub fn len(&self) -> usize {
        self.len
    }

    /// `true` when the arena holds no values.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Stores `value` and returns its id.
    pub fn insert(&mut self, value: T) -> Result<ObjectId, ArenaFull> {
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                let index = u32::try_from(self.slots.len()).map_err(|_| ArenaFull)?;
                if index == u32::MAX {
                    return Err(ArenaFull);
                }
                self.slots.push(Slot {
                    generation: 1,
                    value: None,
                });
                index
            }
        };
        let slot = &mut self.slots[index as usize];
        slot.value = Some(value);
        self.len += 1;
        Ok(ObjectId {
            index,
            generation: NonZeroU32::new(slot.generation).unwrap_or(NonZeroU32::MIN),
        })
    }

    /// Removes the object and returns it, or `None` if `id` is stale or was
    /// never an id of this arena. Every id that named the object stops
    /// matching.
    pub fn remove(&mut self, id: ObjectId) -> Option<T> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation.get() {
            return None;
        }
        let value = slot.value.take()?;
        self.len -= 1;
        // A slot whose generation would overflow is retired for good, so an
        // old id can never match a new occupant.
        if slot.generation < u32::MAX {
            slot.generation += 1;
            self.free.push(id.index);
        }
        Some(value)
    }

    /// The value named by `id`, or `None` if it has been removed.
    pub fn get(&self, id: ObjectId) -> Option<&T> {
        let slot = self.slots.get(id.index as usize)?;
        if slot.generation == id.generation.get() {
            slot.value.as_ref()
        } else {
            None
        }
    }

    /// Like [`ObjectArena::get`], for changing the value.
    pub fn get_mut(&mut self, id: ObjectId) -> Option<&mut T> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation == id.generation.get() {
            slot.value.as_mut()
        } else {
            None
        }
    }

    /// `true` if `id` names an object that is stored now.
    pub fn contains(&self, id: ObjectId) -> bool {
        self.get(id).is_some()
    }

    /// Every object with its id, in slot order.
    pub fn iter(&self) -> impl Iterator<Item = (ObjectId, &T)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            let value = slot.value.as_ref()?;
            Some((id_for(index, slot.generation)?, value))
        })
    }

    /// Every object, mutably, with its id, in slot order.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (ObjectId, &mut T)> {
        self.slots
            .iter_mut()
            .enumerate()
            .filter_map(|(index, slot)| {
                let value = slot.value.as_mut()?;
                Some((id_for(index, slot.generation)?, value))
            })
    }

    /// The ids of every stored object, in slot order.
    pub fn ids(&self) -> impl Iterator<Item = ObjectId> {
        self.iter().map(|(id, _)| id)
    }

    /// Removes every object. All ids handed out before this stop matching.
    pub fn clear(&mut self) {
        self.free.clear();
        for (index, slot) in self.slots.iter_mut().enumerate().rev() {
            slot.value = None;
            if slot.generation < u32::MAX {
                slot.generation += 1;
                // Pushed highest first, so the lowest slot is reused first.
                if let Ok(index) = u32::try_from(index) {
                    self.free.push(index);
                }
            }
        }
        self.len = 0;
    }
}

fn id_for(index: usize, generation: u32) -> Option<ObjectId> {
    Some(ObjectId {
        index: u32::try_from(index).ok()?,
        generation: NonZeroU32::new(generation)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::mem::size_of;

    #[test]
    fn inserted_objects_are_found_by_their_id() {
        let mut arena = ObjectArena::new();
        let a = arena.insert("a").expect("room");
        let b = arena.insert("b").expect("room");
        assert_eq!(arena.len(), 2);
        assert_eq!(arena.get(a), Some(&"a"));
        assert_eq!(arena.get(b), Some(&"b"));
        assert_ne!(a, b);
        assert!(arena.contains(a) && arena.contains(b));
        assert!(ObjectArena::<i32>::new().is_empty());
    }

    #[test]
    fn a_removed_object_is_gone_and_cannot_be_removed_twice() {
        let mut arena = ObjectArena::new();
        let id = arena.insert(7).expect("room");
        assert_eq!(arena.remove(id), Some(7));
        assert_eq!(arena.get(id), None);
        assert!(!arena.contains(id));
        assert_eq!(arena.remove(id), None);
        assert_eq!(arena.len(), 0);
    }

    #[test]
    fn a_reused_slot_gets_a_new_generation_and_the_old_id_stays_stale() {
        let mut arena = ObjectArena::new();
        let old = arena.insert("first").expect("room");
        arena.remove(old);
        let new = arena.insert("second").expect("room");
        // The slot was reused...
        assert_eq!(new.index(), old.index());
        // ...but under a new generation, so the two ids differ.
        assert_eq!(new.generation(), old.generation() + 1);
        assert_ne!(new, old);
        assert_eq!(
            arena.get(old),
            None,
            "the stale id must not see the new object"
        );
        assert_eq!(arena.get_mut(old), None);
        assert_eq!(arena.remove(old), None, "and must not be able to remove it");
        assert_eq!(arena.get(new), Some(&"second"));
    }

    #[test]
    fn surviving_ids_are_unaffected_when_others_come_and_go() {
        let mut arena = ObjectArena::new();
        let ids: Vec<ObjectId> = (0..10).map(|n| arena.insert(n).expect("room")).collect();
        for id in ids.iter().step_by(2) {
            arena.remove(*id);
        }
        for n in 100..105 {
            arena.insert(n).expect("room");
        }
        // The odd-numbered objects kept their ids and values.
        for (n, id) in ids.iter().enumerate().skip(1).step_by(2) {
            assert_eq!(arena.get(*id), Some(&i32::try_from(n).expect("small")));
        }
    }

    #[test]
    fn iteration_is_in_slot_order_and_skips_empty_slots() {
        let mut arena = ObjectArena::new();
        let ids: Vec<ObjectId> = (0..5)
            .map(|n| arena.insert(n * 10).expect("room"))
            .collect();
        arena.remove(ids[1]);
        arena.remove(ids[3]);
        let seen: Vec<(u32, i32)> = arena
            .iter()
            .map(|(id, value)| (id.index(), *value))
            .collect();
        assert_eq!(seen, [(0, 0), (2, 20), (4, 40)]);
        assert_eq!(arena.ids().count(), 3);
        for (_, value) in arena.iter_mut() {
            *value += 1;
        }
        assert_eq!(arena.get(ids[2]), Some(&21));
    }

    #[test]
    fn freed_slots_are_reused_most_recently_freed_first() {
        let mut arena = ObjectArena::new();
        let ids: Vec<ObjectId> = (0..3).map(|n| arena.insert(n).expect("room")).collect();
        arena.remove(ids[0]);
        arena.remove(ids[2]);
        assert_eq!(arena.insert(9).expect("room").index(), 2);
        assert_eq!(arena.insert(9).expect("room").index(), 0);
        assert_eq!(
            arena.insert(9).expect("room").index(),
            3,
            "then a fresh slot"
        );
    }

    #[test]
    fn clear_invalidates_every_old_id() {
        let mut arena = ObjectArena::new();
        let old: Vec<ObjectId> = (0..4).map(|n| arena.insert(n).expect("room")).collect();
        arena.clear();
        assert!(arena.is_empty());
        assert!(old.iter().all(|id| !arena.contains(*id)));
        let fresh = arena.insert(1).expect("room");
        assert_eq!(fresh.index(), 0, "the lowest slot is reused first");
        assert!(old.iter().all(|id| *id != fresh));
        assert!(old.iter().all(|id| arena.get(*id).is_none()));
    }

    #[test]
    fn a_slot_whose_generation_would_overflow_is_retired() {
        let mut arena = ObjectArena::new();
        let first = arena.insert("x").expect("room");
        arena.remove(first);
        // Pretend slot 0 has been reused 4 billion times: its next occupant
        // carries the very last generation.
        arena.slots[0].generation = u32::MAX;
        let last = arena.insert("y").expect("room");
        assert_eq!((last.index(), last.generation()), (0, u32::MAX));
        assert_eq!(arena.remove(last), Some("y"));
        // The slot was not returned to the free list, so no new object can
        // ever carry a generation that an old id might also hold.
        let next = arena.insert("z").expect("room");
        assert_ne!(next.index(), 0, "a retired slot must not be reused");
        assert_eq!(arena.get(last), None);
        assert_eq!(arena.get(next), Some(&"z"));
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn ids_convert_to_bits_and_back_and_forged_ids_are_harmless() {
        let mut arena = ObjectArena::new();
        let id = arena.insert(1).expect("room");
        assert_eq!(ObjectId::from_bits(id.to_bits()), Some(id));
        assert_eq!(
            ObjectId::from_bits(5),
            None,
            "generation zero is never valid"
        );
        // An id from some other arena, or made up, simply finds nothing.
        let forged = ObjectId::from_bits((9_u64 << 32) | 123_456).expect("nonzero generation");
        assert_eq!(arena.get(forged), None);
        assert_eq!(arena.remove(forged), None);
        assert_eq!(arena.get(id), Some(&1));
    }

    #[test]
    fn ids_are_small_hashable_and_ordered() {
        assert_eq!(size_of::<Option<ObjectId>>(), size_of::<ObjectId>());
        assert_eq!(size_of::<ObjectId>(), 8);
        let mut arena = ObjectArena::new();
        let a = arena.insert('a').expect("room");
        let b = arena.insert('b').expect("room");
        let names: HashMap<ObjectId, char> = [(a, 'a'), (b, 'b')].into_iter().collect();
        assert_eq!(names[&b], 'b');
        assert!(a < b);
        assert_eq!(format!("{a}"), "#0v1");
        assert_eq!(format!("{a:?}"), "ObjectId(0v1)");
    }

    /// Random inserts, removes and lookups checked against a plain map.
    #[test]
    fn behaves_like_a_map_under_random_operations() {
        // A small deterministic generator (no extra dependency).
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move |bound: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % bound
        };
        let mut arena = ObjectArena::new();
        let mut model: HashMap<ObjectId, u64> = HashMap::new();
        let mut ever: Vec<ObjectId> = Vec::new();
        for step in 0..6000_u64 {
            match next(3) {
                0 => {
                    let id = arena.insert(step).expect("room");
                    assert!(
                        model.insert(id, step).is_none(),
                        "an id was handed out twice"
                    );
                    ever.push(id);
                }
                1 if !ever.is_empty() => {
                    let id = ever[next(ever.len() as u64) as usize];
                    assert_eq!(arena.remove(id), model.remove(&id));
                }
                _ if !ever.is_empty() => {
                    let id = ever[next(ever.len() as u64) as usize];
                    assert_eq!(arena.get(id), model.get(&id));
                }
                _ => {}
            }
            assert_eq!(arena.len(), model.len());
        }
        let stored: HashSet<ObjectId> = arena.ids().collect();
        let expected: HashSet<ObjectId> = model.keys().copied().collect();
        assert_eq!(stored, expected);
        // Every id ever handed out is unique.
        assert_eq!(ever.iter().collect::<HashSet<_>>().len(), ever.len());
    }
}
