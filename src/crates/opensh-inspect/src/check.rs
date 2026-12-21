//! `opensh-inspect check`: the data checker for modders (`documentation/game/data-checker.md`).
//!
//! Walks the layered data with the VFS and the readers OpenSH itself uses (the shared INI
//! dialect, the mission parser, the unit and land catalogues, the air-group reader, the
//! scene and controller decoders, the texture resolver, the library index, the music
//! reader) and reports what would go wrong or read differently:
//! - [`refs`]: names the data uses that resolve to nothing;
//! - [`ranges`]: values out of their sensible range;
//! - [`portability`]: values OpenSH reads as written that a stricter reader may read
//!   differently;
//! - [`packs`]: malformed records and what OpenSH recovers of them;
//! - [`overrides`]: what each mod layer replaces.
//!
//! Each rule is a pure function over loaded data (testable on its own); [`walk`] reads the
//! files and hands each rule what it needs. A [`Finding`] carries its [`Rule`], whose
//! [`Level`] is fixed per rule; [`Report::exit_code`] turns the worst level into the
//! command's exit code.

use std::collections::BTreeMap;
use std::fmt;

use opensh_vfs::Vfs;

pub mod overrides;
pub mod packs;
pub mod portability;
pub mod ranges;
pub mod refs;
mod walk;

#[cfg(test)]
mod tests;

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Worth knowing; OpenSH reads it as intended (no effect on the exit code).
    Info,
    /// Probably not what the author meant, or read differently elsewhere; OpenSH copes.
    Warning,
    /// The data is broken: something it names is missing or a value cannot work.
    Error,
}

impl Level {
    /// The word printed for the level.
    pub fn word(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word())
    }
}

/// The rule groups (one module each).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Broken references ([`refs`]).
    References,
    /// Out-of-range values ([`ranges`]).
    Ranges,
    /// Portability warnings ([`portability`]).
    Portability,
    /// Pack malformations ([`packs`]).
    Packs,
    /// Layer overrides ([`overrides`]).
    Overrides,
}

/// One check: its id (printed), level and group.
#[derive(Debug, PartialEq, Eq)]
pub struct Rule {
    /// Printed id, `<group>-<what>` (`ref-mission-class`).
    pub id: &'static str,
    /// The level of every finding of the rule.
    pub level: Level,
    /// The group.
    pub group: Group,
    /// One line for the rule list (`check --rules`) and the documentation.
    pub summary: &'static str,
}

/// One thing the checker found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The rule that found it.
    pub rule: &'static Rule,
    /// Virtual path of the file (as the data spells it).
    pub path: String,
    /// 1-based line, for text files when known.
    pub line: Option<usize>,
    /// What is wrong and how OpenSH reads it.
    pub message: String,
}

impl Finding {
    /// A finding of `rule` in `path`.
    pub fn new(rule: &'static Rule, path: &str, message: impl Into<String>) -> Self {
        Finding {
            rule,
            path: path.to_string(),
            line: None,
            message: message.into(),
        }
    }

    /// The same finding at `line` (1-based).
    pub fn at(mut self, line: usize) -> Self {
        self.line = Some(line);
        self
    }

    /// The finding's level, `strict` turning warnings into errors.
    pub fn level(&self, strict: bool) -> Level {
        match self.rule.level {
            Level::Warning if strict => Level::Error,
            l => l,
        }
    }

    /// `path[:line]`.
    pub fn location(&self) -> String {
        match self.line {
            Some(l) => format!("{}:{l}", self.path),
            None => self.path.clone(),
        }
    }
}

/// Every rule, by group (the order of `check --rules` and of the documentation).
pub fn rules() -> Vec<&'static Rule> {
    let mut all: Vec<&'static Rule> = Vec::new();
    all.extend(refs::RULES);
    all.extend(ranges::RULES);
    all.extend(portability::RULES);
    all.extend(packs::RULES);
    all.extend(overrides::RULES);
    all
}

/// Exit code: the data was checked and only information was found.
pub const EXIT_CLEAN: i32 = 0;
/// Exit code: warnings (and no errors).
pub const EXIT_WARNINGS: i32 = 1;
/// Exit code: errors.
pub const EXIT_ERRORS: i32 = 2;
/// Exit code: the data could not be opened.
pub const EXIT_NO_DATA: i32 = 3;

/// The findings of one run, in a stable order (path, line, rule, message).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// The findings.
    pub findings: Vec<Finding>,
}

impl Report {
    /// The `findings`, sorted and without repeats.
    pub fn new(mut findings: Vec<Finding>) -> Self {
        findings.sort_by(|a, b| {
            (a.path.to_lowercase(), a.line, a.rule.id, &a.message).cmp(&(
                b.path.to_lowercase(),
                b.line,
                b.rule.id,
                &b.message,
            ))
        });
        findings.dedup();
        Report { findings }
    }

    /// The worst level found (`None` when nothing was found).
    pub fn worst(&self, strict: bool) -> Option<Level> {
        self.findings.iter().map(|f| f.level(strict)).max()
    }

    /// The command's exit code: [`EXIT_CLEAN`], [`EXIT_WARNINGS`] or [`EXIT_ERRORS`].
    pub fn exit_code(&self, strict: bool) -> i32 {
        match self.worst(strict) {
            Some(Level::Error) => EXIT_ERRORS,
            Some(Level::Warning) => EXIT_WARNINGS,
            _ => EXIT_CLEAN,
        }
    }

    /// Findings per rule id, in id order.
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for f in &self.findings {
            *counts.entry(f.rule.id).or_default() += 1;
        }
        counts
    }

    /// The findings as text, one per line: `level  path[:line]  rule  message`.
    pub fn text(&self, strict: bool) -> String {
        let mut out = String::new();
        for f in &self.findings {
            out += &format!(
                "{}  {}  {}  {}\n",
                f.level(strict),
                f.location(),
                f.rule.id,
                f.message
            );
        }
        out
    }

    /// One summary line: counts per level.
    pub fn summary(&self, strict: bool) -> String {
        let count = |l: Level| {
            self.findings
                .iter()
                .filter(|f| f.level(strict) == l)
                .count()
        };
        format!(
            "{} errors, {} warnings, {} info",
            count(Level::Error),
            count(Level::Warning),
            count(Level::Info)
        )
    }

    /// The findings as JSON: `{"exit": n, "counts": {rule: n}, "findings": [{level, path,
    /// line, rule, message}]}`.
    pub fn json(&self, strict: bool) -> serde_json::Value {
        let findings: Vec<serde_json::Value> = self
            .findings
            .iter()
            .map(|f| {
                serde_json::json!({
                    "level": f.level(strict).word(),
                    "path": f.path,
                    "line": f.line,
                    "rule": f.rule.id,
                    "message": f.message,
                })
            })
            .collect();
        serde_json::json!({
            "exit": self.exit_code(strict),
            "counts": self.counts(),
            "findings": findings,
        })
    }
}

/// Runs every rule over the data of `vfs` (all its layers).
pub fn run(vfs: &Vfs) -> Report {
    Report::new(walk::all(vfs))
}
