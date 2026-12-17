//! `deadbolt change-passphrase`: rewraps this device's sealed key slot from
//! the current passphrase to a new one, then locks the store.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use zeroize::Zeroizing;

use crate::client;
use crate::config;
use crate::paths::Paths;
use crate::prompt;
use crate::protocol::{Command, PassphraseStrength, passphrase_strength};

#[derive(Args)]
pub(crate) struct ChangePassphraseArgs {
    /// Read the current passphrase from the first line of FILE.
    #[arg(long, value_name = "FILE")]
    current_passphrase_file: Option<PathBuf>,
    /// Read the new passphrase from the first line of FILE.
    #[arg(long, value_name = "FILE")]
    new_passphrase_file: Option<PathBuf>,
}

pub(crate) async fn run(paths: &Paths, args: ChangePassphraseArgs, from_stdin: bool) -> Result<()> {
    let status = client::ensure_running(paths).await?;
    if !status.initialized {
        bail!("this device is not set up; run `deadbolt init` or `deadbolt join`");
    }
    let both_files = args.current_passphrase_file.is_some() && args.new_passphrase_file.is_some();
    let (stdin_current, stdin_new) = if from_stdin && !both_files {
        (Some(read_stdin_line()?), Some(read_stdin_line()?))
    } else {
        (None, None)
    };

    let current = match args.current_passphrase_file {
        Some(path) => read_file_line(&path)?,
        None => match stdin_current {
            Some(line) => line,
            None => match config::env("DEADBOLT_PASSPHRASE").ok() {
                Some(pass) => Zeroizing::new(pass),
                None if prompt::interactive() => prompt::ask_value("Current passphrase", true)?,
                None => bail!(
                    "a current passphrase is needed: set DEADBOLT_PASSPHRASE, pass --current-passphrase-file, or use --passphrase-stdin"
                ),
            },
        },
    };
    let new = match args.new_passphrase_file {
        Some(path) => read_file_line(&path)?,
        None => match stdin_new {
            Some(line) => line,
            None if prompt::interactive() => {
                prompt::new_passphrase("New passphrase", "Repeat new passphrase")?
            }
            None => bail!(
                "a new passphrase is needed: pass --new-passphrase-file or use --passphrase-stdin (current on line 1, new on line 2)"
            ),
        },
    };
    if current.is_empty() || new.is_empty() {
        bail!("the passphrase cannot be empty");
    }
    if passphrase_strength(&new) == PassphraseStrength::TooShort {
        bail!("a passphrase is at least 8 characters");
    }

    client::simple(
        paths,
        Command::ChangePassphrase {
            current: current.into(),
            passphrase: new.into(),
        },
    )
    .await?;
    println!("passphrase changed; locked");
    Ok(())
}

fn strip_line(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

fn read_stdin_line() -> Result<Zeroizing<String>> {
    let mut line = Zeroizing::new(String::new());
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .context("reading the passphrase from stdin")?;
    Ok(Zeroizing::new(strip_line(&line).to_string()))
}

fn read_file_line(path: &Path) -> Result<Zeroizing<String>> {
    let file =
        File::open(path).with_context(|| format!("reading passphrase file {}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut line = Zeroizing::new(String::new());
    reader
        .read_line(&mut line)
        .with_context(|| format!("reading passphrase file {}", path.display()))?;
    Ok(Zeroizing::new(strip_line(&line).to_string()))
}
