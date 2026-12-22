//! A collection of functions that produce ANSI control sequences used in the
//! rendering of terminal output.
//!
//! Of particular note, ANSI sequences related to cursor positioning are `1`-based,
//! so functions in this module that accept _row_ and _column_ are presumed to be
//! `0`-based and silently add `1` to values.

use crate::color::Color;
use crate::size::Point;

/// A sequence that prepares the terminal display.
///
/// This is equivalent to emitting the following sequences:
/// - enabling the alternate screen: `\x1b[?1049h`
/// - enabling mouse tracking: `\x1b[?1000h\x1b[?1006h`
/// - clearing the screen: `\x1b[2J\x1b[H`
/// - showing the cursor: `\x1b[?25h`
pub const PREPARE_DISPLAY: &str = "\x1b[?1049h\x1b[?1000h\x1b[?1006h\x1b[2J\x1b[H\x1b[?25h";

/// A sequence that restores the terminal display to its original state.
///
/// This is equivalent to emitting the following sequences:
/// - showing the cursor: `\x1b[?25h`
/// - clearing the screen: `\x1b[2J\x1b[H`
/// - disabling mouse tracking: `\x1b[?1000l\x1b[?1006l`
/// - disabling the alternate screen: `\x1b[?1049l`
pub const RESTORE_DISPLAY: &str = "\x1b[?25h\x1b[2J\x1b[H\x1b[?1000l\x1b[?1006l\x1b[?1049l";

/// Turns the cursor _on_.
pub const SHOW_CURSOR: &str = "\x1b[?25h";

/// Turns the cursor _off_.
pub const HIDE_CURSOR: &str = "\x1b[?25l";

#[inline]
pub fn set_cursor(p: Point) -> String {
    format!("\x1b[{};{}H", p.row + 1, p.col + 1)
}

#[inline]
pub fn set_color(color: Color) -> String {
    format!("\x1b[38;5;{}m\x1b[48;5;{}m", color.fg, color.bg)
}

#[inline]
pub fn set_color_fg(fg: u8) -> String {
    format!("\x1b[38;5;{fg}m")
}

#[inline]
pub fn set_color_bg(bg: u8) -> String {
    format!("\x1b[48;5;{bg}m")
}
