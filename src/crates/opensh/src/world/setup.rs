use super::*;

impl World {
    /// Uploads the placeholders and markers. `date` (`YYYYMMDD`) selects unit equipment.
    pub fn new(renderer: &mut Renderer, date: u32) -> Result<Self> {
        let mut up = |label: &str, half: Vec3, color: Vec4| {
            renderer.upload_scene(&placeholder(label, half, color))
        };
        Ok(Self {
            slots: Vec::new(),
            by_key: HashMap::new(),
            units: Vec::new(),
            weapon_names: HashMap::new(),
            loader: None,
            batch: None,
            debris_pending: false,
            keep: Vec::new(),
            torpedo_shape: HullShape::from_half_extents(TORPEDO_HALF),
            fallback_shape: HullShape::from_half_extents(FALLBACK_HALF),
            torpedo: up(
                "torpedo placeholder",
                TORPEDO_HALF,
                Vec4::new(0.25, 0.27, 0.28, 1.0),
            )?,
            fallback: up(
                "missing model",
                FALLBACK_HALF,
                Vec4::new(0.6, 0.2, 0.6, 1.0),
            )?,
            depth_charge: up(
                "depth charge placeholder",
                DEPTH_CHARGE_HALF,
                Vec4::new(0.12, 0.13, 0.12, 1.0),
            )?,
            torpedo_marker: up(
                "torpedo marker",
                TORPEDO_MARKER_HALF,
                Vec4::new(1.0, 0.45, 0.05, 1.0),
            )?,
            boat_marker: up(
                "submerged boat marker",
                BOAT_MARKER_HALF,
                Vec4::new(1.0, 0.85, 0.1, 1.0),
            )?,
            debris: None,
            debris_men: Default::default(),
            sprites: Vec::new(),
            pennants: pennants::PennantModels::default(),
            cache: AssetCache::new(),
            options: UnitOptions {
                date: Some(date),
                wrecks: true,
                ..UnitOptions::default()
            },
            fit_days: HashMap::new(),
            player_fit: None,
            focus: None,
            hazards: crate::hazards::HazardModels::default(),
            land_sites: crate::land::SiteModels::default(),
            gulls: gulls::Gulls::default(),
        })
    }

    /// Loads the models of the land sites in `sites` not loaded yet.
    pub fn prepare_land_sites(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        sites: &[opensh_sim::land::LandSiteView],
    ) {
        let date = self.options.date;
        self.land_sites
            .prepare(renderer, vfs, &mut self.cache, sites, date);
    }

    /// Appends the land sites of `sites` to `out`, their guns at their lays in `aims`
    /// (`None`: at rest).
    pub fn draw_land_sites(
        &self,
        sites: &[opensh_sim::land::LandSiteView],
        frame: &ViewFrame,
        aims: Option<&guns::GunAims>,
        out: &mut Vec<DrawInstance>,
    ) {
        self.land_sites.draw(sites, frame.origin, aims, out);
    }

    /// Loads the hazard models once anything of `view` is to be drawn.
    pub fn prepare_hazards(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        view: &opensh_sim::hazards::HazardView,
    ) {
        self.hazards.prepare(renderer, vfs, &mut self.cache, view);
    }

    /// Appends the mines, net panels and survivors of `view` to `out`.
    pub fn draw_hazards(
        &self,
        view: &opensh_sim::hazards::HazardView,
        frame: &ViewFrame,
        sea: Option<&SeaGrids>,
        out: &mut Vec<DrawInstance>,
    ) {
        self.hazards.draw(view, frame.origin, sea, out);
    }

    /// Streams unit models around `focus` (mission frame, usually the camera): only units
    /// within [`MODEL_LOAD_RANGE`] need their model ([`World::is_prepared`]), and
    /// [`World::release_far`] frees models with no unit within [`MODEL_KEEP_RANGE`]. `None`
    /// (the default) loads every unit's model.
    pub fn set_focus(&mut self, focus: Option<DVec3>) {
        self.focus = focus;
    }
}
