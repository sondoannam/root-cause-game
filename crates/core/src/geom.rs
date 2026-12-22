//! Grid geometry. Integers only (decision 0004).

/// A cell on the map. `x` grows to the right, `y` grows downward.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Pos {
    /// Column.
    pub x: i32,
    /// Row.
    pub y: i32,
}

impl Pos {
    /// The cell at column `x`, row `y`.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// The neighbouring cell in direction `dir`.
    pub const fn step(self, dir: Dir) -> Self {
        let (dx, dy) = dir.delta();
        Self::new(self.x + dx, self.y + dy)
    }

    /// The cells on a straight line from here to `to` (Bresenham), not
    /// counting this one and ending at `to`.
    pub fn line_to(self, to: Pos) -> Vec<Pos> {
        let (dx, dy) = ((to.x - self.x).abs(), -(to.y - self.y).abs());
        let (sx, sy) = ((to.x - self.x).signum(), (to.y - self.y).signum());
        let mut err = dx + dy;
        let (mut x, mut y) = (self.x, self.y);
        let mut cells = Vec::new();
        while (x, y) != (to.x, to.y) {
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
            cells.push(Pos::new(x, y));
        }
        cells
    }

    /// Steps between two cells when diagonal steps count as one (king moves).
    /// Saturates rather than overflows for cells far off any map, as a
    /// replay file can name.
    pub const fn chebyshev(self, other: Pos) -> i32 {
        let dx = self.x.abs_diff(other.x);
        let dy = self.y.abs_diff(other.y);
        let d = if dx > dy { dx } else { dy };
        if d > i32::MAX as u32 {
            i32::MAX
        } else {
            d as i32
        }
    }
}

/// The eight grid directions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dir {
    /// Up.
    N,
    /// Up and right.
    NE,
    /// Right.
    E,
    /// Down and right.
    SE,
    /// Down.
    S,
    /// Down and left.
    SW,
    /// Left.
    W,
    /// Up and left.
    NW,
}

impl Dir {
    /// Every direction, clockwise from north.
    pub const ALL: [Dir; 8] = [
        Dir::N,
        Dir::NE,
        Dir::E,
        Dir::SE,
        Dir::S,
        Dir::SW,
        Dir::W,
        Dir::NW,
    ];

    /// The four directions that share a side, clockwise from north.
    pub const ORTHOGONAL: [Dir; 4] = [Dir::N, Dir::E, Dir::S, Dir::W];

    /// Column and row offsets of one step.
    pub const fn delta(self) -> (i32, i32) {
        match self {
            Dir::N => (0, -1),
            Dir::NE => (1, -1),
            Dir::E => (1, 0),
            Dir::SE => (1, 1),
            Dir::S => (0, 1),
            Dir::SW => (-1, 1),
            Dir::W => (-1, 0),
            Dir::NW => (-1, -1),
        }
    }

    /// The direction the other way round.
    pub const fn opposite(self) -> Dir {
        match self {
            Dir::N => Dir::S,
            Dir::NE => Dir::SW,
            Dir::E => Dir::W,
            Dir::SE => Dir::NW,
            Dir::S => Dir::N,
            Dir::SW => Dir::NE,
            Dir::W => Dir::E,
            Dir::NW => Dir::SE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chebyshev_saturates_far_off() {
        assert_eq!(Pos::new(1, 2).chebyshev(Pos::new(4, -1)), 3);
        assert_eq!(Pos::new(0, 0).chebyshev(Pos::new(i32::MIN, 0)), i32::MAX);
        assert_eq!(
            Pos::new(i32::MAX, 0).chebyshev(Pos::new(i32::MIN, 0)),
            i32::MAX
        );
    }

    #[test]
    fn lines_step_one_cell_at_a_time_and_end_on_target() {
        let from = Pos::new(2, 3);
        for to in [
            Pos::new(9, 3),
            Pos::new(2, -4),
            Pos::new(7, 5),
            Pos::new(-3, 0),
            Pos::new(3, 9),
        ] {
            let line = from.line_to(to);
            assert_eq!(line.last(), Some(&to));
            assert_eq!(line.len() as i32, from.chebyshev(to));
            let mut prev = from;
            for p in line {
                assert_eq!(prev.chebyshev(p), 1);
                prev = p;
            }
        }
        assert!(from.line_to(from).is_empty());
    }

    #[test]
    fn opposite_steps_cancel() {
        let p = Pos::new(3, 4);
        assert_eq!(p.step(Dir::NE).step(Dir::SW), p);
        assert_eq!(p.step(Dir::N).step(Dir::S), p);
        for d in Dir::ALL {
            assert_eq!(p.step(d).step(d.opposite()), p);
        }
    }

    #[test]
    fn every_direction_moves_exactly_one_cell() {
        for d in Dir::ALL {
            let (dx, dy) = d.delta();
            assert!(
                dx.abs() <= 1 && dy.abs() <= 1 && (dx, dy) != (0, 0),
                "{d:?}"
            );
        }
    }
}
