//! A grid of cells representing characters on a display.

use crate::color::Color;
use crate::size::{Point, Size};
use crate::style;

/// A 2-dimensional array of [`Cell`]s.
pub struct Grid {
    size: Size,
    content: Vec<Cell>,
}

/// A combination of a _character_ and a _color_ that, in principle, occupies a cell
/// on the terminal display.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct Cell {
    /// A Unicode character.
    pub value: char,

    /// The foreground and background color of the character.
    pub color: Color,
}

impl Cell {
    /// An empty cell that can be used for initialization, although there is nothing
    /// particularly special about this combination other than the unlikely use of the
    /// Unicode `NULL` character and a color whose foreground and background are both
    /// `0`.
    pub const EMPTY: Cell = Cell::new('\0', Color::ZERO);

    /// A sentinel cell occupying the right half of a _wide_ character, i.e. one whose
    /// display width is `2`.
    ///
    /// The noncharacter `U+FFFF` is used because it never appears in valid text, and
    /// such cells are never written to the terminal.
    pub const WIDE_CONTINUE: Cell = Cell::new('\u{ffff}', Color::ZERO);

    /// Returns `true` if this cell is the right half of a wide character.
    #[inline(always)]
    pub fn is_continue(&self) -> bool {
        self.value == Self::WIDE_CONTINUE.value
    }

    /// Returns `true` if this cell contains a wide character.
    #[inline(always)]
    pub fn is_wide(&self) -> bool {
        !self.is_continue() && style::display_width(self.value) > 1
    }

    /// Creates a new cell from `value` and `color`.
    #[inline(always)]
    pub const fn new(value: char, color: Color) -> Cell {
        Cell { value, color }
    }
}

impl Default for Cell {
    fn default() -> Cell {
        Cell::EMPTY
    }
}

impl Grid {
    /// Creates a grid of the given `size` with all cells set to [`Cell::EMPTY`].
    pub fn new(size: Size) -> Grid {
        Grid {
            size,
            content: vec![Cell::EMPTY; (size.rows * size.cols) as usize],
        }
    }

    /// Creats a grid of size [`Size::ZERO`].
    pub fn zero() -> Grid {
        Grid {
            size: Size::ZERO,
            content: Vec::new(),
        }
    }

    /// Sets the `row`:`col` cell to `cell`.
    pub fn set_cell(&mut self, row: u32, col: u32, cell: Cell) {
        debug_assert!(row < self.size.rows);
        debug_assert!(col < self.size.cols);
        self.content[(row * self.size.cols + col) as usize] = cell;
    }

    /// Fills all cells in `row` in the range [`start_col`, `end_col`) to `cell`.
    pub fn fill_range(&mut self, row: u32, start_col: u32, end_col: u32, cell: Cell) {
        debug_assert!(row < self.size.rows);
        debug_assert!(start_col <= end_col);
        debug_assert!(end_col <= self.size.cols);
        let row_index = row * self.size.cols;
        let start = (row_index + start_col) as usize;
        let end = (row_index + end_col) as usize;
        self.content[start..end].fill(cell);
    }

    /// Sets all cells to [`Cell::EMPTY`].
    pub fn clear(&mut self) {
        self.content.fill(Cell::EMPTY);
    }

    /// Apply differences in `other` grid with respect to this grid and return a vector
    /// of those differences.
    ///
    /// Note that an important side effect of this method is that this grid will be
    /// equivalent to `other` upon return.
    ///
    /// Both grids must have equivalent sizes, otherwise the function panics.
    pub fn reconcile(&mut self, other: &Grid) -> Vec<(Point, Cell)> {
        debug_assert!(self.size.rows == other.size.rows);
        debug_assert!(self.size.cols == other.size.cols);

        let cols = self.size.cols as usize;
        let mut changes = Vec::new();
        for (i, other_cell) in other.content.iter().enumerate() {
            let this_cell = self.content[i];
            let changed = this_cell != *other_cell || {
                // Even if this cell is unchanged, it must be redrawn if it forms half
                // of a wide character, either before or after the change, where the
                // other half did change. Otherwise, the terminal could be left with
                // a dangling half of a wide character.
                let col = i % cols;
                (col > 0
                    && (this_cell.is_continue() || other_cell.is_continue())
                    && self.content[i - 1] != other.content[i - 1])
                    || (col + 1 < cols
                        && (this_cell.is_wide() || other_cell.is_wide())
                        && self.content[i + 1] != other.content[i + 1])
            };
            if changed {
                let row = (i / cols) as u32;
                let col = (i % cols) as u32;
                changes.push((Point::new(row, col), *other_cell));
            }
        }

        // Front grid is now equivalent to other grid, which must happen after all
        // changes are detected since pairs of cells are inspected.
        self.content.copy_from_slice(&other.content);
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::iter::zip;

    const GRID_ROWS: u32 = 3;
    const GRID_COLS: u32 = 3;
    const GRID_SIZE: Size = Size::new(GRID_ROWS, GRID_COLS);

    const EMPTY_CONTENT: [Cell; (GRID_ROWS * GRID_COLS) as usize] =
        [Cell::EMPTY; (GRID_SIZE.rows * GRID_SIZE.cols) as usize];

    const ZIG_CONTENT: [char; (GRID_ROWS * GRID_COLS) as usize] =
        ['z', 'i', 'g', 'Z', 'i', 'g', 'z', 'I', 'g'];

    const ZAG_CONTENT: [char; (GRID_ROWS * GRID_COLS) as usize] =
        ['z', 'i', 'G', 'z', 'i', 'g', 'z', 'i', 'g'];

    const ZIG_ZAG_DIFF: [(Point, char); 3] = [
        (Point::new(0, 2), 'G'),
        (Point::new(1, 0), 'z'),
        (Point::new(2, 1), 'i'),
    ];

    #[test]
    fn new_grid() {
        let grid = empty_grid();
        assert_eq!(grid.size, GRID_SIZE);
        assert_eq!(grid.content, EMPTY_CONTENT)
    }

    #[test]
    fn new_zero_grid() {
        let grid = Grid::zero();
        assert_eq!(grid.size, Size::ZERO);
        assert_eq!(grid.content.len(), 0);
    }

    #[test]
    fn reconcile_equivalent_grids() {
        let mut this_grid = zig_grid();
        let that_grid = zig_grid();

        // Should be no differences.
        let diff = this_grid.reconcile(&that_grid);
        assert_eq!(diff.len(), 0);
    }

    #[test]
    fn reconcile_different_grids() {
        let mut this_grid = zig_grid();
        let that_grid = zag_grid();

        // Verify differences.
        let diff = this_grid.reconcile(&that_grid);
        assert_eq!(diff.len(), ZIG_ZAG_DIFF.len());
        for ((p, cell), (diff_p, diff_c)) in zip(diff, ZIG_ZAG_DIFF) {
            assert_eq!(p, diff_p);
            assert_eq!(cell.value, diff_c);
        }

        // Verify that both grids are now equivalent.
        assert_eq!(this_grid.content, that_grid.content);
    }

    #[test]
    fn clear_grid() {
        // Verify that grid is something other than empty.
        let mut grid = zig_grid();
        assert_ne!(grid.content, EMPTY_CONTENT);

        // Verify that grid is empty.
        grid.clear();
        assert_eq!(grid.content, EMPTY_CONTENT);
    }

    #[test]
    fn reconcile_wide_pairs() {
        // Replacing wide character with another wide character only requires lead
        // cell to change, but both cells are reported.
        let mut this_grid = Grid::new(GRID_SIZE);
        this_grid.set_cell(0, 0, Cell::new('中', Color::ZERO));
        this_grid.set_cell(0, 1, Cell::WIDE_CONTINUE);
        let mut that_grid = Grid::new(GRID_SIZE);
        that_grid.set_cell(0, 0, Cell::new('文', Color::ZERO));
        that_grid.set_cell(0, 1, Cell::WIDE_CONTINUE);
        let diff = this_grid.reconcile(&that_grid);
        assert_eq!(diff.len(), 2);
        assert_eq!(diff[0], (Point::new(0, 0), Cell::new('文', Color::ZERO)));
        assert_eq!(diff[1], (Point::new(0, 1), Cell::WIDE_CONTINUE));
        assert_eq!(this_grid.content, that_grid.content);

        // Narrow characters replacing wide character are reported, and neighboring
        // unchanged narrow character is not.
        this_grid.set_cell(0, 2, Cell::new('x', Color::ZERO));
        let mut that_grid = Grid::new(GRID_SIZE);
        that_grid.set_cell(0, 0, Cell::new('a', Color::ZERO));
        that_grid.set_cell(0, 1, Cell::new('b', Color::ZERO));
        that_grid.set_cell(0, 2, Cell::new('x', Color::ZERO));
        let diff = this_grid.reconcile(&that_grid);
        assert_eq!(diff.len(), 2);
        assert_eq!(diff[0].0, Point::new(0, 0));
        assert_eq!(diff[1].0, Point::new(0, 1));
    }

    fn empty_grid() -> Grid {
        Grid::new(GRID_SIZE)
    }

    fn zig_grid() -> Grid {
        let mut grid = Grid::new(GRID_SIZE);
        for i in 0..ZIG_CONTENT.len() {
            grid.content[i] = Cell::new(ZIG_CONTENT[i], Color::ZERO);
        }
        grid
    }

    fn zag_grid() -> Grid {
        let mut grid = Grid::new(GRID_SIZE);
        for i in 0..ZAG_CONTENT.len() {
            grid.content[i] = Cell::new(ZAG_CONTENT[i], Color::ZERO);
        }
        grid
    }
}
