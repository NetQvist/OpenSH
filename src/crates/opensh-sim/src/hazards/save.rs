//! Save of the hazards (`[sim hazards]`): the minefields and nets (the rebuild adds them
//! again, but a campaign's set depends on the date and is saved to be sure), the mines set
//! off, the boats held by nets, the lifeboats and men in the water and the ships that put
//! theirs out, and the tally of each sunk ship's lifeboats (older saves: rebuilt from the
//! boats afloat).
//!
//! Left out: `config` (the data's sizes and records; the rebuild loads them) and the
//! mines set off this tick (`blasts`: the damage model used them in the same tick).

use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::{
    Field, FieldKind, FieldOwner, FieldPoint, HazardState, Survivor, SurvivorKind, SurvivorTally,
};

persist_enum!(FieldKind { Mines, Net });
persist_enum!(FieldOwner {
    Unknown,
    Axis,
    Allies,
    Neutral
});
persist_enum!(SurvivorKind { Lifeboat, Swimmer });
persist_struct!(FieldPoint {
    position,
    half_width
});
persist_struct!(Field {
    name,
    kind,
    owner,
    points,
    density,
    depth_top,
    depth_bottom,
    height,
    from,
    until
});
persist_struct!(SurvivorTally {
    ship,
    launched,
    rescued,
    gone
});
persist_struct!(Survivor {
    kind,
    ship,
    position,
    heading,
    push,
    since,
    variant,
    index
});

impl Persist for HazardState {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.fields.save(s, &join(key, "fields"));
        self.detonated.save(s, &join(key, "detonated"));
        self.net_contacts.save(s, &join(key, "net_contacts"));
        self.survivors.save(s, &join(key, "survivors"));
        self.launched.save(s, &join(key, "launched"));
        self.tally.save(s, &join(key, "tally"));
        self.passing.save(s, &join(key, "passing"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.fields.load(s, &join(key, "fields"))?;
        self.cache = super::FieldCache::default();
        self.detonated.load(s, &join(key, "detonated"))?;
        self.net_contacts.load(s, &join(key, "net_contacts"))?;
        self.survivors.load(s, &join(key, "survivors"))?;
        self.launched.load(s, &join(key, "launched"))?;
        // Older saves: nobody passing a field.
        self.passing.clear();
        let passing = join(key, "passing");
        if s.get(&join(&passing, "n")).is_some() {
            self.passing.load(s, &passing)?;
        }
        let tally = join(key, "tally");
        if s.get(&join(&tally, "n")).is_some() {
            self.tally.load(s, &tally)?;
        } else {
            // Saved before the tally was kept: count the boats still afloat.
            self.tally = super::survivors::tally_from(&self.survivors);
        }
        Ok(())
    }
}
