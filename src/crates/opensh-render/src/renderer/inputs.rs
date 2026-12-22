//! What the following frames show besides the instances: the sea, terrain tiles, effects,
//! damaged ships, combat, screws, launches, hulls in the water, interiors and weather. The
//! `set_*` calls copy each frame's input into buffers kept from the previous frame.

use super::*;

impl Renderer {
    /// Sets (or with `None` removes) the sea surface drawn in every following frame
    /// (`documentation/rendering/ocean/README.md`, "Ocean"). Call it each frame with the wave grids for
    /// that frame's time; it prepares them (mips, variance tables) on this thread at once
    /// ([`Self::set_ocean_blend`] takes sets prepared elsewhere). `frame.origin` places
    /// the local frame in the world, so the waves stay fixed in the world wherever the
    /// camera is. On an input error the previous surface is kept.
    pub fn set_ocean(&mut self, frame: Option<&OceanFrame<'_>>) -> Result<(), RenderError> {
        self.ocean
            .set(&self.ctx.device, frame)
            .map_err(RenderError::from)
    }

    /// Sets (or with `None` removes) the sea surface as the blend of two grid sets prepared
    /// off the render thread with [`Self::ocean_uploader`] (`documentation/rendering/ocean/grids.md`,
    /// "Upload"): cheap (the sets' texels are already on the GPU); the blend is made on the
    /// GPU only in frames that draw the sea. On an input error the previous surface is kept.
    pub fn set_ocean_blend(
        &mut self,
        blend: Option<crate::ocean::OceanBlend>,
    ) -> Result<(), RenderError> {
        self.ocean.set_blend(blend).map_err(RenderError::from)
    }

    /// Sets the sea's height scale by position (`opensh_core::sea_scale`; the weather's
    /// fronts, `documentation/rendering/ocean/water-look.md`, "Sea by position"). Kept until set again.
    pub fn set_sea_scale(&mut self, scale: std::sync::Arc<opensh_core::sea_scale::SeaScale>) {
        self.ocean.set_sea_scale(scale);
    }

    /// Texel format [`crate::ocean::OceanSet`]s for [`Self::set_ocean_blend`] are packed in.
    pub fn ocean_texels(&self) -> crate::ocean::OceanTexels {
        self.ocean.texels()
    }

    /// What builds [`crate::ocean::OceanSet`]s for [`Self::set_ocean_blend`] on another
    /// thread (the sea worker): the device and the texel format.
    pub fn ocean_uploader(&self) -> crate::ocean::OceanUploader {
        self.ocean.uploader(&self.ctx.device)
    }

    /// Uploads (or replaces) a terrain tile under `desc.id` (`documentation/rendering/terrain.md`,
    /// "Terrain"). Tiles stay until removed; [`Self::set_terrain`] picks which are drawn.
    pub fn add_terrain_tile(&mut self, desc: &TerrainTileDesc<'_>) -> Result<(), RenderError> {
        self.terrain
            .add_tile(&self.ctx.device, desc)
            .map_err(RenderError::from)
    }

    /// Frees a terrain tile; `false` if the id is unknown.
    pub fn remove_terrain_tile(&mut self, id: u64) -> bool {
        self.terrain.remove_tile(id)
    }

    /// Frees every terrain tile.
    pub fn clear_terrain_tiles(&mut self) {
        self.terrain.clear_tiles();
    }

    /// Number of uploaded terrain tiles.
    pub fn terrain_tile_count(&self) -> usize {
        self.terrain.tile_count()
    }

    /// Sets (or with `None` removes) the terrain drawn in every following frame: which
    /// uploaded tiles, and where the local frame's origin is in the world (call it each
    /// frame with the camera's frame; the list is copied).
    pub fn set_terrain(&mut self, frame: Option<&TerrainFrame<'_>>) {
        self.terrain.set_frame(frame);
    }

    /// Sets (or with `None` clears) the effects drawn in every following frame: wakes on
    /// the sea, explosions, water columns, smoke and fire (`documentation/rendering/effects/README.md`,
    /// "Effects"). Call it each frame with that frame's state; it copies the input into the
    /// previous frame's buffers (entries with non-finite values are dropped). Nothing accumulates between calls: the picture
    /// is a function of this input alone, so headless frames are deterministic.
    pub fn set_effects(&mut self, frame: Option<&EffectsFrame<'_>>) {
        self.effects.refill(frame);
    }

    /// Sets (or with `None` clears) the damaged, burning and sinking ships of every
    /// following frame (call every frame): fires with their light and soot, waterline foam,
    /// bubbles, boils, oil slicks and wet hulls ("Sinking ships"). Pose the ships' parts
    /// with [`crate::sinking::ShipVisual::part_pose`] and draw debris at
    /// [`crate::sinking::ShipVisual::debris`] yourself. [`EffectsSettings::particles`]
    /// and `wakes` switch the particles and the sea patches as for [`Self::set_effects`].
    pub fn set_ships(&mut self, frame: Option<&ShipsFrame<'_>>) {
        self.ships.refill(frame);
    }

    /// Sets (or with `None` clears) the hull damage marks of every following frame (call
    /// every frame; `documentation/rendering/hull-marks.md`): scorch and dirt splotches
    /// on the hulls where they were hit, lit like the hull. A broken hull's halves are two
    /// sets, each with its own pose and box.
    pub fn set_hull_marks(&mut self, frame: Option<&crate::hull_marks::HullMarksFrame<'_>>) {
        self.hull_marks.refill(frame);
    }

    /// Sets (or with `None` clears) the gunfire and air combat of every following frame
    /// (call every frame; `documentation/rendering/gunfire.md`, "Gunfire and air combat"): muzzle
    /// flashes, tracers, splashes, flak bursts, falling stores, propeller discs, smoking
    /// aircraft and crashes, each a function of its start time and the frame's clock.
    /// [`EffectsSettings::particles`] switches them (and their flashes' light) off.
    pub fn set_combat(&mut self, frame: Option<&CombatFrame<'_>>) {
        self.combat.refill(frame);
    }

    /// Sets (or with `None` clears) the propellers of every following frame (call every
    /// frame; `documentation/rendering/propeller-wash.md`, "Propeller wash"): cavitation bubbles at the
    /// blade tips, a spiral bubble trail streaming aft, a milky haze and, where a shallow
    /// screw churns the sea, a boil of foam and spray. Nothing accumulates between frames.
    /// [`EffectsSettings::particles`] gates the bubbles and spray, [`EffectsSettings::wakes`]
    /// the foam.
    pub fn set_screws(&mut self, frame: Option<&ScrewsFrame<'_>>) {
        self.screws.refill(frame);
    }

    /// Sets (or with `None` clears) the data's propeller wash generator for the bubbles of
    /// every following frame's screws (`documentation/rendering/propeller-wash.md`, "Propeller
    /// wash"); its bitmaps' textures go in with [`Self::set_effect_sprite`]
    /// (`EffectSprite::Wash`). `None`: our procedural bubbles.
    pub fn set_propeller_wash(&mut self, wash: Option<crate::PropWash>) {
        self.screws.wash = wash.map(crate::PropWash::sanitized);
    }

    /// Sets (or with `None` clears) the torpedo launches of every following frame (call
    /// every frame; `documentation/rendering/moving-parts.md`, "Torpedo launches"): the puff and burst
    /// of bubbles at the tube mouth and the stream back to it from the leaving torpedo.
    /// [`EffectsSettings::particles`] switches them.
    pub fn set_launches(&mut self, frame: Option<&LaunchFrame<'_>>) {
        self.launches.refill(frame);
    }

    /// Sets (or with `None` clears) the hulls in the water of every following frame (call
    /// every frame; `documentation/rendering/hulls-in-water.md`, "Hulls in the water"): the sea deforms
    /// round each hull (bow wave, trough, stern wave, diverging crests), wells up over a
    /// surfacing hull, drains off its deck and rings out, and washes over a diving one.
    /// Nothing accumulates between frames (each hull says how long ago its deck crossed
    /// the sea level). Drawn only with a sea; [`EffectsSettings::wakes`] switches it,
    /// [`EffectsSettings::particles`] the water pouring off the deck.
    pub fn set_hull_water(&mut self, frame: Option<&HullWaterFrame<'_>>) {
        self.hull_water.refill(frame);
    }

    /// Sets the nodes of the hulls' stream sets of every following frame (call every frame,
    /// empty to clear; `documentation/rendering/hulls-in-water.md`, "Streams from the hull"):
    /// the water each node's generator pours out after its node crossed the sea surface.
    /// Drawn with a sea and [`EffectsSettings::particles`]. `streamed`: the places
    /// ([`crate::HullWater::position`]) of the hulls whose data draws their streams, which
    /// draw no water of our own off their decks.
    pub fn set_hull_streams(&mut self, streams: &[crate::HullStream], streamed: &[glam::Vec3]) {
        self.hull_water.streams.clear();
        self.hull_water.streams.extend_from_slice(streams);
        self.hull_water.streamed.clear();
        self.hull_water.streamed.extend_from_slice(streamed);
    }

    /// Sets the boats' hull bubble nodes of every following frame (call every frame, empty to
    /// clear; `documentation/rendering/propeller-wash.md`, "Hull bubbles"): single bubbles
    /// rising off each node while it is under the sea. Drawn with a sea and
    /// [`EffectsSettings::particles`].
    pub fn set_hull_bubbles(&mut self, bubbles: &[crate::HullBubble]) {
        self.hull_water.bubbles.clear();
        self.hull_water.bubbles.extend_from_slice(bubbles);
    }

    /// Sets the marks over dived boats of every following frame (call every frame, empty to
    /// clear; `documentation/rendering/effects/surface-mark.md`). Drawn with a sea once
    /// [`Self::set_surface_mark_picture`] gave their picture, whatever the effects settings:
    /// they are an aid, not a weather or battle effect.
    pub fn set_surface_marks(&mut self, marks: &[crate::SurfaceMark]) {
        self.hull_water.marks.clear();
        self.hull_water.marks.extend_from_slice(marks);
    }

    /// Sets the picture of the marks over dived boats (its top towards the bow), kept until
    /// changed; `None`: no mark is drawn.
    pub fn set_surface_mark_picture(&mut self, picture: Option<&crate::TextureData>) {
        self.hull_water.mark_picture = picture.is_some();
        if let Some(t) = picture {
            let pixels = crate::effects::sprites::sprite_from_picture(t.width, t.height, &t.pixels);
            self.effects_pass.set_sprite(
                &self.ctx.queue,
                crate::effects::sprites::MARK_LAYER,
                Some(&pixels),
            );
        }
    }

    /// Sets (or with `None` clears) interior mode for every following frame
    /// (`documentation/rendering/interiors.md`, "Interiors"; build the frame with
    /// [`crate::InteriorView::prepare`]). While set, frames draw only the instances: no
    /// sky, sea, terrain, weather, shadows, wakes, ship effects, combat, particles or
    /// precipitation (their state is kept for when the mode is cleared). The lamps light
    /// the scene as point lights, materials' emissive colour is tinted by the glow colour
    /// and the room fog darkens the far end.
    pub fn set_interior(&mut self, frame: Option<&InteriorFrame<'_>>) {
        self.interior = frame.map(InteriorMode::from_frame);
    }

    /// Turns the flood water in the rooms on or off (the graphics option, on by default;
    /// `documentation/rendering/interiors.md`, "Flood water"): off, the interior frames'
    /// [`InteriorFrame::water`] is not drawn and the pass costs nothing.
    pub fn set_room_water(&mut self, on: bool) {
        self.room_water.set_enabled(on);
    }

    /// Whether the flood water in the rooms is drawn ([`Self::set_room_water`]).
    pub fn room_water(&self) -> bool {
        self.room_water.enabled()
    }

    /// Sets (or with `None` clears) the weather of every following frame
    /// (`documentation/rendering/weather.md`, "Weather and night"): fog and haze, the cloud deck and
    /// its shadows, rain or snow, wet surfaces. Call it each frame (it is a copy; the
    /// clock in [`Weather::time_s`] animates the rain and drifts the clouds). The frame's
    /// [`crate::Lighting`] stays the clear-sky one: the renderer derives the light under
    /// the clouds from it.
    pub fn set_weather(&mut self, weather: Option<&Weather>) {
        self.weather.weather = weather.copied();
    }

    /// The weather in use.
    pub fn weather(&self) -> Option<Weather> {
        self.weather.weather
    }

    /// Sets (or with `None` clears) the moon and the stars: moonlight, the moon's disc with
    /// its phase (from the moon's and the frame's sun direction), the night sky's glow and
    /// the star field.
    pub fn set_night_sky(&mut self, night: Option<&NightSky>) {
        self.weather.night = night.copied();
    }
}
