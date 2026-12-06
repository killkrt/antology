//! The ant record. One `Ant` per slot; the slot array is sized for the
//! device-class cap (T7) and dead slots stay in place (`flags & ALIVE == 0`).

/// Bit in `Ant::flags`: the slot holds a live ant.
pub const FLAG_ALIVE: u32 = 1;
/// Bit in `Ant::flags`: the ant carries a food unit.
pub const FLAG_CARRYING: u32 = 2;
/// Bit in `Ant::flags`: the ant is inside its nest (underground): it is not
/// on the surface, so it takes no part in contacts, avoidance or deposits and
/// is not drawn. `pos` stays where it entered.
pub const FLAG_INSIDE: u32 = 4;
/// `Ant::flags >> COLONY_SHIFT & COLONY_MASK` = colony index.
pub const COLONY_SHIFT: u32 = 8;
pub const COLONY_MASK: u32 = 0xff;

/// GPU-visible ant record (M4 mirrors it as `struct Ant` in WGSL; keep the
/// layout in sync and assert the size). 40 bytes, ten 4-byte scalars, no
/// padding (WGSL: two `vec2<f32>` then six scalars, alignment 8).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ant {
    pub pos: [f32; 2],
    /// Actual velocity of the last step (world units / s): the displacement
    /// the solver allowed, divided by the step (`sim` module docs). A blocked
    /// ant has a velocity near zero whatever its heading.
    pub vel: [f32; 2],
    /// Desired walking direction (rad, [0, 2pi)); the actual motion (`vel`)
    /// can differ (inertia, avoidance, contacts).
    pub heading: f32,
    /// Gait phase (rad), advanced by the distance actually walked (render only).
    pub phase: f32,
    /// Seconds since the ant last reached a target (nest or food); scales the
    /// deposit intensity, which gives trails their gradient. While the ant is
    /// inside the nest: seconds since it entered.
    pub timer: f32,
    /// Blockage level (s): grows by the step while the ant moves slower than
    /// `sim::BLOCKED_SPEED` of its walking speed, falls while it moves
    /// (`sim::BLOCKED_DECAY`). Negative: the ant has given up and walks away
    /// for that many more seconds (`Params::give_up_after`).
    pub blocked: f32,
    /// `FLAG_ALIVE | FLAG_CARRYING | FLAG_INSIDE | colony << COLONY_SHIFT`.
    pub flags: u32,
    /// Slot control word this ant was spawned with (`population` module): a
    /// different control word means "respawn or die".
    pub slot_word: u32,
}

const _: () = assert!(std::mem::size_of::<Ant>() == 40);

impl Ant {
    #[inline]
    pub fn alive(&self) -> bool {
        self.flags & FLAG_ALIVE != 0
    }

    /// Alive and not inside the nest: the ant is on the ground (collides, is
    /// drawn).
    #[inline]
    pub fn on_surface(&self) -> bool {
        self.flags & (FLAG_ALIVE | FLAG_INSIDE) == FLAG_ALIVE
    }

    #[inline]
    pub fn inside(&self) -> bool {
        self.flags & FLAG_INSIDE != 0
    }

    #[inline]
    pub fn carrying(&self) -> bool {
        self.flags & FLAG_CARRYING != 0
    }

    #[inline]
    pub fn colony(&self) -> usize {
        ((self.flags >> COLONY_SHIFT) & COLONY_MASK) as usize
    }

    #[inline]
    pub fn make_flags(alive: bool, carrying: bool, colony: usize) -> u32 {
        ((alive as u32) * FLAG_ALIVE) | ((carrying as u32) * FLAG_CARRYING) | ((colony as u32) << COLONY_SHIFT)
    }
}

/// View the ant slots as bytes for GPU upload.
pub fn ants_as_bytes(v: &[Ant]) -> &[u8] {
    // SAFETY: `Ant` is `repr(C)`, made of ten 4-byte scalars, no padding
    // (size asserted above); any byte pattern of it is a valid `[u8]`.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_round_trip() {
        for c in 0..crate::MAX_COLONIES {
            for (alive, carrying) in [(false, false), (true, false), (true, true)] {
                let a = Ant { flags: Ant::make_flags(alive, carrying, c), ..Default::default() };
                assert_eq!((a.alive(), a.carrying(), a.colony()), (alive, carrying, c));
            }
        }
    }

    #[test]
    fn bytes_len() {
        let v = vec![Ant::default(); 3];
        assert_eq!(ants_as_bytes(&v).len(), 120);
    }
}
