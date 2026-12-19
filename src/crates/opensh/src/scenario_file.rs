//! `--scenario-file <path.scn>`: a headless run and its checks in one text file
//! (`documentation/game/running.md`, "Scenario files").
//!
//! One setting or script entry per line, `#` starts a comment (at the start of a line or after
//! whitespace):
//!
//! | Line | Meaning |
//! |------|---------|
//! | `data stock\|oae\|gwx\|<path>` | a data root (`stock`, `oae`, `gwx` are `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`); repeat for layers |
//! | `mission <vpath>` / `scenario <name>` | what to run (`--mission` / `--scenario`) |
//! | `seconds <n>` / `seed <n>` / `dump-every <s>` | `--seconds`, `--seed`, `--dump-every` |
//! | anything else | a script entry (`--script` syntax, including `expect`) |
//!
//! Flags on the command line win over the file's settings; a `--script` is appended to the
//! file's entries.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

use crate::cli::Args;

/// A parsed scenario file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScenarioFile {
    /// The `data` lines, as written.
    pub data: Vec<String>,
    /// The `mission` line.
    pub mission: Option<String>,
    /// The `scenario` line.
    pub scenario: Option<String>,
    /// The `seconds` line.
    pub seconds: Option<f64>,
    /// The `seed` line.
    pub seed: Option<u64>,
    /// The `dump-every` line.
    pub dump_every: Option<f64>,
    /// The script entries, one per line.
    pub script: Vec<String>,
}

/// The line without its comment.
fn uncomment(line: &str) -> &str {
    let mut prev_space = true;
    for (i, c) in line.char_indices() {
        if c == '#' && prev_space {
            return line[..i].trim();
        }
        prev_space = c.is_whitespace();
    }
    line.trim()
}

fn once<T>(slot: &mut Option<T>, key: &str, value: T) -> Result<()> {
    if slot.replace(value).is_some() {
        bail!("`{key}` is given twice");
    }
    Ok(())
}

/// Parses the text of a scenario file.
pub fn parse(text: &str) -> Result<ScenarioFile> {
    let mut f = ScenarioFile::default();
    for (n, raw) in text.lines().enumerate() {
        let line = uncomment(raw);
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(k, v)| (k, v.trim()));
        let at = || format!("line {}: `{line}`", n + 1);
        let setting = |what: &str| -> Result<&str> {
            if value.is_empty() {
                Err(anyhow!("`{what}` needs a value"))
            } else {
                Ok(value)
            }
        };
        let result: Result<()> = (|| {
            match key {
                "data" => f.data.push(setting("data")?.to_string()),
                "mission" => once(&mut f.mission, key, setting(key)?.to_string())?,
                "scenario" => once(&mut f.scenario, key, setting(key)?.to_string())?,
                "seconds" => once(
                    &mut f.seconds,
                    key,
                    setting(key)?.parse().context("bad number")?,
                )?,
                "seed" => once(
                    &mut f.seed,
                    key,
                    setting(key)?.parse().context("bad number")?,
                )?,
                "dump-every" => once(
                    &mut f.dump_every,
                    key,
                    setting(key)?.parse().context("bad number")?,
                )?,
                _ => f.script.push(line.to_string()),
            }
            Ok(())
        })();
        result.with_context(at)?;
    }
    if f.mission.is_some() && f.scenario.is_some() {
        bail!("`mission` and `scenario` are two ways to choose what runs");
    }
    Ok(f)
}

/// The data root a `data` line names.
pub fn data_root(word: &str) -> Result<PathBuf> {
    let var = match word {
        "stock" => Some("OPENSH_DATA"),
        "oae" => Some("OPENSH_DATA_OAE"),
        "gwx" => Some("OPENSH_DATA_GWX"),
        _ => None,
    };
    match var {
        Some(var) => std::env::var_os(var)
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("`data {word}` needs the environment variable {var}")),
        None => Ok(PathBuf::from(word)),
    }
}

impl ScenarioFile {
    /// Fills the settings the command line did not give (`given` says whether a flag, by its
    /// long name, was on the command line).
    pub fn apply(self, args: &mut Args, given: &dyn Fn(&str) -> bool) -> Result<()> {
        if !given("data") {
            for d in &self.data {
                args.data.push(data_root(d)?);
            }
        }
        if !given("mission") && !given("scenario") {
            args.mission = self.mission;
            args.scenario = self.scenario;
        }
        if !given("seconds") && !given("ticks") {
            args.seconds = self.seconds;
        }
        if !given("seed")
            && let Some(seed) = self.seed
        {
            args.seed = seed;
        }
        if !given("dump_every") {
            args.dump_every = self.dump_every;
        }
        if !self.script.is_empty() {
            let mut script = self.script.join("\n");
            if let Some(extra) = args.script.take() {
                script.push('\n');
                script.push_str(&extra);
            }
            args.script = Some(script);
        }
        if args.ticks.is_none() && args.seconds.is_none() {
            bail!("no `seconds` in the scenario file or on the command line");
        }
        Ok(())
    }
}

/// Reads and applies the file named by `--scenario-file`.
pub fn load(path: &Path, args: &mut Args, given: &dyn Fn(&str) -> bool) -> Result<()> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading the scenario file {}", path.display()))?;
    parse(&text)
        .and_then(|f| f.apply(args, given))
        .with_context(|| format!("scenario file {}", path.display()))
}

#[cfg(test)]
mod tests;
