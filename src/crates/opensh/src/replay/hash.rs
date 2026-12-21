use super::*;

/// 64-bit FNV-1a over bytes fed in order.
#[derive(Debug, Clone, Copy)]
pub(super) struct Fnv(pub(super) u64);

impl Fnv {
    pub(super) fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    pub(super) fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    pub(super) fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    pub(super) fn f64(&mut self, v: f64) {
        self.u64(v.to_bits());
    }
}

/// The hash of the state checked every [`HASH_EVERY`] ticks: the tick, every unit's life
/// and its body (position, heading, speeds, attitude) to the bit. Cheap (no allocation); a
/// difference anywhere in the simulation soon moves some body.
pub fn state_hash(state: &SimState) -> u32 {
    let mut h = Fnv::new();
    h.u64(state.tick.0);
    h.u64(state.units.len() as u64);
    for (u, b) in state.units.iter().zip(&state.bodies) {
        h.bytes(&[u8::from(u.alive) | (u8::from(u.removed) << 1)]);
        for v in [
            b.position.x,
            b.position.y,
            b.position.z,
            b.heading,
            b.speed,
            b.vertical_speed,
            b.turn_rate,
            b.pitch,
            b.roll,
        ] {
            h.f64(v);
        }
    }
    (h.0 ^ (h.0 >> 32)) as u32
}

/// The hash of the whole state at the end of a replay: every field a patrol save holds of
/// the simulation and the campaign streaming (`crate::saves::capture`'s sections).
pub fn full_hash(state: &SimState, patrol: Option<&PatrolStreamer>) -> u64 {
    let mut doc = SaveDoc::new();
    opensh_sim::save::save(state, &mut doc);
    if let Some(p) = patrol {
        doc.put(crate::saves::CAMPAIGN_SECTION, &p.save_state());
    }
    opensh_save::checksum(&doc.to_text())
}

/// A fingerprint of the data: every visible file's path (lower case) and size, in path
/// order. Another data set, a mod layer or an edited file of another size changes it.
pub fn data_fingerprint(vfs: &Vfs) -> u64 {
    let mut files: Vec<(String, u64)> = vfs
        .files()
        .into_iter()
        .map(|e| (opensh_vfs::normalise(&e.path), e.size))
        .collect();
    files.sort_unstable();
    let mut h = Fnv::new();
    for (path, size) in files {
        h.bytes(path.as_bytes());
        h.bytes(&[0]);
        h.u64(size);
    }
    h.0
}

/// A fingerprint of each data root's own files: the base root first, then each layer bottom
/// to top. A root's fingerprint covers the visible files it supplies (`Vfs::files_from_layer`:
/// those no higher layer replaces), their paths (lower case) and sizes in path order, hashed
/// as [`data_fingerprint`] hashes the whole data. A file added to, removed from or resized
/// in a layer changes that layer's fingerprint (and the one of a lower root whose file it
/// newly replaces or uncovers); an edit that keeps a file's size does not.
pub fn layer_fingerprints(vfs: &Vfs) -> Vec<u64> {
    let mut roots: Vec<Vec<(String, u64)>> = vec![Vec::new(); vfs.layer_count()];
    for e in vfs.files() {
        if let Some(files) = roots.get_mut(e.root) {
            files.push((opensh_vfs::normalise(&e.path), e.size));
        }
    }
    roots
        .into_iter()
        .map(|mut files| {
            files.sort_unstable();
            let mut h = Fnv::new();
            for (path, size) in files {
                h.bytes(path.as_bytes());
                h.bytes(&[0]);
                h.u64(size);
            }
            h.0
        })
        .collect()
}

/// [`layer_fingerprints`] as a save's header writes them (16 hex digits each,
/// `opensh_save::SaveProfile::prints`).
pub fn layer_prints(vfs: &Vfs) -> Vec<String> {
    layer_fingerprints(vfs)
        .into_iter()
        .map(|p| format!("{p:016x}"))
        .collect()
}
