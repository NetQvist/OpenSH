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
//! | `realism <spec>` | `--realism` |
//! | `fidelity <profile>` / `escorts <doctrine>` | `--fidelity`, `--escorts` |
//! | `switch <name>=on\|off` | `--switch` (repeatable) |
//! | `weather <levels>` | `--start-weather` |
//! | `start-hour <h>` | `--start-hour` |
//! | `wind <m/s> [heading]` | `--wind`, `--wind-heading` |
//! | `tune <file>` / `trace <file>` / `trace-every <s>` | `--tune`, `--trace`, `--trace-every` |
//! | anything else | a script entry (`--script` syntax, including `expect`) |
//!
//! Flags on the command line win over the file's settings (a `--switch` over the file's
//! setting of the same switch); a `--script` is appended to the file's entries.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

use opensh_sim::fidelity::{EscortDoctrine, Profile, SwitchSetting};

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
    /// The `realism` line (a `--realism` spec).
    pub realism: Option<String>,
    /// The `fidelity` line.
    pub fidelity: Option<Profile>,
    /// The `escorts` line.
    pub escorts: Option<EscortDoctrine>,
    /// The `switch` lines, in order.
    pub switches: Vec<SwitchSetting>,
    /// The `weather` line (a `--start-weather` preset or levels).
    pub weather: Option<String>,
    /// The `start-hour` line.
    pub start_hour: Option<u32>,
    /// The `wind` line: speed (m/s) and heading (degrees), if given.
    pub wind: Option<(f64, Option<f64>)>,
    /// The `tune` line.
    pub tune: Option<PathBuf>,
    /// The `trace` line.
    pub trace: Option<PathBuf>,
    /// The `trace-every` line.
    pub trace_every: Option<f64>,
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
                "realism" => {
                    let spec = setting(key)?;
                    crate::cli::parse_realism(spec, &Default::default())?;
                    once(&mut f.realism, key, spec.to_string())?;
                }
                "fidelity" => once(&mut f.fidelity, key, parse_word(setting(key)?)?)?,
                "escorts" => once(&mut f.escorts, key, parse_word(setting(key)?)?)?,
                "switch" => f.switches.push(parse_word(setting(key)?)?),
                "weather" => {
                    let levels = setting(key)?;
                    crate::sky::weather_levels(levels, 0.0)?;
                    once(&mut f.weather, key, levels.to_string())?;
                }
                "start-hour" => {
                    let h: u32 = setting(key)?.parse().context("bad hour")?;
                    if h > 23 {
                        bail!("the hour is 0 to 23");
                    }
                    once(&mut f.start_hour, key, h)?;
                }
                "wind" => once(&mut f.wind, key, parse_wind(setting(key)?)?)?,
                "tune" => once(&mut f.tune, key, PathBuf::from(setting(key)?))?,
                "trace" => once(&mut f.trace, key, PathBuf::from(setting(key)?))?,
                "trace-every" => {
                    let every: f64 = setting(key)?.parse().context("bad number")?;
                    if every.is_nan() || every <= 0.0 {
                        bail!("the interval must be positive");
                    }
                    once(&mut f.trace_every, key, every)?;
                }
                _ => f.script.push(line.to_string()),
            }
            Ok(())
        })();
        result.with_context(at)?;
    }
    if f.mission.is_some() && f.scenario.is_some() {
        bail!("`mission` and `scenario` are two ways to choose what runs");
    }
    if f.weather.is_some() && f.wind.is_some() {
        bail!("`weather` sets the wind too: give `weather` or `wind`");
    }
    Ok(f)
}

/// A value read by its `FromStr` (the fidelity words and switch settings).
fn parse_word<T: std::str::FromStr<Err = String>>(text: &str) -> Result<T> {
    text.parse().map_err(|e: String| anyhow!(e))
}

/// `wind <m/s> [heading]`.
fn parse_wind(text: &str) -> Result<(f64, Option<f64>)> {
    let mut words = text.split_whitespace();
    let speed: f64 = words
        .next()
        .context("no speed")?
        .parse()
        .context("bad speed")?;
    let heading = words
        .next()
        .map(|h| h.parse::<f64>().context("bad heading"))
        .transpose()?;
    if words.next().is_some() {
        bail!("expected <m/s> [heading]");
    }
    Ok((speed, heading))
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
        self.apply_settings(args, given);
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

    /// The run's settings (realism, fidelity, weather, hour, wind, tuning, trace) the
    /// command line did not give; the file's switches go before the command line's, so a
    /// `--switch` wins.
    fn apply_settings(&self, args: &mut Args, given: &dyn Fn(&str) -> bool) {
        fn fill<T: Clone>(slot: &mut Option<T>, file: &Option<T>, given: bool) {
            if !given && file.is_some() {
                slot.clone_from(file);
            }
        }
        fill(&mut args.realism, &self.realism, given("realism"));
        fill(&mut args.fidelity, &self.fidelity, given("fidelity"));
        fill(&mut args.escorts, &self.escorts, given("escorts"));
        let mut switches = self.switches.clone();
        switches.append(&mut args.switches);
        args.switches = switches;
        // The weather and the wind as one choice, as on the command line.
        if !given("start_weather") && !given("wind") && !given("wind_heading") {
            fill(&mut args.start_weather, &self.weather, false);
            if let Some((speed, heading)) = self.wind {
                args.wind = Some(speed);
                args.wind_heading = heading;
            }
        }
        fill(&mut args.start_hour, &self.start_hour, given("start_hour"));
        fill(&mut args.tune, &self.tune, given("tune"));
        fill(&mut args.trace, &self.trace, given("trace"));
        fill(
            &mut args.trace_every,
            &self.trace_every,
            given("trace_every"),
        );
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
