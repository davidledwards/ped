//! A buffered abstraction over standard output that sends content to the terminal
//! in a structured way.

use crate::ansi;
use crate::color::Color;
use crate::size::Point;
use std::io::{self, Write};

pub struct Writer {
    origin: Point,
    out: String,
}

/// Writes `text` directly to the terminal and flushes the output stream.
pub fn write(text: &str) {
    let mut stdout = io::stdout();
    let _ = write!(stdout, "{text}");
    let _ = stdout.flush();
}

/// Sets the cursor to a _visible_ state.
#[inline(always)]
pub fn show_cursor() {
    write(ansi::show_cursor());
}

/// Sets the cursor to an _invisible_ state.
#[inline(always)]
pub fn hide_cursor() {
    write(ansi::hide_cursor());
}

impl Writer {
    /// Creates a writer with `origin` as its reference point for cursor operations.
    pub fn new(origin: Point) -> Writer {
        Writer {
            origin,
            out: String::new(),
        }
    }

    /// Creates a writer with `origin` as its reference point for cursor operations,
    /// and additionally calls [`set_origin`](Self::set_origin).
    pub fn new_at(origin: Point) -> Writer {
        let mut this = Self::new(origin);
        this.set_origin();
        this
    }

    /// Sends buffered changes to standard output.
    pub fn send(&mut self) {
        if self.out.len() > 0 {
            write(&self.out);
            self.out.clear();
        }
    }

    pub fn set_origin(&mut self) -> &mut Writer {
        self.set_cursor(Point::ORIGIN)
    }

    pub fn set_cursor(&mut self, cursor: Point) -> &mut Writer {
        self.out
            .push_str(ansi::set_cursor(self.origin + cursor).as_str());
        self
    }

    pub fn set_color(&mut self, color: Color) -> &mut Writer {
        self.out.push_str(ansi::set_color(color).as_str());
        self
    }

    pub fn set_color_fg(&mut self, fg: u8) -> &mut Writer {
        self.out.push_str(ansi::set_color_fg(fg).as_str());
        self
    }

    pub fn set_color_bg(&mut self, bg: u8) -> &mut Writer {
        self.out.push_str(ansi::set_color_bg(bg).as_str());
        self
    }

    pub fn write(&mut self, c: char) -> &mut Writer {
        self.out.push(c);
        self
    }

    pub fn write_str(&mut self, text: &str) -> &mut Writer {
        self.out.push_str(text);
        self
    }
}
