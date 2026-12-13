//! Save of the hull contacts (`[sim collisions]`): the pairs of units touching. Nothing is
//! left out.

use opensh_save::persist::{join, parse_key};
use opensh_save::{DocSection, Persist, SaveError};

use super::Contacts;
use crate::state::UnitId;

impl Persist for Contacts {
    fn save(&self, s: &mut DocSection, key: &str) {
        s.set(&join(key, "pairs.n"), self.pairs.len());
        for (i, (a, b)) in self.pairs.iter().enumerate() {
            let k = join(key, &format!("pairs.{i}"));
            a.save(s, &join(&k, "a"));
            b.save(s, &join(&k, "b"));
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let n: usize = parse_key(s, &join(key, "pairs.n"))?;
        self.pairs.clear();
        for i in 0..n {
            let k = join(key, &format!("pairs.{i}"));
            let (mut a, mut b) = (UnitId(0), UnitId(0));
            a.load(s, &join(&k, "a"))?;
            b.load(s, &join(&k, "b"))?;
            self.pairs.push((a, b));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::UnitId;

    #[test]
    fn contacts_round_trip() {
        let mut a = Contacts::default();
        a.pairs.push((UnitId(0), UnitId(3)));
        let mut b = Contacts::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert!(b.touching(UnitId(3), UnitId(0)));
    }
}
