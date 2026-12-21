//! A collection of functions for styling text during the rendering process.

use crate::color::Color;
use crate::config::ConfigurationRef;
use crate::grid::Cell;
use crate::size::Point;
use std::ops::Range;
use unicode_width::UnicodeWidthChar;

/// A _style builder_ creates [stylers](Style) that are, in turn, used to create
/// [pens](Pen).
pub struct StyleBuilder {
    /// Configuration that dictates colors and behaviors.
    config: ConfigurationRef,

    /// Color of margin.
    margin_color: Color,

    /// Color of current line in margin.
    line_color: Color,

    /// Color of text with no special treatment.
    text_color: Color,

    /// Color of text in margin gutters.
    gutter_color: Color,
}

/// A _style_ creates [pens](Pen) that are used during the rendering process.
pub struct Style<'a> {
    /// A reference to the builder that created this pen.
    builder: &'a StyleBuilder,

    /// Range in the buffer containing selected text, if applicable, otherwise this
    /// span is assumed to be `0`..`0`.
    selected: Range<usize>,

    /// Range in the buffer containing matched text, if applicable, otherwise this
    /// span is assumed to be `0`..`0`.
    matched: Range<usize>,
}

/// A _pen_ captures state information that is used to format [cells](Cell) during the
/// rendering process.
pub struct Pen<'a> {
    /// A reference to the style that created this pen.
    style: &'a Style<'a>,

    /// Current row of cursor position if visible, otherwise value is `u32::MAX`.
    cursor_row: u32,

    /// Current `1`-based line number.
    line: u32,
}

impl StyleBuilder {
    /// Creates a new style builder using `config`.
    pub fn new(config: ConfigurationRef) -> StyleBuilder {
        let margin_color = Color::new(config.theme.margin_fg, config.theme.margin_bg);
        let line_color = Color::new(config.theme.line_fg, config.theme.margin_bg);
        let text_color = Color::new(config.theme.text_fg, config.theme.text_bg);
        let gutter_color = Color::new(config.theme.gutter_fg, config.theme.text_bg);

        StyleBuilder {
            config,
            margin_color,
            line_color,
            text_color,
            gutter_color,
        }
    }

    /// Creates a style.
    ///
    /// State provided by caller:
    /// - `selected`: an optional span of selected text
    /// - `matched`: an optional span of matched text
    pub fn style(
        &self,
        selected: Option<Range<usize>>,
        matched: Option<Range<usize>>,
    ) -> Style<'_> {
        Style::new(self, selected, matched)
    }
}

impl<'a> Style<'a> {
    fn new(
        builder: &'a StyleBuilder,
        selected: Option<Range<usize>>,
        matched: Option<Range<usize>>,
    ) -> Style<'a> {
        Style {
            builder,
            selected: selected.unwrap_or(0..0),
            matched: matched.unwrap_or(0..0),
        }
    }

    /// Creates a pen.
    ///
    /// State provided by caller:
    /// - `cursor`: current cursor position on display
    /// - `line`: current `1`-based line number in buffer
    pub fn pen(&self, cursor: Option<Point>, line: u32) -> Pen<'_> {
        Pen::new(self, cursor, line)
    }
}

impl<'a> Pen<'a> {
    fn new(style: &'a Style, cursor: Option<Point>, line: u32) -> Pen<'a> {
        Pen {
            style,
            cursor_row: cursor.map(|c| c.row).unwrap_or(u32::MAX),
            line,
        }
    }

    /// Formats `c` using the margin color.
    #[inline]
    pub fn as_margin(&self, c: char) -> Cell {
        Cell::new(c, self.style.builder.margin_color)
    }

    /// Formats `c` using the line color if `line` is the current line, otherwise the
    /// margin color is applied.
    #[inline]
    pub fn as_line(&self, c: char, line: u32) -> Cell {
        let color = if line == self.line {
            self.style.builder.line_color
        } else {
            self.style.builder.margin_color
        };
        Cell::new(c, color)
    }

    /// Formats ` ` (space) using the text color.
    #[inline]
    pub fn as_blank(&self) -> Cell {
        Cell::new(' ', self.style.builder.text_color)
    }

    /// Formats `c` using the gutter color.
    #[inline]
    pub fn as_gutter(&self, c: char) -> Cell {
        Cell::new(c, self.style.builder.gutter_color)
    }

    /// Formats `c` using a color depending on the current rendering context.
    pub fn as_text(&self, c: char, pos: usize, row: u32, syntax_color: Option<u8>) -> Cell {
        let config = &self.style.builder.config;

        let fg = if (c == '\n' && config.settings.eol) || char_width(c) == 0 {
            config.theme.whitespace_fg
        } else if let Some(fg) = syntax_color {
            fg
        } else {
            config.theme.text_fg
        };

        let bg = if self.style.matched.contains(&pos) {
            config.theme.search_bg
        } else if self.style.selected.contains(&pos) {
            config.theme.select_bg
        } else if config.settings.spotlight && row == self.cursor_row {
            config.theme.spotlight_bg
        } else {
            config.theme.text_bg
        };

        Cell::new(self.convert_char(c), Color::new(fg, bg))
    }

    /// Possibly converts `c` to an alternate display character.
    ///
    /// Note that the rendering engines assume all substitute characters, including
    /// gutter characters, occupy a single cell on the display, which is consistent
    /// with [`etc::display_width`].
    #[inline]
    fn convert_char(&self, c: char) -> char {
        match c {
            '\n' => {
                if self.style.builder.config.settings.eol {
                    EOL_CHAR
                } else {
                    ' '
                }
            }
            c => display_char(c),
        }
    }
}

/// Special character shown for `\n` (newline) when visible.
pub const EOL_CHAR: char = '\u{21b2}';

/// Special character shown for `\t` (tab).
pub const TAB_CHAR: char = '\u{2192}';

/// Special character shown for all other control and zero-width characters.
pub const CTRL_CHAR: char = '\u{00bf}';

/// Returns the width of `c` in terms of the displayable number of characters on the
/// terminal.
#[inline(always)]
pub fn char_width(c: char) -> usize {
    c.width().unwrap_or(0)
}

/// Returns the number of terminal cells occupied by `c` when rendered on the display.
///
/// Unlike [`char_width`], this function never returns `0`, since `\n`, `\t`, and other
/// zero-width characters are rendered using substitute characters that occupy a single
/// cell.
#[inline(always)]
pub fn display_width(c: char) -> u32 {
    match c {
        '\n' | '\t' => 1,
        c => char_width(c).max(1) as u32,
    }
}

/// Possibly converts `c` to an alternate display character if `c` is `\t` or would
/// otherwise have zero width on the display.
///
/// Note that `\n` is not converted, since its display character depends on context.
/// All substitute characters occupy a single cell on the display, which is consistent
/// with [`etc::display_width`].
#[inline]
pub fn display_char(c: char) -> char {
    match c {
        '\t' => TAB_CHAR,
        c if c != '\n' && char_width(c) == 0 => CTRL_CHAR,
        c => c,
    }
}

/// Returns `text` clipped such that it occupies no more than `cols` display columns,
/// with characters converted using [`display_char`].
///
/// If clipping would split a wide character, the character is dropped and a single
/// space is appended in its place, ensuring that the resulting text occupies exactly
/// `cols` display columns. This matters when text is written directly to the
/// terminal, where the vacated column would otherwise never be written.
pub fn clip(text: &str, cols: u32) -> String {
    let mut width = 0;
    let mut clipped = String::new();
    for c in text.chars().map(display_char) {
        let w = display_width(c);
        if width + w > cols {
            if width < cols {
                clipped.push(' ');
            }
            break;
        } else {
            clipped.push(c);
            width += w;
        }
    }
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_text_by_width() {
        // Text fits exactly.
        assert_eq!(clip("中文ab", 6), "中文ab");

        // Narrower text is unchanged.
        assert_eq!(clip("中a", 5), "中a");

        // Clipping on boundary of wide character requires no padding.
        assert_eq!(clip("中文ab", 4), "中文");

        // Wide character straddling boundary is replaced with single space.
        assert_eq!(clip("中文ab", 3), "中 ");

        // Zero-width characters are substituted.
        assert_eq!(clip("a\u{200b}b", 3), "a\u{00bf}b");
    }
}
