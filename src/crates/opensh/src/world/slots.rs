use super::*;

/// A model's index in [`World`]'s slots: resolved once per unit (and per weapon name), so
/// the frame looks models up without building or hashing their keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ModelHandle(pub(super) u32);

impl ModelHandle {
    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// What a slot holds a model of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotKind {
    /// A unit model (`.dat` path).
    Unit,
    /// A torpedo class's or a charge's model from its library.
    Weapon,
}

/// Where a slot's model is.
#[derive(Debug)]
pub(super) enum SlotState {
    /// Not loaded (never asked for, or released for distance).
    Unloaded,
    /// Building on the model loader ([`loader`]); not drawn until it is in.
    Pending,
    /// Loading failed (logged once; the placeholder is drawn).
    Failed,
    /// On the GPU.
    Ready(Box<LoadedModel>),
}

/// One distinct model.
#[derive(Debug)]
pub(super) struct ModelSlot {
    /// The `.dat` path of a unit model, [`torpedo_key`] / [`weapon_key`] of a weapon's.
    pub(super) key: String,
    pub(super) kind: SlotKind,
    pub(super) state: SlotState,
    /// Hull shape and sinking setup of a model released for distance (kept: small, and the
    /// effects of far units still use them).
    pub(super) released: Option<(HullShape, SinkModel)>,
}

/// A unit's resolved model ([`World::resolve`]): valid while the unit at that index has the
/// same id, model and class.
#[derive(Debug, Clone)]
pub(super) struct UnitModel {
    pub(super) id: UnitId,
    pub(super) model: Arc<str>,
    pub(super) class: Arc<str>,
    pub(super) slot: ModelHandle,
}

impl UnitModel {
    pub(super) fn of(&self, unit: &UnitView) -> bool {
        let same = |a: &Arc<str>, b: &Arc<str>| Arc::ptr_eq(a, b) || **a == **b;
        self.id == unit.id && same(&self.model, &unit.model) && same(&self.class, &unit.class)
    }
}
