//! Quiet mode for automated runs (`documentation/game/running.md`, "Quiet mode"): the
//! window is created invisible and unfocused, sound goes to a null output, no cursor grab
//! and no full screen. Set by `OPENSH_QUIET=1` or a program's `--quiet` flag.

/// The environment variable that turns quiet mode on.
pub const ENV: &str = "OPENSH_QUIET";

/// Whether `OPENSH_QUIET` asks for quiet mode: set and not empty, `0`, `false`, `no` or
/// `off`.
pub fn from_env() -> bool {
    crate::env::flag(ENV)
}

/// Whether a value of `OPENSH_QUIET` turns quiet mode on.
pub fn is_on(value: &str) -> bool {
    crate::env::is_on(value)
}

#[cfg(test)]
mod tests {
    use super::is_on;

    #[test]
    fn values() {
        assert!(is_on("1"));
        assert!(is_on("yes"));
        assert!(!is_on(""));
        assert!(!is_on("0"));
        assert!(!is_on(" False "));
    }
}
