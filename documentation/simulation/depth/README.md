# Physics: depth (submarines)

Submarine depth: the depth datum (the gauge reads the keel), the six-section buoyancy hull, the planes and the
hull's heave and pitch, the dive sequence (planes, dive tank, ballast, blows, engines' changeover), trim, the
snorkel and the crash dive (`physics/vertical.rs`, `documentation/simulation/physics-review-submarine.md`).

| File | What it covers | Read when… |
|------|----------------|------------|
| `datum-and-buoyancy.md` | The depth datum (keel gauge, model placement, target figures) and the six-section hull's buoyancy band and weight. | touching the depth gauge, where the model sits against the sea, or the hull's buoyancy. |
| `planes-and-hull-motion.md` | The bow and stern planes' laws, their force along the hull, the hull's heave and pitch, resistance, the plane delays. | touching the planes, the pitch or the vertical motion. |
| `dive-sequence.md` | The dive sequence: planes, bow planes, dive tank, main ballast, shallow orders, surfacing and blows, compressed air, shallow-water crash dive, diesels-to-motors changeover, crews, measured timings. | touching diving, surfacing, blowing, the changeover of engines or the dive orders. |
| `trim-snorkel-and-crash-dive.md` | Drift, out-of-trim and silent-running pumps, depth creep, the snorkel and its rule, ballast timings, the sea's effect and the `CrashDive` order. | touching trim, silent running, the snorkel or the crash dive's target depth. |
| `snorkel-mast.md` | The snorkel mast: its kind (vertical or hinged), its level moving at the data's rate, the orders that raise and lower it, a destroyed snorkel, and the snorkel line that follows the mast's state. | touching the snorkel mast, its level or when the diesels can run on the snorkel. |
