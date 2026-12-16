//! Environment variables read the one way: a path variable (`OPENSH_CONFIG`, `OPENSH_DATA`, ...)
//! and an on/off flag (`OPENSH_QUIET`, `OPENSH_FULL_DETAIL`).

use std::ffi::OsString;
use std::path::PathBuf;

/// The folder or file named by the variable `name`: `None` if it is unset or empty.
pub fn path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Whether the variable `name` is on: set, and not empty, `0`, `false`, `no` or `off` (any
/// case, blanks ignored).
pub fn flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| is_on_os(&v))
}

/// Whether a flag's text turns it on (the rule of [`flag`]).
pub fn is_on(value: &str) -> bool {
    let v = value.trim();
    !(v.is_empty()
        || ["0", "false", "no", "off"]
            .iter()
            .any(|o| v.eq_ignore_ascii_case(o)))
}

fn is_on_os(value: &OsString) -> bool {
    value.to_str().is_some_and(is_on)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_values() {
        assert!(is_on("1"));
        assert!(is_on("yes"));
        assert!(!is_on(""));
        assert!(!is_on("0"));
        assert!(!is_on(" False "));
        assert!(!flag("OPENSH_TEST_SURELY_UNSET_FLAG"));
        assert_eq!(path("OPENSH_TEST_SURELY_UNSET_PATH"), None);
    }
}
