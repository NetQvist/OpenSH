use super::*;

/// What one `apply` step needs besides the action: the snapshot, the player's boat and its
/// TDC, and the target the estimate comes from (when the targeting is automatic).
struct Step<'a> {
    snap: &'a Snapshot,
    player: &'a PlayerView,
    tdc: Option<TdcView>,
    estimate_of: Option<UnitId>,
}

fn tdc_cmd(c: TdcCommand) -> Command {
    Command::Tdc(c)
}

impl AttackUi {
    /// Applies an action: updates the notepad, the fire control and the book, and returns
    /// the TDC commands to send.
    pub fn apply(
        &mut self,
        action: AttackAction,
        ctx: &AttackContext<'_>,
        fire: &mut FireControl,
    ) -> AttackOutcome {
        let mut out = AttackOutcome::default();
        let snap = ctx.snap;
        let Some(player) = snap.player.as_ref() else {
            return out;
        };
        let tdc = player.tdc;
        let estimate_of = (!player.realism.manual_targeting)
            .then(|| self.card_target(ctx))
            .flatten();
        let st = Step {
            snap,
            player,
            tdc,
            estimate_of,
        };
        match action {
            AttackAction::Lock | AttackAction::ToggleLock | AttackAction::Unlock => {
                self.apply_lock(action, ctx, &mut out, &st)
            }
            AttackAction::SetRange(_)
            | AttackAction::StepRange(_)
            | AttackAction::SetAob(_)
            | AttackAction::StepAob(_)
            | AttackAction::FlipAobSide
            | AttackAction::SetSpeed(_)
            | AttackAction::StepSpeed(_)
            | AttackAction::SetMast(_)
            | AttackAction::Reset => self.apply_notepad(action, &mut out),
            AttackAction::StadimeterStart
            | AttackAction::StadimeterCancel
            | AttackAction::Stadimeter(_)
            | AttackAction::Clock => self.apply_ranging(action, ctx, &mut out, &st),
            AttackAction::Send | AttackAction::SendNote(_) => {
                self.apply_send(action, ctx, &mut out, &st)
            }
            AttackAction::Fire | AttackAction::TubeDoor(_) => {
                self.apply_fire(action, ctx, fire, &mut out, &st)
            }
            AttackAction::WeaponsScreen(_)
            | AttackAction::TorpedoCard(_)
            | AttackAction::Tube(_)
            | AttackAction::Salvo(_)
            | AttackAction::SalvoPreset(_)
            | AttackAction::ToggleSalvo
            | AttackAction::NextSalvoPreset
            | AttackAction::ToggleSalvoTube(_)
            | AttackAction::SalvoTubes(_) => self.apply_salvo(action, fire, &mut out, &st),
            AttackAction::SetSpread(_)
            | AttackAction::StepSpread(_)
            | AttackAction::SetDepth(_)
            | AttackAction::StepDepth(_)
            | AttackAction::NextSpeedSetting
            | AttackAction::StepStraightRun(_)
            | AttackAction::StraightRunAuto
            | AttackAction::StepLeg(_)
            | AttackAction::LegAuto
            | AttackAction::TogglePatternSide
            | AttackAction::StepSecondGyro(_)
            | AttackAction::StepPatternAngle(_)
            | AttackAction::TogglePistol => self.apply_pattern(action, fire, &mut out, &st),
            AttackAction::BookOpen(_)
            | AttackAction::BookToggle
            | AttackAction::BookTurn(_)
            | AttackAction::BookPage(_)
            | AttackAction::Identify
            | AttackAction::IdentifyTarget => self.apply_book(action, ctx, &mut out, &st),
        }
        out
    }

    fn apply_lock(
        &mut self,
        action: AttackAction,
        ctx: &AttackContext<'_>,
        out: &mut AttackOutcome,
        st: &Step<'_>,
    ) {
        let tdc = st.tdc;
        match action {
            AttackAction::Lock | AttackAction::ToggleLock
                if action == AttackAction::Lock || tdc.and_then(|t| t.tdc.lock).is_none() =>
            {
                match pick(ctx) {
                    Some(c) => {
                        out.commands.push(tdc_cmd(TdcCommand::Lock(Some(c.target))));
                        out.locked = Some(c.target);
                        self.target = Some(c.target);
                    }
                    None => out.message = Some(self.messages.text(tx::NO_TARGET_SELECTED).into()),
                }
            }
            AttackAction::Lock => {}
            AttackAction::Unlock | AttackAction::ToggleLock => {
                out.commands.push(tdc_cmd(TdcCommand::Lock(None)));
                self.target = None;
            }
            _ => {}
        }
    }

    fn apply_notepad(&mut self, action: AttackAction, out: &mut AttackOutcome) {
        let note = &mut self.notepad;
        match action {
            AttackAction::SetRange(r) => note.range = Some(r.max(0.0)),
            AttackAction::StepRange(d) => {
                note.range = Some((note.range.unwrap_or(0.0) + d).max(0.0))
            }
            AttackAction::SetAob(a) => note.aob = Some(wrap_pi(a)),
            AttackAction::StepAob(d) => {
                let a = note.aob.unwrap_or(0.0);
                let side = if a < 0.0 { -1.0 } else { 1.0 };
                note.aob = Some(side * (a.abs() + d).clamp(0.0, PI));
            }
            AttackAction::FlipAobSide => note.aob = note.aob.map(|a| -a),
            AttackAction::SetSpeed(s) => note.speed = Some(s.max(0.0)),
            AttackAction::StepSpeed(d) => {
                note.speed = Some((note.speed.unwrap_or(0.0) + d).max(0.0))
            }
            AttackAction::SetMast(m) => note.mast = (m > 0.0).then_some(m),
            AttackAction::Reset => {
                *note = Notepad {
                    ship: note.ship,
                    mast: note.mast,
                    ..Notepad::default()
                };
                self.target = None;
                out.commands.push(tdc_cmd(TdcCommand::Reset));
            }
            _ => {}
        }
    }

    fn apply_ranging(
        &mut self,
        action: AttackAction,
        ctx: &AttackContext<'_>,
        out: &mut AttackOutcome,
        st: &Step<'_>,
    ) {
        let snap = st.snap;
        match action {
            AttackAction::StadimeterStart => self.stadimeter = Some(0.0),
            AttackAction::StadimeterCancel => self.stadimeter = None,
            AttackAction::Stadimeter(angle) => {
                self.stadimeter = None;
                let alpha = match angle {
                    Some(a) => Some(a),
                    None => self.perfect_masthead_angle(snap, ctx.view_bearing),
                };
                let note = &mut self.notepad;
                let m = &self.messages;
                out.message = Some(match (note.mast, alpha) {
                    (None, _) => m.text(tx::IDENTIFY_IN_MANUAL).into(),
                    (_, None) => m.text(tx::NO_STADIMETER_TARGET).into(),
                    (Some(mast), Some(alpha)) => match stadimeter_range(mast, alpha) {
                        Some(r) => {
                            note.range = Some(r);
                            m.line(tx::STADIMETER_DONE, &[&range_text(r)])
                        }
                        None => m.text(tx::STADIMETER_BELOW).into(),
                    },
                });
            }
            AttackAction::Clock => {
                out.message = Some(self.clock(snap, ctx.view_bearing));
            }
            _ => {}
        }
    }

    fn apply_send(
        &mut self,
        action: AttackAction,
        ctx: &AttackContext<'_>,
        out: &mut AttackOutcome,
        st: &Step<'_>,
    ) {
        let note = &mut self.notepad;
        let tdc = st.tdc;
        let estimate_of = st.estimate_of;
        match action {
            AttackAction::Send => {
                if tdc.is_none() {
                    out.message = Some(self.messages.text(tx::NO_TDC).into());
                } else if let Some(target) = estimate_of {
                    out.commands.push(tdc_cmd(TdcCommand::Estimate(target)));
                    out.message = Some(self.messages.text(tx::SENT_TO_TDC).into());
                } else {
                    // With the bearing dial set by hand the optic gives no bearing.
                    if tdc.is_some_and(|t| t.tdc.lock.is_none() && t.tdc.optic_input) {
                        out.commands
                            .push(tdc_cmd(TdcCommand::Bearing(ctx.view_bearing)));
                    }
                    if let Some(r) = note.range {
                        out.commands.push(tdc_cmd(TdcCommand::Range(r)));
                    }
                    if let Some(a) = note.aob {
                        out.commands.push(tdc_cmd(TdcCommand::AngleOnBow(a)));
                    }
                    if let Some(s) = note.speed {
                        out.commands.push(tdc_cmd(TdcCommand::TargetSpeed(s)));
                    }
                    out.message = Some(self.messages.text(tx::SENT_TO_TDC).into());
                }
            }
            AttackAction::SendNote(field) => {
                let cmd = match field {
                    NoteField::Bearing => Some(TdcCommand::Bearing(ctx.view_bearing)),
                    NoteField::Range => note.range.map(TdcCommand::Range),
                    NoteField::AngleOnBow => note.aob.map(TdcCommand::AngleOnBow),
                    NoteField::Speed => note.speed.map(TdcCommand::TargetSpeed),
                };
                match (tdc, cmd) {
                    (None, _) => out.message = Some(self.messages.text(tx::NO_TDC).into()),
                    (_, None) => out.message = Some(self.messages.text(tx::NOTHING_TO_SEND).into()),
                    (Some(_), Some(c)) => {
                        if field == NoteField::Bearing {
                            out.commands.push(tdc_cmd(TdcCommand::OpticInput(false)));
                        }
                        out.commands.push(tdc_cmd(c));
                    }
                }
            }
            _ => {}
        }
    }

    fn apply_fire(
        &mut self,
        action: AttackAction,
        ctx: &AttackContext<'_>,
        fire: &mut FireControl,
        out: &mut AttackOutcome,
        st: &Step<'_>,
    ) {
        let snap = st.snap;
        let player = st.player;
        let tdc = st.tdc;
        match action {
            AttackAction::Fire => {
                if let Some(boat) = snap.unit(player.id) {
                    let at = Instruments {
                        player,
                        heading: boat.heading,
                        depth: player.keel_depth,
                        periscope_depth: periscope_depth(player),
                        view_bearing: ctx.view_bearing,
                    };
                    out.commands = tdc_fire_commands(&at, fire);
                    // A shut tube is opened first and the shot waits for it
                    // (`weapons::Door`): the weapons officer reports the opening.
                    let limit = player.depths.torpedo_launch;
                    let too_deep = limit > 0.0 && player.keel_depth > limit;
                    let tubes =
                        door_tubes(tdc.map(|t| (t.tdc.salvo, t.tdc.salvo_tubes)), fire.tube);
                    let mut lines: Vec<String> = tubes
                        .into_iter()
                        .filter(|&t| {
                            player.tubes.get(usize::from(t)).is_some_and(|v| {
                                v.loaded.is_some() && v.reload_seconds <= 0.0 && v.door < 1.0
                            })
                        })
                        .map(|t| self.tube_door_line(true, t + 1))
                        .filter(|l| !l.is_empty())
                        .collect();
                    if !too_deep && !lines.is_empty() && !out.commands.is_empty() {
                        out.message = Some(lines.remove(0));
                        out.more = lines;
                    }
                }
            }
            AttackAction::TubeDoor(open) => {
                // Every tube of the salvo selection at once, each with its line (the observer,
                // 2026-12-13, screenshots); the doors move in the simulation
                // (`weapons::DOOR_SECONDS`) and the model's doors follow them. Below the
                // launch depth the simulation refuses an opening and says so itself.
                let selected = tdc.map_or(fire.tube, |t| t.tdc.tube);
                let tubes = door_tubes(tdc.map(|t| (t.tdc.salvo, t.tdc.salvo_tubes)), selected);
                let limit = player.depths.torpedo_launch;
                let refused = open && limit > 0.0 && player.keel_depth > limit;
                let mut lines = Vec::new();
                for tube in tubes
                    .into_iter()
                    .filter(|&t| player.tubes.is_empty() || usize::from(t) < player.tubes.len())
                {
                    let n = tube + 1;
                    // Only a loaded tube opens (the simulation ignores the order otherwise).
                    let view = player.tubes.get(usize::from(tube));
                    let refusal = view.filter(|_| open).and_then(|v| {
                        use opensh_gamesound::speech::{Report, TubeState};
                        let state = if v.reload_seconds > 0.0 {
                            TubeState::Loading
                        } else if v.loaded.is_none() {
                            TubeState::Empty
                        } else {
                            return None;
                        };
                        Some(Report::TubeStatus { tube, state }.text(&self.messages))
                    });
                    if let Some(line) = refusal {
                        lines.push(line);
                        continue;
                    }
                    out.commands.push(Command::Weapons(
                        opensh_sim::weapons::WeaponsCommand::TubeDoor { tube, open },
                    ));
                    let line = self.tube_door_line(open, n);
                    if !line.is_empty() {
                        lines.push(line);
                    }
                }
                if !refused && !lines.is_empty() {
                    out.message = Some(lines.remove(0));
                    out.more = lines;
                }
            }
            _ => {}
        }
    }

    fn apply_salvo(
        &mut self,
        action: AttackAction,
        fire: &mut FireControl,
        out: &mut AttackOutcome,
        st: &Step<'_>,
    ) {
        let tdc = st.tdc;
        match action {
            AttackAction::WeaponsScreen(show) => {
                self.weapons_screen = show.unwrap_or(!self.weapons_screen);
                if !self.weapons_screen {
                    self.torpedo_card = None;
                }
            }
            AttackAction::TorpedoCard(t) => self.torpedo_card = t,
            AttackAction::Tube(t) => {
                fire.tube = t;
                out.commands.push(tdc_cmd(TdcCommand::Tube(t)));
            }
            AttackAction::Salvo(on) => out.commands.push(tdc_cmd(TdcCommand::Salvo(on))),
            AttackAction::SalvoPreset(n) => {
                let mask = tdc
                    .and_then(|t| t.salvo_presets.get(usize::from(n).checked_sub(1)?).copied())
                    .map_or(0, |p| p.mask());
                if mask != 0 {
                    out.commands.push(tdc_cmd(TdcCommand::SalvoTubes(mask)));
                    out.commands.push(tdc_cmd(TdcCommand::Salvo(true)));
                }
            }
            AttackAction::ToggleSalvo => {
                let on = tdc.is_some_and(|t| t.tdc.salvo);
                out.commands.push(tdc_cmd(TdcCommand::Salvo(!on)));
            }
            AttackAction::NextSalvoPreset => {
                if let Some(t) = tdc.filter(|t| !t.salvo_presets.is_empty()) {
                    let n = t.salvo_presets.len();
                    let at = t
                        .salvo_presets
                        .iter()
                        .position(|p| t.tdc.salvo && p.mask() == t.tdc.salvo_tubes);
                    let next = at.map_or(0, |i| (i + 1) % n);
                    let mask = t.salvo_presets[next].mask();
                    if mask != 0 {
                        out.commands.push(tdc_cmd(TdcCommand::SalvoTubes(mask)));
                        out.commands.push(tdc_cmd(TdcCommand::Salvo(true)));
                    }
                }
            }
            AttackAction::ToggleSalvoTube(t) => {
                let mask = tdc.map_or(0, |t| t.tdc.salvo_tubes) ^ (1 << t.min(15));
                out.commands.push(tdc_cmd(TdcCommand::SalvoTubes(mask)));
            }
            AttackAction::SalvoTubes(mask) => {
                out.commands.push(tdc_cmd(TdcCommand::SalvoTubes(mask)));
                out.commands.push(tdc_cmd(TdcCommand::Salvo(mask != 0)));
            }
            _ => {}
        }
    }

    fn apply_pattern(
        &mut self,
        action: AttackAction,
        fire: &mut FireControl,
        out: &mut AttackOutcome,
        st: &Step<'_>,
    ) {
        let tdc = st.tdc;
        match action {
            AttackAction::SetSpread(s) => {
                out.commands
                    .push(tdc_cmd(TdcCommand::Spread(s.clamp(0.0, MAX_SPREAD))));
            }
            AttackAction::StepSpread(d) => {
                let s = tdc.map_or(0.0, |t| t.tdc.spread) + d;
                out.commands
                    .push(tdc_cmd(TdcCommand::Spread(s.clamp(0.0, MAX_SPREAD))));
            }
            AttackAction::SetDepth(d) => {
                fire.depth = d.clamp(TORPEDO_DEPTH_RANGE.0, TORPEDO_DEPTH_RANGE.1);
                out.commands.push(tdc_cmd(TdcCommand::Depth(fire.depth)));
            }
            AttackAction::StepDepth(d) => {
                fire.change_depth(d);
                out.commands.push(tdc_cmd(TdcCommand::Depth(fire.depth)));
            }
            AttackAction::NextSpeedSetting => {
                fire.next_speed(SPEED_SETTINGS);
                out.commands
                    .push(tdc_cmd(TdcCommand::SpeedSetting(fire.speed)));
            }
            AttackAction::StepStraightRun(d) => {
                let run = tdc
                    .and_then(|t| t.tdc.pattern.straight_run)
                    .unwrap_or(1000.0 - d);
                out.commands
                    .push(tdc_cmd(TdcCommand::StraightRun(Some((run + d).max(0.0)))));
            }
            AttackAction::StraightRunAuto => {
                out.commands.push(tdc_cmd(TdcCommand::StraightRun(None)));
            }
            AttackAction::StepLeg(d) => {
                let leg = tdc.and_then(|t| t.tdc.pattern.leg).unwrap_or(800.0 - d);
                out.commands
                    .push(tdc_cmd(TdcCommand::PatternLeg(Some((leg + d).max(1.0)))));
            }
            AttackAction::LegAuto => out.commands.push(tdc_cmd(TdcCommand::PatternLeg(None))),
            AttackAction::TogglePatternSide => {
                let starboard = tdc.is_none_or(|t| t.tdc.pattern.starboard);
                out.commands
                    .push(tdc_cmd(TdcCommand::PatternStarboard(!starboard)));
            }
            AttackAction::StepSecondGyro(d) => {
                let g = tdc.map_or(0.0, |t| t.tdc.pattern.second_gyro) + d;
                out.commands
                    .push(tdc_cmd(TdcCommand::SecondGyro(wrap_pi(g))));
            }
            AttackAction::StepPatternAngle(d) => {
                let a = tdc.map_or(0.0, |t| t.tdc.pattern.angle) + d;
                out.commands
                    .push(tdc_cmd(TdcCommand::PatternAngle(a.clamp(0.0, PI))));
            }
            AttackAction::TogglePistol => {
                let next = match tdc.map(|t| t.tdc.pistol) {
                    Some(Pistol::Impact) => Pistol::Magnetic,
                    _ => Pistol::Impact,
                };
                out.commands.push(tdc_cmd(TdcCommand::Pistol(next)));
            }
            _ => {}
        }
    }

    fn apply_book(
        &mut self,
        action: AttackAction,
        ctx: &AttackContext<'_>,
        out: &mut AttackOutcome,
        st: &Step<'_>,
    ) {
        let snap = st.snap;
        match action {
            AttackAction::BookOpen(open) => self.book.open = open,
            AttackAction::BookToggle => self.book.open = !self.book.open,
            AttackAction::BookTurn(d) => self.book.turn(d),
            AttackAction::BookPage(p) if p < self.book.len() => self.book.page = p,
            AttackAction::Identify => out.message = Some(self.identify()),
            AttackAction::IdentifyTarget => {
                let class = self
                    .card_target(ctx)
                    .and_then(|t| snap.unit(t))
                    .map(|u| u.class.clone());
                out.message = Some(match class {
                    None => self.messages.text(tx::NO_TARGET_TO_IDENTIFY).into(),
                    Some(c) => match self.book.find(&c) {
                        Some(page) => {
                            self.book.page = page;
                            self.book.open = true;
                            self.identify()
                        }
                        None => self.messages.line(tx::NOT_IN_MANUAL, &[&c]),
                    },
                });
            }
            _ => {}
        }
    }
}
