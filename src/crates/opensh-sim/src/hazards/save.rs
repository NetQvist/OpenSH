//! Save of the hazards (`sim.hazards`): the minefields and nets (the rebuild adds them
//! again, but a campaign's set depends on the date and is saved to be sure), the mines set
//! off, the boats held by nets, the lifeboats and men in the water and the ships that put
//! theirs out, and the tally of each sunk ship's lifeboats; the keys of the explosive
//! objects that went off (a save without them: every object stands).
//!
//! Left out: `config` (the data's sizes and records; the rebuild loads them), the explosive
//! objects standing (the rebuild places them again; those gone are then taken out) and the
//! mines and objects set off this tick (`blasts`, `explosive_blasts`: used in the same
//! tick).

use serde::{Deserialize, Serialize};

use super::{Field, HazardState, Survivor, SurvivorTally};

/// The hazards as saved.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedHazards {
    fields: Vec<Field>,
    detonated: Vec<(u32, u64)>,
    net_contacts: Vec<(u32, u32)>,
    survivors: Vec<Survivor>,
    launched: Vec<u32>,
    tally: Vec<SurvivorTally>,
    passing: Vec<u32>,
    explosives_gone: Vec<u64>,
}

impl opensh_save::Mirror for HazardState {
    type Saved = SavedHazards;

    fn to_saved(&self) -> SavedHazards {
        SavedHazards {
            fields: self.fields.clone(),
            detonated: self.detonated.clone(),
            net_contacts: self.net_contacts.clone(),
            survivors: self.survivors.clone(),
            launched: self.launched.clone(),
            tally: self.tally.clone(),
            passing: self.passing.clone(),
            explosives_gone: self.explosives_gone.clone(),
        }
    }

    fn load_saved(&mut self, s: SavedHazards) -> Result<(), String> {
        self.fields = s.fields;
        // The fields' bounds and index are worked out again from the loaded fields.
        self.cache = super::FieldCache::default();
        self.detonated = s.detonated;
        self.net_contacts = s.net_contacts;
        self.survivors = s.survivors;
        self.launched = s.launched;
        self.tally = s.tally;
        self.passing = s.passing;
        let mut gone = s.explosives_gone;
        gone.sort_unstable();
        gone.dedup();
        self.explosives_gone = gone;
        // The rebuild placed every object: those gone leave again.
        self.drop_gone_explosives();
        Ok(())
    }

    fn blank() -> HazardState {
        HazardState::default()
    }
}

opensh_save::mirror_serde!(HazardState);
