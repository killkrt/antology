//! Variable population without CPU bookkeeping of ant state (T7).
//!
//! The ant array has a fixed number of slots (the device-class cap). The CPU
//! owns one control word per slot, an authored value like any other edit
//! (T1): which colony the slot belongs to, whether it is alive, and a
//! generation counter. The control array is uploaded on edit (GPU: one
//! `u32` storage buffer; only the dirty range needs uploading).
//!
//! Every step, each slot compares its control word with the word its ant was
//! spawned with (`Ant::slot_word`): if they differ, the slot respawns (alive
//! bit set: a fresh ant of that colony appears at the nest) or dies (alive
//! bit clear). One thread per slot, no readback, no compaction.
//!
//! Changing a colony's population allocates the lowest free slots (growing)
//! or frees the colony's highest slots (shrinking); either way only the
//! touched slots get a new control word.

use crate::MAX_COLONIES;

/// Control word layout: bits 0..2 colony, bit 2 alive, bits 3..32 generation.
pub const CONTROL_COLONY_MASK: u32 = 0b11;
pub const CONTROL_ALIVE: u32 = 0b100;
pub const CONTROL_GEN_SHIFT: u32 = 3;
/// Control word of an empty slot (also the initial `Ant::slot_word`).
pub const CONTROL_DEAD: u32 = 0;

const _: () = assert!(MAX_COLONIES <= (CONTROL_COLONY_MASK as usize + 1));

#[inline]
pub fn control_alive(word: u32) -> bool {
    word & CONTROL_ALIVE != 0
}

#[inline]
pub fn control_colony(word: u32) -> usize {
    (word & CONTROL_COLONY_MASK) as usize
}

#[derive(Clone, Debug)]
pub struct Population {
    control: Vec<u32>,
    /// Slots owned by each colony, ascending.
    owned: [Vec<u32>; MAX_COLONIES],
    /// Free slots, descending (the lowest is at the end).
    free: Vec<u32>,
    generation: u32,
    /// Slot range whose control words changed since the last `take_dirty`.
    dirty: Option<(usize, usize)>,
    /// Ants spawned per colony since the last `take_spawned` (spawn radius).
    spawned: [u32; MAX_COLONIES],
}

impl Population {
    pub fn new(capacity: usize) -> Self {
        Self {
            control: vec![CONTROL_DEAD; capacity],
            owned: Default::default(),
            free: (0..capacity as u32).rev().collect(),
            generation: 0,
            dirty: None,
            spawned: [0; MAX_COLONIES],
        }
    }

    pub fn capacity(&self) -> usize {
        self.control.len()
    }

    pub fn control(&self) -> &[u32] {
        &self.control
    }

    pub fn population(&self, colony: usize) -> u32 {
        self.owned[colony].len() as u32
    }

    pub fn total(&self) -> u32 {
        self.owned.iter().map(|o| o.len() as u32).sum()
    }

    /// Set a colony's population. Growing is limited by the free slots;
    /// returns the population actually set.
    pub fn set(&mut self, colony: usize, target: u32) -> u32 {
        assert!(colony < MAX_COLONIES);
        let current = self.owned[colony].len() as u32;
        if target > current {
            self.generation = self.generation.wrapping_add(1);
            let add = (target - current).min(self.free.len() as u32);
            for _ in 0..add {
                let slot = self.free.pop().expect("free slot");
                let word = (self.generation << CONTROL_GEN_SHIFT) | CONTROL_ALIVE | colony as u32;
                self.write(slot as usize, word);
                self.owned[colony].push(slot);
            }
            self.owned[colony].sort_unstable();
            self.spawned[colony] += add;
        } else if target < current {
            for _ in target..current {
                let slot = self.owned[colony].pop().expect("owned slot");
                self.write(slot as usize, CONTROL_DEAD);
                self.free.push(slot);
            }
            self.free.sort_unstable_by(|a, b| b.cmp(a));
        }
        self.owned[colony].len() as u32
    }

    fn write(&mut self, slot: usize, word: u32) {
        self.control[slot] = word;
        self.dirty = Some(match self.dirty {
            None => (slot, slot + 1),
            Some((a, b)) => (a.min(slot), b.max(slot + 1)),
        });
    }

    /// Slot range to upload since the last call (GPU path).
    pub fn take_dirty(&mut self) -> Option<(usize, usize)> {
        self.dirty.take()
    }

    /// Ants spawned per colony since the last call.
    pub fn take_spawned(&mut self) -> [u32; MAX_COLONIES] {
        std::mem::take(&mut self.spawned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grow_shrink_and_reuse() {
        let mut p = Population::new(100);
        assert_eq!(p.set(0, 30), 30);
        assert_eq!(p.set(1, 50), 50);
        assert_eq!(p.take_dirty(), Some((0, 80)));
        assert_eq!(p.set(2, 40), 20, "only 20 free slots left");
        assert_eq!(p.total(), 100);
        assert_eq!(p.take_dirty(), Some((80, 100)));
        assert_eq!(p.set(0, 10), 10);
        // Colony 0 kept its lowest slots, freed 10..30.
        assert!(p.control()[..10].iter().all(|&w| control_alive(w) && control_colony(w) == 0));
        assert!(p.control()[10..30].iter().all(|&w| w == CONTROL_DEAD));
        assert_eq!(p.take_dirty(), Some((10, 30)));
        // Growing colony 3 reuses the lowest free slots, with a new generation.
        let before = p.control()[..10].to_vec();
        assert_eq!(p.set(3, 5), 5);
        assert!(p.control()[10..15].iter().all(|&w| control_alive(w) && control_colony(w) == 3));
        assert_eq!(&p.control()[..10], &before[..]);
        assert_eq!(p.population(3), 5);
        assert_eq!(p.take_spawned(), [30, 50, 20, 5]);
        assert_eq!(p.take_spawned(), [0; 4]);
    }

    #[test]
    fn regrow_changes_the_word() {
        let mut p = Population::new(4);
        p.set(0, 1);
        let w1 = p.control()[0];
        p.set(0, 0);
        p.set(0, 1);
        assert_ne!(p.control()[0], w1, "a respawned slot must get a new word");
    }
}
