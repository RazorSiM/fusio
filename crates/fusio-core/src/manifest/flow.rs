//! The marks that the melt leaves on a metallic cap: where it met again behind the legend, and where
//! it closed round the place that it came in at.
//!
//! The flakes in the melt lie the way it flows. Where two fronts of it meet they do not lie flat, and
//! that shows as a dark hairline. A doubleshot legend is there first, so the melt parts round each
//! piece of it and meets again on the far side, towards the front. It comes in at the middle of the
//! front wall's foot, and every cap has an arc on either side of that.
//!
//! Real caps of one kind differ, by chance. So a cap's name decides for it: the same cap has the same
//! marks on the kit sheet, on a keyboard and in the next export.

use kurbo::{Point, Rect};

use crate::material::{Finish, InkProcess};
use crate::profile::CapShape;
use crate::profile::spec::CapSpec;
use crate::schema::{FlowArc, FlowLine, FlowMarks, Inks, LegendUv, ResolvedColour};
use crate::surface::atlas::{LegendAtlas, PX_PER_MM};

/// The most lines that a cap has. A renderer has to ask each of them about every point.
const MOST_LINES: usize = 4;

/// The side of a square that the legend is looked at in, in pixels of the atlas: 0.1 mm.
const CELL_PX: usize = 4;
const CELL_MM: f64 = CELL_PX as f64 / PX_PER_MM;

/// The least pieces of ink that part the melt, and the least counters of a letter that it shows in, in
/// cells: a dot of an i does, and the eye of an e does not.
const LEAST_INK: usize = 25;
const LEAST_COUNTER: usize = 120;

/// From this width on, a counter can have a second line. In cells.
const WIDE_COUNTER: usize = 22;
const SECOND_LINE_CHANCE: f64 = 0.6;

/// The faintest that chance makes a line, as a share of the strongest, and how rare marked ones are.
const FAINTEST: f64 = 0.08;
const RARITY: f64 = 1.2;

/// Two lines closer than this join on their way as often as not, in millimetres.
const JOINING_MM: f64 = 4.0;
const JOINING_CHANCE: f64 = 0.6;

/// A cap, for the marks on it.
pub struct Moulded<'a> {
    /// Its name in the manifest.
    pub name: &'a str,
    pub cap: CapSpec,
    pub plastic: &'a ResolvedColour,
    pub inks: &'a Inks,
    pub legend: Option<&'a LegendUv>,
}

impl Moulded<'_> {
    /// The marks on it, if it is metallic.
    pub fn flow_marks(&self, atlas: &LegendAtlas) -> Option<FlowMarks> {
        (self.plastic.finish == Finish::Metallic).then(|| FlowMarks {
            lines: self.lines(atlas),
            arcs: self.arcs(),
        })
    }

    fn arcs(&self) -> [FlowArc; 2] {
        let foot = self.cap.footprint();
        let front = foot.iter().map(|at| at.y).fold(f64::INFINITY, f64::min);
        let corners = foot.iter().filter(|at| at.y - front < 0.1);
        let (sum, count) = corners.fold((0.0, 0.0), |(sum, count), at| (sum + at.x, count + 1.0));
        let middle = sum / count;
        let mut dice = Dice::new("arcs", self.name);
        [-1.0, 1.0].map(|side| FlowArc {
            foot_x_mm: tidy(middle + side * (0.3 + 3.2 * dice.roll().powf(1.5))),
            lean: tidy(side * (0.8 + 0.7 * dice.roll())),
            strength: tidy(0.25 + 0.75 * dice.roll()),
        })
    }

    fn lines(&self, atlas: &LegendAtlas) -> Vec<FlowLine> {
        let Inks { legend, sub, sub2 } = self.inks;
        let moulded = [legend, sub, sub2].map(|ink| ink.process == InkProcess::Doubleshot);
        // The legend of a relegendable cap is on the paper under its lid.
        let is_printed = self.cap.shape() == CapShape::Releg || moulded == [false; 3];
        let Some(uv) = self.legend.filter(|_| !is_printed) else {
            return Vec::new();
        };
        let ink = Cells::of_ink(atlas, uv, moulded);
        let top = self.cap.top_rect();
        let place = Place {
            left: top.x0 + uv.cap[0] * top.width(),
            back: top.y0 + uv.cap[3] * top.height(),
        };
        let mut dice = Dice::new("lines", self.name);
        let mut lines = lines_behind(&ink, &place, &mut dice);
        for line in &mut lines {
            line.strength *= FAINTEST + (1.0 - FAINTEST) * dice.roll().powf(RARITY);
        }
        lines.sort_by(|a, b| b.strength.total_cmp(&a.strength));
        lines.truncate(MOST_LINES);
        join(&mut lines, &mut dice);
        for line in &mut lines {
            for number in line.from_mm.iter_mut().chain(&mut line.to_mm) {
                *number = tidy(*number);
            }
            line.end_y_mm = line.end_y_mm.map(tidy);
            line.strength = tidy(line.strength);
        }
        lines
    }
}

/// A line behind each piece of ink, and a second one in some wide counters.
fn lines_behind(ink: &Cells, place: &Place, dice: &mut Dice) -> Vec<FlowLine> {
    let clear = ink.inverted().pieces();
    let counters = clear.into_iter().filter(|piece| {
        let reaches_edge = piece.rows.0 == 0
            || piece.columns.0 == 0
            || piece.rows.1 + 1 == ink.rows
            || piece.columns.1 + 1 == ink.columns;
        !reaches_edge && piece.cells.len() >= LEAST_COUNTER
    });
    let counters: Vec<Piece> = counters.collect();
    let mut lines = Vec::new();
    for piece in ink.pieces() {
        if piece.cells.len() < LEAST_INK {
            continue;
        }
        let inside = counters.iter().filter(|counter| piece.surrounds(counter));
        let counter = inside.max_by_key(|counter| counter.cells.len());
        let width = piece.width() as f64;
        let at = match counter {
            Some(counter) => {
                counter.columns.0 as f64 + dice.between(0.3, 0.7) * counter.width() as f64
            }
            None => piece.middle_column() + dice.between(-0.25, 0.25) * width,
        };
        let column = at as usize;
        let Some((_, front)) = piece.reach(column) else {
            continue;
        };
        // Under the ink it is hidden, so it can begin where a counter does.
        let behind = counter.and_then(|counter| counter.reach(column));
        let from = place.of(behind.map_or(front, |(back, _)| back), column);
        let front = place.of(front, column).y;
        lines.push(FlowLine {
            from_mm: [from.x, from.y + CELL_MM],
            to_mm: [
                from.x + dice.between(-1.2, 1.2),
                front - dice.between(3.0, 7.0),
            ],
            end_y_mm: None,
            strength: (0.45 + width * CELL_MM / 6.0).min(1.0),
        });
    }
    for counter in &counters {
        if counter.width() <= WIDE_COUNTER || dice.roll() >= SECOND_LINE_CHANCE {
            continue;
        }
        let side = if dice.roll() > 0.5 { 0.88 } else { 0.12 };
        let column = counter.columns.0 + (side * counter.width() as f64) as usize;
        let Some((back, front)) = counter.reach(column) else {
            continue;
        };
        let (from, to) = (place.of(back, column), place.of(front, column));
        lines.push(FlowLine {
            from_mm: [from.x, from.y + CELL_MM],
            to_mm: [from.x + dice.between(-0.3, 0.3), to.y],
            end_y_mm: Some(to.y - CELL_MM),
            strength: 0.6,
        });
    }
    lines
}

/// Lets some neighbours among the lines that go to the front run into one.
fn join(lines: &mut [FlowLine], dice: &mut Dice) {
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.retain(|&line| lines[line].end_y_mm.is_none());
    order.sort_by(|&a, &b| lines[a].from_mm[0].total_cmp(&lines[b].from_mm[0]));
    for pair in order.windows(2) {
        let (left, right) = (lines[pair[0]], pair[1]);
        let is_near = lines[right].from_mm[0] - left.from_mm[0] < JOINING_MM;
        if is_near && dice.roll() < JOINING_CHANCE {
            let y = left.to_mm[1].min(lines[right].to_mm[1]);
            // Before it has to be there it still is on the top.
            lines[right].to_mm = [left.to_mm[0], y + 1.0];
        }
    }
}

/// Where the cells of a legend are on the cap, in millimetres.
struct Place {
    left: f64,
    back: f64,
}

impl Place {
    /// The middle of a cell.
    fn of(&self, row: usize, column: usize) -> Point {
        Point::new(
            self.left + (column as f64 + 0.5) * CELL_MM,
            self.back - (row as f64 + 0.5) * CELL_MM,
        )
    }
}

/// Which squares of a legend's rectangle hold ink, row by row from the back.
struct Cells {
    rows: usize,
    columns: usize,
    set: Vec<bool>,
}

impl Cells {
    fn of_ink(atlas: &LegendAtlas, uv: &LegendUv, moulded: [bool; 3]) -> Self {
        let [width, height] = atlas.size_px().map(|side| side as usize);
        let [left, bottom, right, top] = uv.atlas;
        let area = Rect::new(left, 1.0 - top, right, 1.0 - bottom);
        let edge = |share: f64, side: usize| (share * side as f64).round() as usize;
        let (x, y) = (edge(area.x0, width), edge(area.y0, height));
        let rows = (edge(area.y1, height) - y) / CELL_PX;
        let columns = (edge(area.x1, width) - x) / CELL_PX;
        let covered = |row: usize, column: usize| {
            let mut sum = 0_u32;
            for line in 0..CELL_PX {
                let from = (y + row * CELL_PX + line) * width + x + column * CELL_PX;
                let pixels = &atlas.pixels()[3 * from..3 * (from + CELL_PX)];
                for pixel in pixels.as_chunks::<3>().0 {
                    let inks = pixel
                        .iter()
                        .zip(moulded)
                        .filter(|(_, is_moulded)| *is_moulded);
                    sum += inks.map(|(ink, _)| u32::from(*ink)).max().unwrap_or(0);
                }
            }
            sum
        };
        let half = (CELL_PX * CELL_PX) as u32 * 255 / 2;
        let cells = (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column)));
        Self {
            rows,
            columns,
            set: cells
                .map(|(row, column)| covered(row, column) > half)
                .collect(),
        }
    }

    fn inverted(&self) -> Self {
        Self {
            set: self.set.iter().map(|is_set| !is_set).collect(),
            ..*self
        }
    }

    /// The connected pieces of what is set, in the order of their first cells.
    fn pieces(&self) -> Vec<Piece> {
        let mut left = self.set.clone();
        let mut pieces = Vec::new();
        for start in 0..left.len() {
            if !std::mem::take(&mut left[start]) {
                continue;
            }
            let (mut open, mut cells) = (vec![start], Vec::new());
            while let Some(cell) = open.pop() {
                let (row, column) = (cell / self.columns, cell % self.columns);
                cells.push((row, column));
                let next = [
                    (row > 0).then(|| cell - self.columns),
                    (row + 1 < self.rows).then(|| cell + self.columns),
                    (column > 0).then(|| cell - 1),
                    (column + 1 < self.columns).then(|| cell + 1),
                ];
                for cell in next.into_iter().flatten() {
                    if std::mem::take(&mut left[cell]) {
                        open.push(cell);
                    }
                }
            }
            pieces.push(Piece::new(cells));
        }
        pieces
    }
}

/// Connected cells, by row and column, and the first and last of each.
struct Piece {
    cells: Vec<(usize, usize)>,
    rows: (usize, usize),
    columns: (usize, usize),
}

impl Piece {
    fn new(cells: Vec<(usize, usize)>) -> Self {
        let span = |of: fn(&(usize, usize)) -> usize| {
            let numbers = cells.iter().map(of);
            numbers.fold((usize::MAX, 0), |(min, max), n| (min.min(n), max.max(n)))
        };
        let (rows, columns) = (span(|cell| cell.0), span(|cell| cell.1));
        Self {
            cells,
            rows,
            columns,
        }
    }

    fn width(&self) -> usize {
        self.columns.1 + 1 - self.columns.0
    }

    /// The column with as many cells to its left as to its right.
    fn middle_column(&self) -> f64 {
        let mut columns: Vec<usize> = self.cells.iter().map(|cell| cell.1).collect();
        columns.sort_unstable();
        columns[columns.len() / 2] as f64
    }

    /// Its first and last row in a column.
    fn reach(&self, column: usize) -> Option<(usize, usize)> {
        let there = self.cells.iter().filter(|cell| cell.1 == column);
        let rows = there.map(|cell| cell.0);
        rows.fold(None, |reach, row| match reach {
            None => Some((row, row)),
            Some((min, max)) => Some((row.min(min), row.max(max))),
        })
    }

    fn surrounds(&self, other: &Self) -> bool {
        let holds =
            |outer: (usize, usize), inner: (usize, usize)| outer.0 < inner.0 && inner.1 < outer.1;
        holds(self.rows, other.rows) && holds(self.columns, other.columns)
    }
}

/// Chance that is always the same for the same words (`SplitMix64`, begun with their FNV-1a hash).
struct Dice(u64);

impl Dice {
    fn new(what: &str, name: &str) -> Self {
        let bytes = what.bytes().chain([0]).chain(name.bytes());
        Self(bytes.fold(0xCBF2_9CE4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
        }))
    }

    /// A number from 0 up to 1.
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.roll()
    }
}

/// Micrometres are enough.
fn tidy(number: f64) -> f64 {
    (number * 1e3).round() / 1e3 + 0.0
}
