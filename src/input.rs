//! An editor for soliciting input.
//!
//! An input editor uses the shared region of the workspace as its canvas, and can be
//! described as a simplified editing experience aimed at capturing input from the
//! user.
//!
//! A key design element is the integration of a [`Completer`], which allows the
//! creation of arbitrarily sophisticated input mechanisms, such as file completion.

use crate::canvas::Canvas;
use crate::color::Color;
use crate::etc;
use crate::grid::Cell;
use crate::key::*;
use crate::size::{Point, Size};
use crate::style;
use crate::user::{self, Completer, Question, Suggest};
use crate::workspace::WorkspaceRef;
use crate::writer::{self, Writer};
use std::cmp;

pub struct InputEditor {
    /// Associated workspace.
    workspace: WorkspaceRef,

    /// Color of prompt.
    prompt_color: Color,

    /// Color of user input.
    input_color: Color,

    /// Color of hint.
    hint_color: Color,

    /// Contains a prompt when the input editor is enabled, otherwise `None`.
    prompt: Option<String>,

    /// A completer assigned when the editor is enabled, otherwise it assumes the value
    /// of [`null_completer`](user::null_completer).
    completer: Box<dyn Completer>,

    /// Represents the number of columns reserved for the prompt area when enabled,
    /// otherwise `0`.
    prompt_cols: u32,

    /// Represents the number of columns reserved for the input area when enabled,
    /// otherwise `0`.
    input_cols: u32,

    /// The canvas representing the input buffer when enabled, otherwise
    /// [`zero`](Canvas::zero).
    canvas: Canvas,

    /// The input buffer.
    input: Vec<char>,

    /// The length of the user-provided portion of `input`, which is always less than
    /// or equal to `input.len()`.
    len: usize,

    /// The current index position in `input` corresponding to [`cursor`](Self::cursor).
    pos: usize,

    /// The index position in `input` of the first character visible on the canvas.
    start: usize,

    /// The position of the cursor on the visible canvas in terms of display columns,
    /// values of which must be in the range [`0`, `input_cols`).
    ///
    /// This value is always derived from `start` and `pos` using
    /// [`reframe`](Self::reframe).
    cursor: u32,

    /// An optional _hint_ that is appended to the user-provided portion of `input`.
    hint: Option<String>,
}

/// A directive produced after processing a [`key`](Key).
pub enum Directive {
    /// Indicates that the key was recognized and that processing of keys should
    /// _continue_.
    Continue,

    /// Indicates that the key was _ignored_ but that processing of keys should
    /// continue.
    Ignore,

    /// Indicates that the input has been _accepted_.
    Accept,

    /// Indicates the the input has been _cancelled_.
    Cancel,
}

impl InputEditor {
    /// A lower bound on the number of columns allocated to the input editor.
    const MIN_COLS: u32 = 2;

    pub fn new(workspace: WorkspaceRef) -> InputEditor {
        let config = workspace.borrow().config.clone();
        let prompt_color = Color::new(config.theme.prompt_fg, config.theme.text_bg);
        let input_color = Color::new(config.theme.text_fg, config.theme.text_bg);
        let hint_color = Color::new(config.theme.echo_fg, config.theme.text_bg);

        InputEditor {
            workspace,
            prompt_color,
            input_color,
            hint_color,
            prompt: None,
            completer: user::null_completer(),
            prompt_cols: 0,
            input_cols: 0,
            canvas: Canvas::zero(),
            input: Vec::new(),
            len: 0,
            pos: 0,
            start: 0,
            cursor: 0,
            hint: None,
        }
    }

    /// Enables the editor using `question`.
    pub fn enable(&mut self, question: &dyn Question) {
        self.prompt = Some(question.prompt());
        self.completer = question.completer();
        self.set_sizes();
        self.set_input(question.value());
        let hint = self.completer.prepare();
        self.update_hint(hint);
        self.draw();
    }

    /// Disables the editor and clears the area on the workspace.
    pub fn disable(&mut self) {
        self.prompt = None;
        self.completer = user::null_completer();
        self.set_sizes();
        self.set_input(None);
        self.hint = None;
        self.draw();
    }

    /// Returns the contents of the user-provided portion of the input buffer.
    pub fn value(&self) -> String {
        self.input.iter().take(self.len).collect()
    }

    /// Draws the prompt and input areas.
    pub fn draw(&mut self) {
        if self.prompt.is_some() {
            self.draw_prompt();
            self.draw_input();
        } else {
            self.workspace.borrow_mut().clear_shared();
        }
    }

    /// Shows the cursor on the terminal.
    pub fn claim_cursor(&mut self) {
        self.canvas.set_cursor(Point::new(0, self.cursor));
        writer::show_cursor();
    }

    /// Resizes the input editor by reprobing the associated workspace.
    pub fn resize(&mut self) {
        self.set_sizes();
        self.reframe();
        self.draw();
    }

    /// Sets the `hint`.
    ///
    /// Hints are normally captured as a byproduct of interacting with the
    /// [`completer`](Self::completer), but this method provides a means of finer
    /// control.
    pub fn set_hint(&mut self, hint: String) {
        self.update_hint(Some(hint));
        self.draw_input();
    }

    /// Processes `key` and returns a directive that conveys the next step that
    /// should be taken.
    pub fn process_key(&mut self, key: &Key) -> Directive {
        match *key {
            Key::Char(c) => {
                self.input.insert(self.pos, c);
                self.len += 1;
                self.pos += 1;
                self.evaluate();
                self.reframe();
                self.draw_input();
            }
            DEL => {
                // Delete character before cursor.
                if self.pos > 0 {
                    self.len -= 1;
                    self.pos -= 1;
                    self.input.remove(self.pos);
                    self.evaluate();
                    self.reframe();
                    self.draw_input();
                }
            }
            CTRL_D => {
                // Delete character after cursor.
                if self.pos < self.len {
                    self.input.remove(self.pos);
                    self.len -= 1;
                    self.evaluate();
                    self.reframe();
                    self.draw_input();
                }
            }
            CTRL_J => {
                // Delete characters from cursor to start of line.
                if self.pos > 0 {
                    self.input.drain(0..self.pos);
                    self.len -= self.pos;
                    self.pos = 0;
                    self.start = 0;
                    self.evaluate();
                    self.reframe();
                    self.draw_input();
                }
            }
            CTRL_K => {
                // Delete characters from cursor to end of line.
                if self.pos < self.len {
                    self.input.drain(self.pos..self.len);
                    self.len = self.pos;
                    self.evaluate();
                    self.reframe();
                    self.draw_input();
                }
            }
            CTRL_F | RIGHT => {
                // Move cursor forward.
                if self.pos < self.len {
                    self.pos += 1;
                    self.reframe();
                    self.draw_input();
                }
            }
            CTRL_B | LEFT => {
                // Move cursor backward.
                if self.pos > 0 {
                    self.pos -= 1;
                    self.reframe();
                    self.draw_input();
                }
            }
            CTRL_A | HOME => {
                // Move cursor to start of line.
                if self.pos > 0 {
                    self.pos = 0;
                    self.start = 0;
                    self.reframe();
                    self.draw_input();
                }
            }
            CTRL_E | END => {
                // Move cursor to end of line.
                if self.pos < self.len {
                    self.pos = self.len;
                    self.reframe();
                    self.draw_input();
                }
            }
            TAB => {
                self.suggest(Suggest::Forward);
                self.reframe();
                self.draw_input();
            }
            SHIFT_TAB => {
                self.suggest(Suggest::Backward);
                self.reframe();
                self.draw_input();
            }
            CTRL_M => {
                if self.accept() {
                    return Directive::Accept;
                }
            }
            CTRL_G => {
                return Directive::Cancel;
            }
            _ => {
                return Directive::Ignore;
            }
        }
        Directive::Continue
    }

    /// Calls the attached completer to evaluate the input value in its current form.
    fn evaluate(&mut self) {
        let hint = (self.completer).evaluate(&self.value());
        self.update_hint(hint);
    }

    /// Calls the attached completer to make a suggestion based on the input value in
    /// its current form.
    fn suggest(&mut self, suggest: Suggest) {
        match (self.completer).suggest(&self.value(), suggest) {
            (replace @ Some(_), hint) => {
                self.set_input(replace);
                self.update_hint(hint);
            }
            (None, hint) => {
                self.update_hint(hint);
            }
        }
    }

    /// Calls the attached completer to accept or reject the input value in its
    /// form, returning `true` if the accepted and `false` otherwise.
    fn accept(&mut self) -> bool {
        if let Some(value) = (self.completer).accept(&self.value()) {
            self.set_input(Some(value));
            self.hint = None;
            true
        } else {
            false
        }
    }

    /// Updates the hint with `hint`.
    ///
    /// An existing hint prior to this call is _always_ removed regardless of the value
    /// of `hint`.
    fn update_hint(&mut self, hint: Option<String>) {
        if let Some(hint) = hint {
            self.input.truncate(self.len);
            self.input.extend(hint.chars());
            self.hint = Some(hint);
        } else if self.hint.take().is_some() {
            self.input.truncate(self.len);
        }
    }

    /// Sets the input to `value` and clears the hint.
    fn set_input(&mut self, value: Option<String>) {
        if let Some(value) = value {
            self.input = value.chars().collect();
        } else {
            self.input.clear();
        }
        self.len = self.input.len();
        self.pos = self.len;
        self.start = 0;
        self.reframe();
    }

    /// Recalculates `start` and `cursor` such that the character at `pos` is visible
    /// on the canvas.
    fn reframe(&mut self) {
        (self.start, self.cursor) = Self::frame(&self.input, self.start, self.pos, self.input_cols);
    }

    /// Returns a pair containing a possibly revised value of `start`, which is the
    /// index of the first visible character in `input`, and the display column of
    /// `pos` relative to `start`, such that the character at `pos` is entirely
    /// visible within `cols` display columns.
    ///
    /// The visible area only shifts when `pos` would otherwise appear left of or
    /// right of the visible area.
    fn frame(input: &[char], start: usize, pos: usize, cols: u32) -> (usize, u32) {
        let mut start = cmp::min(start, pos);
        let mut width = input[start..pos]
            .iter()
            .map(|c| etc::display_width(*c))
            .sum::<u32>();

        // Cursor at end of input still requires a single column.
        let need = input.get(pos).map(|c| etc::display_width(*c)).unwrap_or(1);
        while width + need > cols && start < pos {
            width -= etc::display_width(input[start]);
            start += 1;
        }
        (start, width)
    }

    /// Sets column sizes for the _prompt_ and _input_ areas, and allocates an
    /// appropriately-sized canvas.
    fn set_sizes(&mut self) {
        if let Some(prompt) = &self.prompt {
            // Editor is enabled.
            let (origin, size) = self.workspace.borrow().shared_region();
            (self.prompt_cols, self.input_cols) = Self::calc_sizes(size.cols, prompt);
            self.canvas = Canvas::new(
                origin + Size::cols(self.prompt_cols),
                Size::new(1, self.input_cols),
            );
        } else {
            // Editor is disabled, so set everything to zero.
            self.prompt_cols = 0;
            self.input_cols = 0;
            self.canvas = Canvas::zero();
        }
    }

    /// Given the number of `cols` allocated to the entire input editor, as well as
    /// the `prompt`, and returns a tuple with the following calculations:
    /// - the number of columns allocated to the prompt area
    /// - the number of columns allocated to the input area
    ///
    /// Note that `cols` is possibly revised to ensure the value is never less than
    /// [`MIN_COLS`](Self::MIN_COLS).
    fn calc_sizes(cols: u32, prompt: &str) -> (u32, u32) {
        let cols = cmp::max(cols, Self::MIN_COLS);

        // Include trailing space after prompt in calculations.
        let prompt_len = prompt.chars().map(etc::display_width).sum::<u32>() + 1;

        // Desired number of columns to show entire prompt while also ensuring minimum
        // size constraint for input area.
        let desired_cols = prompt_len + Self::MIN_COLS;
        let (prompt_cols, input_cols) = if desired_cols > cols {
            // Clip prompt area so as not to exceed total width of input area.
            (prompt_len - (desired_cols - cols), Self::MIN_COLS)
        } else {
            // Give available space to input area.
            (prompt_len, cols - prompt_len)
        };
        if prompt_cols == 1 {
            // Since trailing space was included in size calculation, this condition
            // would only show trailing space, so give it to input area.
            (0, input_cols + 1)
        } else {
            (prompt_cols, input_cols)
        }
    }

    fn draw_prompt(&mut self) {
        if self.prompt_cols > 0 {
            let prompt = Self::clip_prompt(self.prompt.as_ref().unwrap(), self.prompt_cols - 1);
            let (origin, _) = self.workspace.borrow().shared_region();
            Writer::new_at(origin)
                .set_color(self.prompt_color)
                .write_str(prompt.as_str())
                .write(' ')
                .send();
        }
    }

    /// Returns `prompt` clipped such that it occupies exactly `cols` display columns,
    /// where `cols` is never larger than the display width of `prompt`.
    ///
    /// If clipping would split a wide character, the character is dropped and a
    /// single space is appended in its place. Otherwise, the vacated column would
    /// never be written, since the input area starts immediately after the prompt.
    fn clip_prompt(prompt: &str, cols: u32) -> String {
        let mut width = 0;
        let mut clipped = String::new();
        for c in prompt.chars().map(style::display_char) {
            let w = etc::display_width(c);
            if width + w > cols {
                break;
            } else {
                clipped.push(c);
                width += w;
            }
        }
        clipped.extend((width..cols).map(|_| ' '));
        clipped
    }

    fn draw_input(&mut self) {
        // Write visible portion of user-provided text followed by optional hint,
        // since colors are distinct, stopping when the next character would not fit.
        let mut col = 0;
        for (i, c) in self.input.iter().enumerate().skip(self.start) {
            let c = style::display_char(*c);
            if col + etc::display_width(c) > self.input_cols {
                break;
            } else {
                let color = if i < self.len {
                    self.input_color
                } else {
                    self.hint_color
                };
                col += self.canvas.set_cell_wide(0, col, Cell::new(c, color));
            }
        }

        // Clear unused area on canvas.
        if col < self.input_cols {
            self.canvas.fill_from(0, col, ' ', self.input_color);
        }

        // Send pending changes to canvas and set new cursor position.
        self.canvas.draw();
        self.claim_cursor();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_ascii() {
        let input = chars("abcdefgh");

        // Cursor moves without shifting visible area.
        assert_eq!(InputEditor::frame(&input, 0, 3, 5), (0, 3));
        assert_eq!(InputEditor::frame(&input, 0, 4, 5), (0, 4));

        // Cursor would move right of visible area, so shift by one.
        assert_eq!(InputEditor::frame(&input, 0, 5, 5), (1, 4));

        // End of input requires single column.
        assert_eq!(InputEditor::frame(&input, 0, 8, 5), (4, 4));

        // Cursor moves left of visible area.
        assert_eq!(InputEditor::frame(&input, 4, 2, 5), (2, 0));
    }

    #[test]
    fn frame_wide_chars() {
        // Widths: a=1 b=1 中=2 文=2 c=1 d=1
        let input = chars("ab中文cd");

        // `中` at columns 2..4 fits entirely.
        assert_eq!(InputEditor::frame(&input, 0, 2, 5), (0, 2));

        // `文` would straddle right edge, so shift until it fits.
        assert_eq!(InputEditor::frame(&input, 0, 3, 5), (1, 3));

        // Shifting past wide character drops both of its columns.
        assert_eq!(InputEditor::frame(&input, 1, 4, 5), (2, 4));

        // End of input after wide characters.
        assert_eq!(InputEditor::frame(&input, 2, 6, 5), (3, 4));

        // Moving left of visible area onto wide character.
        assert_eq!(InputEditor::frame(&input, 3, 2, 5), (2, 0));
    }

    #[test]
    fn calc_sizes_with_wide_prompt() {
        // Prompt occupies 6 columns plus trailing space.
        assert_eq!(InputEditor::calc_sizes(20, "中文ab"), (7, 13));

        // Prompt is clipped to preserve minimum input area.
        assert_eq!(InputEditor::calc_sizes(6, "中文ab"), (4, 2));
    }

    #[test]
    fn clip_prompt_by_width() {
        // Prompt fits exactly.
        assert_eq!(InputEditor::clip_prompt("中文ab", 6), "中文ab");

        // Clipping on boundary of wide character requires no padding.
        assert_eq!(InputEditor::clip_prompt("中文ab", 4), "中文");

        // Wide character straddling boundary is replaced with padding.
        assert_eq!(InputEditor::clip_prompt("中文ab", 3), "中 ");

        // Zero-width characters are substituted.
        assert_eq!(InputEditor::clip_prompt("a\u{200b}b", 3), "a\u{00bf}b");
    }

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }
}
