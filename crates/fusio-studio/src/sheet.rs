//! Where kits lie on the kit sheet, if nobody has put them anywhere.

/// How far apart kits lie, in units.
pub const GAP: f64 = 0.5;

/// A kit by the way that it goes together with others. Sizes are in units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lying {
    /// The keys of a whole keyboard.
    Board {
        size: [f64; 2],
        /// How far down its row of digits is, which a numpad is in line with.
        digits: f64,
    },
    /// What is right of the first board: a numpad.
    Beside([f64; 2]),
    /// What is by itself.
    Alone([f64; 2]),
}

/// Kits that stay together.
struct Block {
    /// The kits by their numbers, and where they are in it.
    kits: Vec<(usize, [f64; 2])>,
    size: [f64; 2],
}

impl Block {
    fn of(kit: usize, size: [f64; 2]) -> Self {
        Self {
            kits: vec![(kit, [0.0; 2])],
            size,
        }
    }
}

/// A place for each of these kits, in their order. None lies on another one, and the kits are as large
/// as they can be on a picture of these proportions.
///
/// They lie in rows, the boards first. The first board has a numpad at its side.
#[must_use]
pub fn on_sheet(kits: &[Lying], picture: [u32; 2]) -> Vec<[f64; 2]> {
    let blocks = blocks(kits);
    let widths = widths(&blocks);
    let scale = |width: &f64| {
        let (_, size) = in_rows(&blocks, *width);
        let across = f64::from(picture[0]) / size[0];
        across.min(f64::from(picture[1]) / size[1])
    };
    let mut best = widths.first().copied().unwrap_or_default();
    for width in &widths {
        // A narrower one goes before one that is hardly better.
        if scale(width) > scale(&best) * 1.001 {
            best = *width;
        }
    }
    let (corners, _) = in_rows(&blocks, best);
    let mut places = vec![[0.0; 2]; kits.len()];
    for (block, corner) in blocks.iter().zip(corners) {
        for (kit, at) in &block.kits {
            places[*kit] = [corner[0] + at[0], corner[1] + at[1]];
        }
    }
    places
}

fn blocks(kits: &[Lying]) -> Vec<Block> {
    let mut boards = Vec::new();
    let mut others = Vec::new();
    let mut beside = Vec::new();
    let mut digits_down = 0.0;
    for (n, kit) in kits.iter().enumerate() {
        match *kit {
            Lying::Board { size, digits } => {
                if boards.is_empty() {
                    digits_down = digits;
                }
                boards.push(Block::of(n, size));
            }
            Lying::Beside(size) => beside.push((n, size)),
            Lying::Alone(size) => others.push(Block::of(n, size)),
        }
    }
    for (n, size) in beside {
        if let Some(board) = boards.first_mut() {
            let at = [board.size[0] + GAP, digits_down];
            board.kits.push((n, at));
            board.size = [at[0] + size[0], board.size[1].max(at[1] + size[1])];
        } else {
            others.insert(0, Block::of(n, size));
        }
    }
    boards.extend(others);
    boards
}

/// Every width that some blocks beside each other have, the smallest that all of them fit in first.
fn widths(blocks: &[Block]) -> Vec<f64> {
    let widest = blocks.iter().map(|block| block.size[0]);
    let widest = widest.fold(0.0, f64::max);
    let mut widths = vec![widest];
    for first in 0..blocks.len() {
        let mut width = 0.0;
        for block in &blocks[first..] {
            width += block.size[0];
            if width > widest {
                widths.push(width);
            }
            width += GAP;
        }
    }
    widths.sort_by(f64::total_cmp);
    widths
}

/// The corners of these blocks in rows of this width, and how large all of it is.
fn in_rows(blocks: &[Block], width: f64) -> (Vec<[f64; 2]>, [f64; 2]) {
    let (mut corners, mut size) = (Vec::new(), [0.0_f64; 2]);
    let (mut x, mut y) = (0.0, 0.0);
    for block in blocks {
        // What adding up decimals leaves is no reason for another row.
        if x > 0.0 && x + block.size[0] > width + 1e-6 {
            (x, y) = (0.0, size[1] + GAP);
        }
        corners.push([x, y]);
        size = [
            size[0].max(x + block.size[0]),
            size[1].max(y + block.size[1]),
        ];
        x += block.size[0] + GAP;
    }
    (corners, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TKL: Lying = Lying::Board {
        size: [18.25, 6.25],
        digits: 1.25,
    };
    const SIXTY: Lying = Lying::Board {
        size: [15.0, 5.0],
        digits: 0.0,
    };
    const NUMPAD: Lying = Lying::Beside([4.0, 5.0]);
    const PICTURE: [u32; 2] = [4000, 3000];

    fn size(of: Lying) -> [f64; 2] {
        match of {
            Lying::Board { size, .. } | Lying::Beside(size) | Lying::Alone(size) => size,
        }
    }

    #[test]
    fn a_numpad_is_in_line_with_the_digits() {
        assert_eq!(
            on_sheet(&[TKL, NUMPAD], PICTURE),
            [[0.0, 0.0], [18.75, 1.25]]
        );
        assert_eq!(
            on_sheet(&[SIXTY, NUMPAD], PICTURE),
            [[0.0, 0.0], [15.5, 0.0]]
        );
        assert_eq!(on_sheet(&[NUMPAD], PICTURE), [[0.0, 0.0]]);
        assert_eq!(on_sheet(&[], PICTURE), Vec::<[f64; 2]>::new());
    }

    #[test]
    fn extras_are_below_the_boards_and_beside_each_other() {
        let extras = [Lying::Alone([9.5, 3.0]), Lying::Alone([3.0, 1.5])];
        let places = on_sheet(&[TKL, extras[0], extras[1]], PICTURE);
        assert_eq!(places, [[0.0, 0.0], [0.0, 6.75], [10.0, 6.75]]);
    }

    #[test]
    fn many_kits_fill_the_picture_and_never_lie_on_each_other() {
        let kinds = [TKL, SIXTY, NUMPAD, TKL, Lying::Alone([15.0, 1.0]), SIXTY];
        for chosen in 1..1_u32 << kinds.len() {
            let kits = kinds.iter().enumerate();
            let kits = kits.filter(|(n, _)| chosen & (1 << n) != 0);
            let kits: Vec<Lying> = kits.map(|(_, kit)| *kit).collect();
            let places = on_sheet(&kits, PICTURE);
            let boxes: Vec<_> = kits.iter().map(|kit| size(*kit)).zip(&places).collect();
            for (n, (a, at)) in boxes.iter().enumerate() {
                assert!(at[0] >= 0.0 && at[1] >= 0.0);
                for (b, other) in &boxes[n + 1..] {
                    let apart = |axis: usize| {
                        at[axis] + a[axis] + GAP <= other[axis] + 1e-9
                            || other[axis] + b[axis] + GAP <= at[axis] + 1e-9
                    };
                    assert!(apart(0) || apart(1), "{kits:?} {places:?}");
                }
            }
        }
        let places = on_sheet(&[SIXTY; 6], PICTURE);
        assert_eq!(places[1], [15.5, 0.0], "two columns are larger than one");
        assert_eq!(places[5], [15.5, 11.0]);
    }
}
