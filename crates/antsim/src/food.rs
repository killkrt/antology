//! Food pile edits (F3, milestone M5): the user's food brush turns into a
//! sequence of per-slot edits, applied **between steps** in the order they
//! were issued. Same rule on both backends: `Sim::edit_pile` here,
//! `food_edit` in `shaders/food.wgsl` on the GPU (one thread, edits in
//! order).
//!
//! Piles live in fixed slots (`MAX_FOOD_PILES`, the GPU array): slot `k` of
//! `Scenario::food` is pile `k` of the simulation. A slot with authored
//! amount 0 and nothing remaining is free. Edits are additive where the
//! remaining amount is involved (`Grow`, `Shrink`), because the remaining
//! amount lives with the simulation (on the GPU backend the CPU only sees it
//! a few frames late, `PRODUCT.md` T1 / T3); `Place` and `Clear` overwrite.

use crate::sim::FoodPile;

/// Largest amount a single pile can hold through the brush (radius ~11.3).
pub const MAX_PILE_AMOUNT: u32 = 20_000;

/// One edit of one pile slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PileEdit {
    /// New pile in the slot: authored = remaining = `amount`.
    Place { x: f32, y: f32, amount: u32 },
    /// Add `amount` to authored and remaining, and move the centre to (x, y)
    /// (the brush moves a growing pile towards the cursor).
    Grow { x: f32, y: f32, amount: u32 },
    /// Take up to `amount` from remaining and from authored (an eroded pile
    /// does not auto-refill back to its old size).
    Shrink { amount: u32 },
    /// Empty the slot (authored and remaining 0).
    Clear,
}

impl PileEdit {
    /// GPU encoding (`PileEdit.op` in `shaders/sim_common.wgsl`).
    pub const OP_PLACE: u32 = 1;
    pub const OP_GROW: u32 = 2;
    pub const OP_SHRINK: u32 = 3;
    pub const OP_CLEAR: u32 = 4;

    /// (op, x, y, amount) as the GPU reads it.
    pub fn encode(self) -> (u32, f32, f32, u32) {
        match self {
            PileEdit::Place { x, y, amount } => (Self::OP_PLACE, x, y, amount),
            PileEdit::Grow { x, y, amount } => (Self::OP_GROW, x, y, amount),
            PileEdit::Shrink { amount } => (Self::OP_SHRINK, 0.0, 0.0, amount),
            PileEdit::Clear => (Self::OP_CLEAR, 0.0, 0.0, 0),
        }
    }
}

/// Apply one edit to a pile (both backends use this rule; the GPU kernel
/// mirrors it line by line).
pub fn apply_pile_edit(p: &mut FoodPile, edit: PileEdit) {
    match edit {
        PileEdit::Place { x, y, amount } => *p = FoodPile { x, y, authored: amount, remaining: amount },
        PileEdit::Grow { x, y, amount } => {
            p.x = x;
            p.y = y;
            p.authored = p.authored.saturating_add(amount);
            p.remaining = p.remaining.saturating_add(amount);
        }
        PileEdit::Shrink { amount } => {
            p.remaining -= amount.min(p.remaining);
            p.authored -= amount.min(p.authored);
        }
        PileEdit::Clear => *p = FoodPile { x: p.x, y: p.y, authored: 0, remaining: 0 },
    }
}

impl FoodPile {
    /// A free slot: nothing authored, nothing left.
    pub fn is_free(&self) -> bool {
        self.authored == 0 && self.remaining == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pile(authored: u32, remaining: u32) -> FoodPile {
        FoodPile { x: 1.0, y: 2.0, authored, remaining }
    }

    #[test]
    fn edits() {
        let mut p = pile(0, 0);
        assert!(p.is_free());
        apply_pile_edit(&mut p, PileEdit::Place { x: 5.0, y: 6.0, amount: 100 });
        assert_eq!(p, FoodPile { x: 5.0, y: 6.0, authored: 100, remaining: 100 });
        apply_pile_edit(&mut p, PileEdit::Grow { x: 7.0, y: 8.0, amount: 50 });
        assert_eq!(p, FoodPile { x: 7.0, y: 8.0, authored: 150, remaining: 150 });
        // Eaten by ants, then eroded by more than is left.
        p.remaining = 30;
        apply_pile_edit(&mut p, PileEdit::Shrink { amount: 40 });
        assert_eq!((p.authored, p.remaining), (110, 0));
        apply_pile_edit(&mut p, PileEdit::Clear);
        assert!(p.is_free());
        assert_eq!((p.x, p.y), (7.0, 8.0));
    }
}
