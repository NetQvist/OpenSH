//! Field-by-field save and load of running state (ADR 0021 point 5; `documentation/saves.md`,
//! "Saving a subsystem's state").
//!
//! A type that is saved implements [`Persist`]: it writes itself under a key into a
//! [`DocSection`] and reads itself back from there. A *leaf* (a number, a flag, a name, a
//! vector) is one `key=value` line; a *record* (a struct) writes each field under
//! `key.field`; a list writes `key.n` (its length) and its items under `key.0`, `key.1`, ….
//! So a subsystem's whole state becomes named lines such as
//! `rows.3.helm.ordered_depth=12.5`, never a memory image.
//!
//! - Numbers are written with Rust's shortest round-trip form (`f64` reads back bit for
//!   bit, `inf`, `-inf` and `NaN` included), so a loaded state continues exactly as the
//!   saved one did.
//! - Loading reads *into* an existing value: fields that are not saved (parameters a
//!   rebuilt scenario sets again, shared data tables) keep what the rebuild gave them. A
//!   list grows with `T::default()` items or is cut to the saved length, then its items load
//!   in place.
//! - A key the type needs that is missing is [`SaveError::Missing`] naming the section and
//!   the key; a value that does not parse is [`SaveError::Bad`]; keys nobody reads are
//!   ignored.
//!
//! Structs list their saved fields once with `persist_struct!` (in a module that
//! sees the
//! fields: the type's own module or a child module such as `<module>/save.rs`), with a
//! mode for fields of types without a `Default` and for keys older saves lack; unit-only
//! enums with `persist_enum!`; enums with data with `persist_variants!`
//! (the variant's
//! name under `key`, its fields under `key.<field>`); newtypes with
//! `persist_newtype!`.
//! Write [`Persist`] by hand only for what these cannot say (a format of its own, a check
//! against the rebuilt state).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::str::FromStr;
use std::sync::Arc;

use crate::{DocSection, SaveError};

/// `prefix.name`, or `name` at the top.
pub fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        let mut k = String::with_capacity(prefix.len() + 1 + name.len());
        k.push_str(prefix);
        k.push('.');
        k.push_str(name);
        k
    }
}

/// A value saved under a key of a [`DocSection`] (module docs).
pub trait Persist {
    /// True for types written as one `key=value` line (numbers, flags, names, vectors,
    /// unit-only enums); false for records and lists, which write `key.<sub>` lines.
    /// [`Option`] uses it to decide where its presence goes.
    const LEAF: bool = false;

    /// Writes the value under `key`.
    fn save(&self, s: &mut DocSection, key: &str);

    /// Reads the value from under `key` into `self` (fields not saved keep their value).
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError>;
}

/// The required raw value of `key`: [`SaveError::Missing`] when absent (an empty value is
/// returned as `""`).
pub fn raw<'a>(s: &'a DocSection, key: &str) -> Result<&'a str, SaveError> {
    s.get(key).ok_or_else(|| SaveError::Missing {
        section: s.name.clone(),
        key: key.to_string(),
    })
}

/// Parses the required value of `key`.
pub fn parse_key<T: FromStr>(s: &DocSection, key: &str) -> Result<T, SaveError> {
    let v = raw(s, key)?;
    v.trim().parse().map_err(|_| s.bad(key, v))
}

/// The list length under `key.n`. Each item takes at least one key of the section, so a
/// length beyond the section's key count is [`SaveError::Bad`] (an edited save cannot ask
/// for a huge allocation).
pub fn list_len(s: &DocSection, key: &str) -> Result<usize, SaveError> {
    let at = join(key, "n");
    let n: usize = parse_key(s, &at)?;
    if n > s.len() {
        return Err(s.bad(&at, raw(s, &at)?));
    }
    Ok(n)
}

macro_rules! leaf_from_str {
    ($($t:ty),*) => {$(
        impl Persist for $t {
            const LEAF: bool = true;
            fn save(&self, s: &mut DocSection, key: &str) {
                s.set(key, self);
            }
            fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
                *self = parse_key(s, key)?;
                Ok(())
            }
        }
    )*};
}

leaf_from_str!(
    f64, f32, u8, u16, u32, u64, usize, i8, i16, i32, i64, isize, char
);

impl Persist for bool {
    const LEAF: bool = true;
    fn save(&self, s: &mut DocSection, key: &str) {
        s.set(key, if *self { "1" } else { "0" });
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let v = raw(s, key)?;
        *self = match v.trim() {
            "1" | "true" | "yes" => true,
            "0" | "false" | "no" => false,
            _ => return Err(s.bad(key, v)),
        };
        Ok(())
    }
}

/// Strings are written as they are, with line breaks turned into spaces and the ends
/// trimmed (`clean_value`); names from the data never have either.
impl Persist for String {
    const LEAF: bool = true;
    fn save(&self, s: &mut DocSection, key: &str) {
        s.set(key, self);
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        *self = raw(s, key)?.to_string();
        Ok(())
    }
}

/// Shared names are written like a [`String`].
impl Persist for Arc<str> {
    const LEAF: bool = true;
    fn save(&self, s: &mut DocSection, key: &str) {
        s.set(key, &**self);
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        *self = raw(s, key)?.into();
        Ok(())
    }
}

/// `None` is an empty value under `key`; `Some` of a leaf is its value, `Some` of a record
/// writes `key=1` and the record's lines. (`Some` of an empty string reads back as `None`.)
impl<T: Persist + Default> Persist for Option<T> {
    const LEAF: bool = T::LEAF;
    fn save(&self, s: &mut DocSection, key: &str) {
        save_option(s, key, self);
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        if raw(s, presence_key(key))?.is_empty() {
            *self = None;
            return Ok(());
        }
        self.get_or_insert_with(T::default).load(s, key)
    }
}

impl<T: Persist + ?Sized> Persist for Box<T> {
    const LEAF: bool = T::LEAF;
    fn save(&self, s: &mut DocSection, key: &str) {
        (**self).save(s, key);
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        (**self).load(s, key)
    }
}

/// The length under `key.n`, the items under `key.<i>`.
impl<T: Persist + Default> Persist for Vec<T> {
    fn save(&self, s: &mut DocSection, key: &str) {
        save_items(s, key, self.iter());
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let n = list_len(s, key)?;
        self.truncate(n);
        self.resize_with(n, T::default);
        for (i, item) in self.iter_mut().enumerate() {
            item.load(s, &join(key, &i.to_string()))?;
        }
        Ok(())
    }
}

/// As [`Vec`].
impl<T: Persist + Default> Persist for VecDeque<T> {
    fn save(&self, s: &mut DocSection, key: &str) {
        save_items(s, key, self.iter());
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let n = list_len(s, key)?;
        self.truncate(n);
        self.resize_with(n, T::default);
        for (i, item) in self.iter_mut().enumerate() {
            item.load(s, &join(key, &i.to_string()))?;
        }
        Ok(())
    }
}

fn save_items<'a, T: Persist + 'a>(
    s: &mut DocSection,
    key: &str,
    items: impl ExactSizeIterator<Item = &'a T>,
) {
    s.set(&join(key, "n"), items.len());
    for (i, item) in items.enumerate() {
        item.save(s, &join(key, &i.to_string()));
    }
}

/// Writes a table whose rows the restored state already has (one row per unit, made at
/// spawn): the same text as a [`Vec`] (`key.n`, `key.<i>`), for row types without a
/// `Default`.
pub fn save_slice<T: Persist>(s: &mut DocSection, key: &str, items: &[T]) {
    save_items(s, key, items.iter());
}

/// Reads a table written by [`save_slice`] (or a [`Vec`]) into rows that exist already: the
/// saved length must equal the table's ([`SaveError::Restore`] otherwise); each row loads
/// in place.
pub fn load_slice<T: Persist>(s: &DocSection, key: &str, items: &mut [T]) -> Result<(), SaveError> {
    let n: usize = parse_key(s, &join(key, "n"))?;
    if n != items.len() {
        return Err(SaveError::Restore(format!(
            "[{}] `{key}` has {n} rows, the scenario {}",
            s.name,
            items.len()
        )));
    }
    for (i, item) in items.iter_mut().enumerate() {
        item.load(s, &join(key, &i.to_string()))?;
    }
    Ok(())
}

/// Where an [`Option`] keeps its presence: `key` itself, or `present` for an option that is
/// a whole section (`key` empty).
fn presence_key(key: &str) -> &str {
    if key.is_empty() { "present" } else { key }
}

/// Reads an [`Option`] of a type without a `Default`: `make` builds the value a saved
/// `Some` loads into when the slot is `None`.
pub fn load_option_with<T: Persist>(
    s: &DocSection,
    key: &str,
    slot: &mut Option<T>,
    make: impl FnOnce() -> T,
) -> Result<(), SaveError> {
    if raw(s, presence_key(key))?.is_empty() {
        *slot = None;
        return Ok(());
    }
    slot.get_or_insert_with(make).load(s, key)
}

/// Reads a list of a type without a `Default` (the text of `Vec<T>`): cut to the saved
/// length or grown with `make()`, then each item loads in place.
pub fn load_vec_with<T: Persist>(
    s: &DocSection,
    key: &str,
    items: &mut Vec<T>,
    mut make: impl FnMut() -> T,
) -> Result<(), SaveError> {
    let n = list_len(s, key)?;
    items.truncate(n);
    items.resize_with(n, &mut make);
    for (i, item) in items.iter_mut().enumerate() {
        item.load(s, &join(key, &i.to_string()))?;
    }
    Ok(())
}

/// A new `T` loaded from under `key` (`persist_variants!` builds variants' fields
/// so).
pub fn load_new<T: Persist + Default>(s: &DocSection, key: &str) -> Result<T, SaveError> {
    let mut v = T::default();
    v.load(s, key)?;
    Ok(v)
}

/// Writes an [`Option`] of a type without a `Default` (the text of `Option<T>`).
pub fn save_option<T: Persist>(s: &mut DocSection, key: &str, slot: &Option<T>) {
    match slot {
        None => {
            s.set(presence_key(key), "");
        }
        Some(v) => {
            if !T::LEAF || key.is_empty() {
                s.set(presence_key(key), "1");
            }
            v.save(s, key);
        }
    }
}

/// The items under `key.<i>` (the length is the type's).
impl<T: Persist, const N: usize> Persist for [T; N] {
    fn save(&self, s: &mut DocSection, key: &str) {
        for (i, item) in self.iter().enumerate() {
            item.save(s, &join(key, &i.to_string()));
        }
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        for (i, item) in self.iter_mut().enumerate() {
            item.load(s, &join(key, &i.to_string()))?;
        }
        Ok(())
    }
}

macro_rules! persist_tuple {
    ($(($($n:tt $t:ident),+)),*) => {$(
        /// The parts under `key.0`, `key.1`, ….
        impl<$($t: Persist),+> Persist for ($($t,)+) {
            fn save(&self, s: &mut DocSection, key: &str) {
                $( self.$n.save(s, &join(key, stringify!($n))); )+
            }
            fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
                $( self.$n.load(s, &join(key, stringify!($n)))?; )+
                Ok(())
            }
        }
    )*};
}

persist_tuple!((0 A, 1 B), (0 A, 1 B, 2 C), (0 A, 1 B, 2 C, 3 D));

/// The count under `key.n`, entry `i` as `key.<i>.k` and `key.<i>.v`, in key order.
impl<K, V> Persist for BTreeMap<K, V>
where
    K: Persist + Default + Ord,
    V: Persist + Default,
{
    fn save(&self, s: &mut DocSection, key: &str) {
        s.set(&join(key, "n"), self.len());
        for (i, (k, v)) in self.iter().enumerate() {
            let at = join(key, &i.to_string());
            k.save(s, &join(&at, "k"));
            v.save(s, &join(&at, "v"));
        }
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let n = list_len(s, key)?;
        let mut old = std::mem::take(self);
        for i in 0..n {
            let at = join(key, &i.to_string());
            let mut k = K::default();
            k.load(s, &join(&at, "k"))?;
            let mut v = old.remove(&k).unwrap_or_default();
            v.load(s, &join(&at, "v"))?;
            self.insert(k, v);
        }
        Ok(())
    }
}

/// As [`BTreeMap`], the entries in key order (so the text does not depend on the hasher).
impl<K, V, S> Persist for HashMap<K, V, S>
where
    K: Persist + Default + Ord + std::hash::Hash + Clone,
    V: Persist + Default,
    S: std::hash::BuildHasher,
{
    fn save(&self, s: &mut DocSection, key: &str) {
        let mut keys: Vec<&K> = self.keys().collect();
        keys.sort();
        s.set(&join(key, "n"), keys.len());
        for (i, k) in keys.into_iter().enumerate() {
            let at = join(key, &i.to_string());
            k.save(s, &join(&at, "k"));
            self[k].save(s, &join(&at, "v"));
        }
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let n = list_len(s, key)?;
        let mut old: Vec<(K, V)> = self.drain().collect();
        for i in 0..n {
            let at = join(key, &i.to_string());
            let mut k = K::default();
            k.load(s, &join(&at, "k"))?;
            let mut v = match old.iter().position(|(o, _)| *o == k) {
                Some(j) => old.swap_remove(j).1,
                None => V::default(),
            };
            v.load(s, &join(&at, "v"))?;
            self.insert(k, v);
        }
        Ok(())
    }
}

/// Reads `n` comma-separated numbers.
fn numbers<const N: usize>(s: &DocSection, key: &str) -> Result<[f64; N], SaveError> {
    let v = raw(s, key)?;
    let mut out = [0.0; N];
    let mut parts = v.split(',');
    for slot in &mut out {
        *slot = parts
            .next()
            .and_then(|p| p.trim().parse().ok())
            .ok_or_else(|| s.bad(key, v))?;
    }
    if parts.next().is_some() {
        return Err(s.bad(key, v));
    }
    Ok(out)
}

macro_rules! persist_glam {
    ($t:ty, $n:literal, $scalar:ty, [$($c:ident),+]) => {
        /// One line, the components comma-separated.
        impl Persist for $t {
            const LEAF: bool = true;
            fn save(&self, s: &mut DocSection, key: &str) {
                let parts: [String; $n] = [$(self.$c.to_string()),+];
                s.set(key, parts.join(","));
            }
            fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
                let v = numbers::<$n>(s, key)?;
                let mut i = 0;
                $( self.$c = v[i] as $scalar; i += 1; )+
                let _ = i;
                Ok(())
            }
        }
    };
}

persist_glam!(glam::DVec2, 2, f64, [x, y]);
persist_glam!(glam::DVec3, 3, f64, [x, y, z]);
persist_glam!(glam::Vec2, 2, f32, [x, y]);
persist_glam!(glam::Vec3, 3, f32, [x, y, z]);

/// A map position: its metres on one line, as [`glam::DVec3`].
impl Persist for opensh_core::coords::WorldPos {
    const LEAF: bool = true;
    fn save(&self, s: &mut DocSection, key: &str) {
        self.0.save(s, key);
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.0.load(s, key)
    }
}
persist_glam!(glam::DQuat, 4, f64, [x, y, z, w]);
persist_glam!(glam::Quat, 4, f32, [x, y, z, w]);

/// Implements [`Persist`] for a struct by listing the fields that are saved, each under
/// `key.<field>` (or `key.<name>` with `field as "name"`), in the listed order. Fields
/// that are not saved (derived from the data, caches, scratch) are named in a
/// `[skip: a, b]` list after the braces and keep the value the rebuilt state gave them.
/// Every field must be in one of the two lists: the macro destructures the struct
/// exhaustively, so a new field fails to compile until it is classified. Invoke it where
/// the fields are visible.
///
/// A field may carry a mode in brackets after it (the text stays that of the plain type):
/// - `[option make]`: an `Option<T>` of a `T` without a `Default`; a saved `Some` loads
///   into `make` ([`save_option`], [`load_option_with`]).
/// - `[vec make]`: a `Vec<T>` of a `T` without a `Default`, grown with `make`
///   ([`load_vec_with`]).
/// - `[rows]`: a table whose rows the rebuilt state has; the saved length must match
///   ([`save_slice`], [`load_slice`]).
/// - `[if_saved]` / `[if_saved "sub"]`: loaded only when the save has `key.<field>` (or
///   `key.<field>.sub`, for a record or list); saves from before the field lack it and
///   it keeps its rebuilt value.
///
/// ```
/// #[derive(Debug, Default)]
/// struct Helm { course: Option<f64>, depth: f64, cache: u32 }
/// opensh_save::persist_struct!(Helm { course, depth as "Depth" } [skip: cache]);
/// ```
#[macro_export]
macro_rules! persist_struct {
    ($ty:ty { $($field:ident $(as $name:literal)? $([$($mode:tt)*])?),* $(,)? }
        $([skip: $($skip:ident),* $(,)?])?) => {
        impl $crate::Persist for $ty {
            fn save(&self, s: &mut $crate::DocSection, key: &str) {
                // Exhaustive on purpose: every field is saved or skipped by name.
                let Self { $($field: _,)* $($($skip: _,)*)? } = self;
                $( $crate::persist_struct!(
                    @save s,
                    &$crate::persist::join(key, $crate::persist_struct!(@name $field $($name)?)),
                    &self.$field,
                    $($($mode)*)?
                ); )*
            }
            fn load(
                &mut self,
                s: &$crate::DocSection,
                key: &str,
            ) -> ::std::result::Result<(), $crate::SaveError> {
                $( $crate::persist_struct!(
                    @load s,
                    &$crate::persist::join(key, $crate::persist_struct!(@name $field $($name)?)),
                    &mut self.$field,
                    $($($mode)*)?
                ); )*
                Ok(())
            }
        }
    };
    (@name $field:ident) => { stringify!($field) };
    (@name $field:ident $name:literal) => { $name };
    (@save $s:ident, $k:expr, $v:expr, $(if_saved $($probe:literal)?)?) => {
        $crate::Persist::save($v, $s, $k)
    };
    (@save $s:ident, $k:expr, $v:expr, option $make:expr) => {
        $crate::persist::save_option($s, $k, $v)
    };
    (@save $s:ident, $k:expr, $v:expr, vec $make:expr) => {
        $crate::persist::save_slice($s, $k, $v)
    };
    (@save $s:ident, $k:expr, $v:expr, rows) => {
        $crate::persist::save_slice($s, $k, $v)
    };
    (@load $s:ident, $k:expr, $v:expr,) => {
        $crate::Persist::load($v, $s, $k)?
    };
    (@load $s:ident, $k:expr, $v:expr, option $make:expr) => {
        $crate::persist::load_option_with($s, $k, $v, || $make)?
    };
    (@load $s:ident, $k:expr, $v:expr, vec $make:expr) => {
        $crate::persist::load_vec_with($s, $k, $v, || $make)?
    };
    (@load $s:ident, $k:expr, $v:expr, rows) => {
        $crate::persist::load_slice($s, $k, $v)?
    };
    (@load $s:ident, $k:expr, $v:expr, if_saved) => {{
        let k: &str = $k;
        if $s.get(k).is_some() {
            $crate::Persist::load($v, $s, k)?;
        }
    }};
    (@load $s:ident, $k:expr, $v:expr, if_saved $probe:literal) => {{
        let k: &str = $k;
        if $s.get(&$crate::persist::join(k, $probe)).is_some() {
            $crate::Persist::load($v, $s, k)?;
        }
    }};
}

/// Implements [`Persist`] for a unit-only enum as a leaf: the variant's name (or the given
/// `as "name"`), so reordering the variants does not change saves.
///
/// ```
/// #[derive(Debug, Default, Clone, Copy, PartialEq)]
/// enum Gear { #[default] Stop, Ahead, Astern }
/// opensh_save::persist_enum!(Gear { Stop, Ahead as "ahead", Astern });
/// ```
#[macro_export]
macro_rules! persist_enum {
    ($ty:ty { $($variant:ident $(as $name:literal)?),* $(,)? }) => {
        impl $crate::Persist for $ty {
            const LEAF: bool = true;
            fn save(&self, s: &mut $crate::DocSection, key: &str) {
                let name = match self {
                    $( Self::$variant => $crate::persist_struct!(@name $variant $($name)?), )*
                };
                s.set(key, name);
            }
            fn load(
                &mut self,
                s: &$crate::DocSection,
                key: &str,
            ) -> ::std::result::Result<(), $crate::SaveError> {
                let v = $crate::persist::raw(s, key)?;
                $( if v == $crate::persist_struct!(@name $variant $($name)?) {
                    *self = Self::$variant;
                    return Ok(());
                } )*
                Err(s.bad(key, v))
            }
        }
    };
}

/// Implements [`Persist`] for an enum whose variants may carry named fields: the variant's
/// name (or the given `as "name"`) under `key`, each field of the variant under
/// `key.<field>` (field types need a `Default` to load into). A record, not a leaf.
///
/// ```
/// #[derive(Debug, Default, Clone, PartialEq)]
/// enum Course { #[default] Straight, Turn { rate: f64, left: bool } }
/// opensh_save::persist_variants!(Course { Straight as "straight", Turn { rate, left } as "turn" });
/// ```
#[macro_export]
macro_rules! persist_variants {
    ($ty:ty { $($variant:ident $({ $($field:ident),* $(,)? })? $(as $name:literal)?),* $(,)? }) => {
        impl $crate::Persist for $ty {
            fn save(&self, s: &mut $crate::DocSection, key: &str) {
                match self {
                    $( Self::$variant $({ $($field),* })? => {
                        s.set(key, $crate::persist_struct!(@name $variant $($name)?));
                        $($( $crate::Persist::save(
                            $field,
                            s,
                            &$crate::persist::join(key, stringify!($field)),
                        ); )*)?
                    } )*
                }
            }
            fn load(
                &mut self,
                s: &$crate::DocSection,
                key: &str,
            ) -> ::std::result::Result<(), $crate::SaveError> {
                let v = $crate::persist::raw(s, key)?;
                $( if v == $crate::persist_struct!(@name $variant $($name)?) {
                    *self = Self::$variant $({ $(
                        $field: $crate::persist::load_new(
                            s,
                            &$crate::persist::join(key, stringify!($field)),
                        )?,
                    )* })?;
                    return Ok(());
                } )*
                Err(s.bad(key, v))
            }
        }
    };
}

/// Implements [`Persist`] for a one-field tuple struct (`struct Tick(pub u64)`) as its
/// field (a leaf if the field is one).
#[macro_export]
macro_rules! persist_newtype {
    ($($ty:ty),* $(,)?) => {$(
        impl $crate::Persist for $ty {
            const LEAF: bool = true;
            fn save(&self, s: &mut $crate::DocSection, key: &str) {
                $crate::Persist::save(&self.0, s, key);
            }
            fn load(
                &mut self,
                s: &$crate::DocSection,
                key: &str,
            ) -> ::std::result::Result<(), $crate::SaveError> {
                $crate::Persist::load(&mut self.0, s, key)
            }
        }
    )*};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, Clone, PartialEq)]
    struct Inner {
        a: f64,
        list: Vec<u32>,
    }
    persist_struct!(Inner { a, list });

    #[derive(Debug, Default, Clone, Copy, PartialEq)]
    enum Mode {
        #[default]
        Idle,
        Run,
    }
    persist_enum!(Mode { Idle, Run as "running" });

    #[derive(Debug, Default, Clone, Copy, PartialEq)]
    struct Id(u32);
    persist_newtype!(Id);

    #[derive(Debug, Default, Clone, PartialEq)]
    struct Outer {
        x: f64,
        flag: bool,
        name: String,
        inner: Inner,
        maybe: Option<Inner>,
        none: Option<f64>,
        some: Option<f64>,
        mode: Mode,
        id: Id,
        pos: glam::DVec3,
        pair: (u8, i64),
        map: BTreeMap<String, f32>,
        hash: HashMap<u32, f64>,
        arr: [f64; 3],
        cache: u32,
    }
    persist_struct!(Outer {
        x,
        flag,
        name as "Name",
        inner,
        maybe,
        none,
        some,
        mode,
        id,
        pos,
        pair,
        map,
        hash,
        arr,
    } [skip: cache]);

    fn sample() -> Outer {
        Outer {
            x: 0.1 + 0.2,
            flag: true,
            name: "Type VIIC".into(),
            inner: Inner {
                a: f64::NEG_INFINITY,
                list: vec![3, 1, 4],
            },
            maybe: Some(Inner {
                a: -0.0,
                list: vec![],
            }),
            none: None,
            some: Some(1e-300),
            mode: Mode::Run,
            id: Id(7),
            pos: glam::DVec3::new(1.0 / 3.0, -2.5, 1e12),
            pair: (255, -9),
            map: [("b".to_string(), 0.5), ("a".to_string(), f32::MAX)].into(),
            hash: [(9, 1.5), (2, f64::NAN)].into(),
            arr: [1.0, 2.0, std::f64::consts::PI],
            cache: 99,
        }
    }

    #[test]
    fn round_trip_is_exact() {
        let v = sample();
        let mut s = DocSection::new("sim test");
        v.save(&mut s, "");
        assert_eq!(s.get("Name"), Some("Type VIIC"));
        assert_eq!(s.get("mode"), Some("running"));
        assert_eq!(s.get("inner.list.n"), Some("3"));
        assert_eq!(s.get("maybe"), Some("1"));
        assert_eq!(s.get("none"), Some(""));
        // Through text and back.
        let mut doc = crate::SaveDoc::new();
        doc.push_section(s);
        let doc = crate::SaveDoc::parse(&doc.to_text());
        let mut back = Outer {
            cache: 5,
            inner: Inner {
                a: 0.0,
                list: vec![9; 10],
            },
            ..Outer::default()
        };
        back.load(doc.section("sim test").unwrap(), "").unwrap();
        assert_eq!(back.x.to_bits(), v.x.to_bits());
        assert_eq!(
            back.maybe.as_ref().unwrap().a.to_bits(),
            (-0.0f64).to_bits()
        );
        assert!(back.hash[&2].is_nan());
        assert_eq!(back.cache, 5, "unsaved fields keep their value");
        let mut expect = v.clone();
        expect.cache = 5;
        expect.hash.remove(&2);
        back.hash.remove(&2);
        assert_eq!(back, expect);
    }

    #[test]
    fn missing_and_bad_values_are_named() {
        let mut s = DocSection::new("sim test");
        sample().save(&mut s, "");
        s.remove("inner.a");
        let mut back = Outer::default();
        let e = back.load(&s, "").unwrap_err().to_string();
        assert_eq!(e, "save: missing `inner.a` in [sim test]");
        let mut s = DocSection::new("sim test");
        sample().save(&mut s, "");
        s.set("mode", "flying");
        let e = back.load(&s, "").unwrap_err().to_string();
        assert_eq!(e, "save: bad value `flying` for `mode` in [sim test]");
    }

    #[derive(Debug, Default, Clone, PartialEq)]
    enum Course {
        #[default]
        Straight,
        Turn {
            rate: f64,
            left: bool,
        },
    }
    persist_variants!(Course {
        Straight as "straight",
        Turn { rate, left } as "turn",
    });

    /// No `Default`.
    #[derive(Debug, Clone, Copy, PartialEq)]
    struct Unit(u32);
    persist_newtype!(Unit);

    #[derive(Debug, Default, Clone, PartialEq)]
    struct Modes {
        target: Option<Unit>,
        seen: Vec<Unit>,
        rows: Vec<u8>,
        later: f64,
        list: Vec<u8>,
        course: Course,
    }
    persist_struct!(Modes {
        target [option Unit(0)],
        seen [vec Unit(0)],
        rows [rows],
        later [if_saved],
        list [if_saved "n"],
        course,
    });

    #[test]
    fn field_modes_and_variants() {
        let a = Modes {
            target: Some(Unit(4)),
            seen: vec![Unit(1), Unit(2)],
            rows: vec![5, 6],
            later: 2.5,
            list: vec![1],
            course: Course::Turn {
                rate: 0.25,
                left: true,
            },
        };
        let mut s = DocSection::new("t");
        a.save(&mut s, "");
        assert_eq!(s.get("target"), Some("4"));
        assert_eq!(s.get("seen.n"), Some("2"));
        assert_eq!(s.get("course"), Some("turn"));
        assert_eq!(s.get("course.rate"), Some("0.25"));
        let mut b = Modes {
            rows: vec![0, 0],
            ..Modes::default()
        };
        b.load(&s, "").unwrap();
        assert_eq!(b, a);
        // Older saves without the late fields: they keep their values.
        s.remove("later");
        s.remove("list.n");
        let mut c = Modes {
            rows: vec![0, 0],
            later: 9.0,
            list: vec![7, 7],
            ..Modes::default()
        };
        c.load(&s, "").unwrap();
        assert_eq!((c.later, c.list), (9.0, vec![7, 7]));
        // The rebuilt table must have the saved rows.
        let mut d = Modes::default();
        assert!(d.load(&s, "").is_err());
        let mut s = DocSection::new("t");
        Course::Straight.save(&mut s, "c");
        assert_eq!(s.len(), 1);
        let mut back = Course::Turn {
            rate: 1.0,
            left: false,
        };
        back.load(&s, "c").unwrap();
        assert_eq!(back, Course::Straight);
    }

    #[test]
    fn lists_shrink_and_grow() {
        let mut s = DocSection::new("t");
        vec![1u32, 2].save(&mut s, "v");
        let mut back = vec![7u32; 5];
        back.load(&s, "v").unwrap();
        assert_eq!(back, vec![1, 2]);
        let mut back: Vec<u32> = Vec::new();
        back.load(&s, "v").unwrap();
        assert_eq!(back, vec![1, 2]);
    }

    #[test]
    fn huge_list_lengths_are_refused() {
        let mut s = DocSection::new("t");
        vec![1u32, 2].save(&mut s, "v");
        s.set("v.n", usize::MAX);
        let mut back: Vec<u32> = Vec::new();
        let e = back.load(&s, "v").unwrap_err().to_string();
        assert!(e.starts_with("save: bad value"), "{e}");
        let e = load_vec_with(&s, "v", &mut Vec::<Unit>::new(), || Unit(0)).unwrap_err();
        assert!(e.to_string().starts_with("save: bad value"), "{e}");
        assert!(back.is_empty());
    }

    #[test]
    fn shared_names_save_like_strings() {
        let mut a = DocSection::new("t");
        let mut b = DocSection::new("t");
        Arc::<str>::from("Type271").save(&mut a, "n");
        String::from("Type271").save(&mut b, "n");
        assert_eq!(a.get("n"), b.get("n"));
        let mut back: Arc<str> = "".into();
        back.load(&a, "n").unwrap();
        assert_eq!(&*back, "Type271");
    }
}
