# Simulation modelling

Rules for building and fitting the simulation's physical models (the boat's motion, its
buoyancy and planes, and other force models). The values themselves come from the data
(`provenance.md`, `code-conventions.md`).

## Signs and directions
- When a sign convention names an effect rather than a direction (the planes' "+ = rise"),
  check each part's force direction with a one-line probe (one part deflected, the others
  level) before fitting anything. A stern plane that rises the boat pushes her stern down.

## Forces and moments
- A quantity that enters both a force and a moment (the buoyancy, the resistance) is
  computed for both from the same per-section terms, never from two separate formulas.
- Before fitting other values around a model, check that the sum of a spread equals the
  total it stands for, and that a band or datum starts where the data says (a span with no
  buoyancy at all hides behind fitted values).

## Probes after a change
- After any change to the pitch or vertical model, probe a crash dive from flank and an
  ordinary dive to periscope depth on the stock VIIC and compare with the reference runs of
  the real-data handling tests (`documentation/simulation/depth/README.md`).
