# Crew rules: ranks, morale/fatigue, compartments, crew rosters (Basic.cfg part 2, crew_config_*.cfg)

| | |
|-|-|
| **Status** | Confirmed for keys/values and for the rank/experience/hit-point ladder cross-check (three independent files agree); Likely for the meaning of morale/fatigue coefficients and of the compartment efficiency intervals; compartment-index naming Unknown |
| **Provenance** | `[CREW_0..8] [COMPARTMENT] [FATIGUE_COEF]` of `data/Cfg/Basic.cfg`, the twelve `data/Cfg/crew_config_<II|VII|IX|XXI>_<1..3>.cfg`, of `assets/{stock,oae,gwx}`; compared with `notes/manual/crew-and-damage.md`, `notes/observed/career-menus.md` (Barracks) and `stations.md`. Person names in the rosters are not recorded. |
| **Files** | `Basic.cfg`; 12 `crew_config_*.cfg` per set (about 54 KB each, 121 `[CREW_MEMBER_N]` slots each). |

## Crew rank table: `[CREW_0]` .. `[CREW_8]` (stock)

File comments name the ranks: SEAMAN, ABLESEAMAN, LEADINGSEAMAN, PETTYOFFICER, CHIEFPETTYOFFICER,
CHIEFBOATSWAIN, SUBLIEUTENANT, LIEUTENANTJR, LIEUTENANTSR (three groups of three: sailors,
petty/warrant officers, officers; the manual groups them as sailors / warrant officers / officers
with ranks "Warrant Officer, Senior WO, Chief WO" and "Senior Midshipman, Lieutenant Jr.,
Lieutenant Sr.", so the middle names differ between data and manual text).

| Idx | Rank | Morale min/max/step | Fatigue min/max/step | CoefMorale / CoefFatigue | QualEffect | Hp | Experience |
|----:|------|---------------------|----------------------|--------------------------|-----------:|---:|-----------:|
| 0 | seaman | .30/.60/.05 | 0/.5/.2 | .4 / .2 | 1 | 10 | 0 |
| 1 | able seaman | same | same | same | 1 | 11 | 20 |
| 2 | leading seaman | same | same | same | 1 | 12 | 50 |
| 3 | petty officer | .40/.70/.05 | 0/.5/.1 | .3 / .3 | 2 | 12 | 100 |
| 4 | chief petty officer | same | same | same | 3 | 13 | 150 |
| 5 | chief boatswain | same | same | same | 4 | 14 | 200 |
| 6 | sub-lieutenant | .50/.80/.10 | 0/.6/.05 | .2 / .4 | 1.5 | 14 | 300 |
| 7 | lieutenant jr | same | same | same | 2 | 15 | 400 |
| 8 | lieutenant sr | same | same | same | 3 | 15 | 500 |

All nine share: `Wounded=-0.02`, `Dead=-0.05`, `SunkShips=0.1`, `TorpedoHit=0.05`.

Meaning (Likely, from names): morale lives in [min,max] and moves in multiples of `MoraleStep`;
a crewman wounded or killed nearby changes morale by -0.02 / -0.05, a sunk ship by +0.1, a torpedo
hit by +0.05; fatigue rises toward `FatigueMax` with the rates in `[FATIGUE_COEF]`; `QualEffect` is
the man's weight when summing crew effect on a compartment (an officer or chief counts more than a
seaman); `Hp` is hit points; `Experience` is the experience at which a man holds that rank (the
promotion threshold). Experience value is what `Experience=` in a roster means.

## Crew rosters: `crew_config_<Type>_<Tier>.cfg`

Per file 121 `[CREW_MEMBER_N]` slots; 29-68 carry a name (empty slots have `Name=`, `NrComp=-1`).
Key set: `Name`, `Index`, `NrComp`, `Type` (0 sailor, 1 petty/warrant officer, 2 officer: confirmed
by the matching `Hp`/`Experience` below), `Grad` (rank index into `[CREW_n]`), `Renown`, `Patrols`,
`Morale`, `Fatigue`, `HealthStatus`, `HitPoints`, `Experience`, `Rank`, `NrQual` and
`Qualification0..2` (0..8, nine areas as in the manual), `SpecialAbility` (-1 or absent),
`MedalsInx0..8` (-1 = empty), appearance indices (`HeadIdx`, `HeadTgaIdx`, `BodyIdx`, `BodyTgaIdx`,
`HasHelmet`, `HelmetIdx`, `HelmetTgaIdx`) and `VoiceIdx`.

Tier = crew experience level, confirmed by identical `Grad`/`Experience`/`HitPoints` against the
rank table (type VII file counts):

| Tier file | Sailors | Petty officers | Officers | Start renown of men |
|-----------|---------|----------------|----------|---------------------|
| `_1` | grad 0, exp 0, Hp 10, morale .6 (30 men) | grad 3, exp 100, Hp 12, morale .7 (12) | grad 6, exp 300, Hp 14, morale .8 (4) | 0 (type II file: petty officers 21) |
| `_2` | grad 1, exp 20, Hp 11 (31) | grad 4, exp 150, Hp 13 (16) | grad 7, exp 400, Hp 15 (5) | 11 / 101 / 1001 (sailor / petty / officer) |
| `_3` | grad 2, exp 50, Hp 12 (30) | grad 5, exp 200, Hp 14 (17) | grad 8, exp 500, Hp 15 (5) | 11 / 101 / 1001 |

Morale of each man equals the `MoraleMax` of the rank (a fresh crew starts at its ceiling).
The `Renown` field of tier 2/3 men (11 for every sailor, 101 for every petty officer, 1001 for every officer, verified on the type II files)
looks like their recruit price scale; the observed barracks recruit value 400 (officer, tier 1 stock) does
not equal any of these (Unknown). The three tiers are three stock crews of increasing quality for the
same boat type (our note: chosen by flotilla/year or by renown; selection rule Unknown).

Qualifications (manual: only warrant officers and officers; warrant officers at most one; officers
up to three, number "depending on rank", mapping not given): data fills the mapping in. Over the
tier-2/3 type-VII rosters, petty officers carry 0 or 1 (indices 0..7), sub-lieutenants 1, lieutenants
jr 1-2, lieutenants sr 2-3 (three only in tier 3). **Agrees** with the manual and **adds** the
per-rank count (Likely: sub-lt 1, lt jr 2, lt sr 3).

Boat complement (`NrMin*/NrMax*` of `[SUBMARINEn]`, `rules-boats.md`) versus the observed barracks
bars (`career-menus.md`): IIA officers 2..4, petty officers 5..9, seamen 10..14. The screenshot's
"4/4, 6/9, 13/14" are current/maximum, matching the stock maxima 4 / 9 / 14 (total 27); the
type-II tier-1 roster has 4 officers, 8 petty and 17 sailors (29 named, 27 aboard, 2 not aboard),
so the file offers a few more sailors than the maximum 14 (surplus men are a pool, our note).

## `[COMPARTMENT]` table (13 entries, index 0..12)

`NumberOfCrew<n>` and `Interval1_<n> Interval2_<n> Interval3_<n>` (stock):

| n | NumberOfCrew | Interval 1 / 2 / 3 |
|--:|-------------:|-------------------|
| 0 | 15 | 7.1 / 9.6 / 19.7 |
| 1 | 6 | 3.0 / 4.1 / 8.5 |
| 2 | 9 | 4.6 / 6 / 12.1 |
| 3 | 12 | 6.1 / 7.8 / 16 |
| 4 | 8 | 4.1 / 5.3 / 11 |
| 5 | 10 | 5.1 / 6.5 / 13.7 |
| 6 | 7 | 3.7 / 4.7 / 9.7 |
| 7 | 5 | 2.7 / 3.5 / 7.3 |
| 8 | 3 | 1.6 / 2.3 / 4.65 |
| 9 | 4 | 2.2 / 2.9 / 6.1 |
| 10 | 14 | 6.5 / 8.2 / 14.3 |
| 11 | 2 | 1.1 / 1.7 / 4.1 |
| 12 | 1 | 0.5 / 0.7 / 1.1 |

Interval 1/2/3 are about 0.5 N, 0.65-0.7 N and 1.1-1.5 N. They fit the manual's four efficiency
states (None / Minimal / Normal / High; "High = extra crew or very well qualified crew"): below
Interval 1 none, to Interval 2 minimal, to Interval 3 normal, beyond high (Likely: the compared
quantity is the sum of `QualEffect` of the men present; a compartment of N unit-weight men is
exactly "normal"). **New** versus the manual (which gives no thresholds).

Index to compartment-name mapping is not safe: the `[SUBMARINEn]` tables use compartment ids 0 tower
watch, 1 radio/sonar, 2 command room, 3 diesel engines, 4 electric engines, 5 bow torpedo room, 6
bow quarters, 7 stern quarters, 8 stern torpedo room, 9 deck gun, 10 flak (types VII/IX), but the
rosters put 5 men in id 0, 2 in id 1, 6 in id 2, and 12-14 men in id 5, more than the `NumberOfCrew`
of those indices in several files (e.g. 12 men in id 5 against 10; 6 in id 8 against 3). So either
the two tables number compartments differently or `NumberOfCrew` is a nominal "needed" count
rather than a slot count. The only external datum: manual p. 22 says the Type VII bow torpedo room
has 15 crew slots (= `NumberOfCrew0`). Mapping Unknown.

## `[FATIGUE_COEF]` (12 compartment blocks `comp 0..11`)
Keys `RegularFactor<c><k>`, `SpecificFactor<c><k>` (k = 0 or 1, two per-compartment values) and
`BadWeather<c>`. Stock: regular 0.01 everywhere (compartments 6 and 7 none); specific 0.01-0.05 (the
largest 0.05 for compartment 9, 0.04 for 0, 3, 4, 5, 8, 10); compartments 6 and 7 have only
`SpecificFactor = -0.1` (fatigue falls): these are the two quarters ids (bow and stern quarters,
manual: quarters are where crew rest and recover). `BadWeather<c> = 0.02` for every compartment
except the quarters. Likely: regular = per-time fatigue, specific = extra when the compartment is
actively working (diesel running, tubes loading, guns firing), bad weather = additional rate in
rough sea.

## Stock vs OAE vs GWX
- Rank table: both mods raise `FatigueMax` to 0.80 for all ranks, replace `FatigueStep` with small
  per-rank values (0.031 to 0.042) and slightly raise `CoefFatigue` (0.21-0.42); morale rows
  unchanged.
- `[FATIGUE_COEF]`: both cut the rates strongly (OAE regular 0.0025, specific 0.005, bad weather 0.01,
  quarters 0; GWX regular 0.001, bad weather 0.001, mixed specific 0.00075-0.05, quarters -3e-7), i.e.
  tiredness is much slower than stock.
- Boat complement ranges (`NrMin/NrMax`) differ (see `rules-boats.md`). Rosters: same 12 files with
  few edits (a handful of named members and a few more or fewer men in tier 2/3 files).
- `[COMPARTMENT]` identical.

## Open questions
- Which index of `[COMPARTMENT]` is which room, and whether `NumberOfCrew` is a slot or a "needed"
  count; what is compared with `Interval1..3`.
- Selection rule for crew tier 1/2/3 and meaning of `Rank=11/12` in rosters and `Renown` 11/101/1001.
- Units of `Experience` gain per patrol (not in these files).
