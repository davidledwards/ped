//! The _ped_estrian text editor.
//!
//! Copyright 2027 David Edwards
//!
//! Licensed under the Apache License, Version 2.0 (the "License");
//! you may not use this file except in compliance with the License.
//! You may obtain a copy of the License at
//!
//! <https://www.apache.org/licenses/LICENSE-2.0>
//!
//! Unless required by applicable law or agreed to in writing, software
//! distributed under the License is distributed on an "AS IS" BASIS,
//! WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
//! See the License for the specific language governing permissions and
//! limitations under the License.

mod ansi;
mod bind;
mod buffer;
mod canvas;
mod clip;
mod color;
mod config;
mod control;
mod echo;
mod ed;
mod editor;
mod env;
mod error;
mod etc;
mod grid;
mod help;
mod input;
mod io;
mod key;
mod nav;
mod op;
mod operation;
mod opt;
mod question;
mod render;
mod search;
mod size;
mod source;
mod style;
mod syntax;
mod sys;
mod term;
mod token;
mod user;
mod window;
mod workspace;
mod writer;

use crate::config::Configuration;
use crate::control::Controller;
use crate::error::{Error, Result};
use crate::key::Keyboard;
use crate::opt::Options;
use crate::syntax::Registry;
use crate::workspace::Workspace;
use std::io::{Write, stderr, stdout};
use std::ops::Drop;
use std::panic;
use std::process::ExitCode;

/// Usage documentation for display to terminal.
const USAGE: &str = include_str!("include/usage.in");

/// Used for restoring the terminal via [`Drop`] to its original state.
struct RestoreTerminal;

impl Drop for RestoreTerminal {
    fn drop(&mut self) {
        restore_term().unwrap_or_else(|e| {
            let _ = writeln!(stderr(), "error restoring terminal: {e}");
        });
    }
}

fn main() -> ExitCode {
    match run() {
        Err(e) => {
            let _ = writeln!(stderr(), "{e}");
            ExitCode::from(1)
        }
        Ok(_) => ExitCode::SUCCESS,
    }
}

fn run() -> Result<()> {
    let opts = Options::parse(std::env::args().skip(1))?;
    if opts.help {
        writeln!(stdout(), "{USAGE}")?;
        Ok(())
    } else if opts.version {
        writeln!(stdout(), "{}", etc::version())?;
        Ok(())
    } else if opts.source {
        writeln!(stdout(), "{}", etc::SOURCE_URL)?;
        Ok(())
    } else if opts.keys {
        write!(stdout(), "{}", help::keys_content())?;
        Ok(())
    } else if opts.ops {
        write!(stdout(), "{}", help::ops_content())?;
        Ok(())
    } else {
        run_opts(&opts)
    }
}

fn run_opts(opts: &Options) -> Result<()> {
    // Load optional configuration from either standard location or path specified on
    // command line, and apply command line options afterwards since these override
    // all other settings.
    let mut config = if opts.bare {
        Configuration::default()
    } else if let Some(config_path) = &opts.config_path {
        Configuration::load_file(config_path)?
    } else {
        Configuration::load()?
    };
    config.apply_opts(opts);

    // Load optional syntax configurations via registry and update configuration.
    config.registry = if opts.bare || opts.bare_syntax {
        Registry::default()
    } else if let Some(syntax_dir) = &opts.syntax_dir {
        Registry::load_dir(syntax_dir, &config.colors)?
    } else {
        Registry::load(&config.colors)?
    };

    if opts.bindings {
        let content = help::bindings_content(config.bindings.bindings());
        write!(stdout(), "{content}")?;
        Ok(())
    } else if opts.colors {
        let content = help::colors_content(config.colors.colors());
        write!(stdout(), "{content}")?;
        Ok(())
    } else if opts.theme {
        let content = help::theme_content(&config.theme);
        write!(stdout(), "{content}")?;
        Ok(())
    } else if opts.syntaxes {
        let content = help::syntaxes_content(config.registry.syntaxes());
        write!(stdout(), "{content}")?;
        Ok(())
    } else if let Some(op) = &opts.describe {
        if let Some(desc) = op::describe(op) {
            writeln!(stdout(), "{desc}")?;
            Ok(())
        } else {
            Err(Error::invalid_op(op))
        }
    } else {
        run_config(opts, config)
    }
}

fn run_config(opts: &Options, config: Configuration) -> Result<()> {
    // Put terminal into raw mode and immediately create guard that ensures original
    // settings are restored upon return, even if remaining preparation fails.
    term::init()?;
    let _restore = RestoreTerminal;

    // Restore terminal before default panic hook prints message, otherwise message
    // would be written to alternate screen and subsequently erased. Note that guard
    // does nothing when dropped during unwinding since terminal is already restored.
    let def_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = restore_term();
        def_hook(info);
    }));

    // Initializes the display.
    prepare_term()?;

    // Initialize main controller and open files specified on command line.
    let mut controller = Controller::new(Keyboard::new(), Workspace::new(config));
    controller.open(&opts.files)?;
    controller.run();
    Ok(())
}

/// Prepares the terminal display.
fn prepare_term() -> Result<()> {
    let mut out = stdout();
    out.write_all(ansi::PREPARE_DISPLAY.as_bytes())
        .and_then(|_| out.flush())?;
    Ok(())
}

/// Restores the terminal at most once.
fn restore_term() -> Result<()> {
    if term::take_init() {
        // Restore the original display settings, but defer propagation of an error
        // until after the terminal input mode has been restored.
        let mut out = stdout();
        let restore_r = out
            .write_all(ansi::RESTORE_DISPLAY.as_bytes())
            .and_then(|_| out.flush());

        // Restoring terminal input mode may also raise an error, but any prior error
        // takes precedence.
        let term_r = term::restore();
        restore_r?;
        term_r
    } else {
        Ok(())
    }
}
