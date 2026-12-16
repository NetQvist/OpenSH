use super::*;

impl Hud {
    /// The strip's frame from the model: hidden items, the strip itself, the stations
    /// column, officers and order rows, the station title and the instrument pairs.
    pub(in crate::hud) fn update_bar(&mut self, ui: &Ui, model: &HudModel) {
        let st = &mut self.state;
        let it = &self.items;
        for &h in &it.hidden {
            st.set_visible(h, false);
        }
        let strip = !stations::without_strip(model.station);
        for &g in &it.strip {
            st.set_visible(g, strip);
        }
        // Stations that cannot be manned now: their buttons disabled.
        for &(id, s) in &it.station_buttons {
            st.set_enabled(id, !model.unavailable.contains(&s));
        }
        // Officers, their category rows and the open order row; an officer off his post
        // is disabled and his row closed.
        if self
            .officer
            .is_some_and(|o| model.officers_away.contains(&o))
        {
            self.officer = None;
        }
        for &(o, button, _) in &it.officers {
            st.set_enabled(button, !model.officers_away.contains(&o));
        }
        for &(o, button, menu) in &it.officers {
            let on = self.officer == Some(o);
            st.set_selected(button, on);
            show(st, menu, on);
        }
        for &p in &it.popups {
            st.set_visible(p, self.popup == Some(p));
        }
        let officer_button = self
            .officer
            .and_then(|o| it.officers.iter().find(|e| e.0 == o).map(|e| e.1));
        if let Some(s) = it.selection {
            st.set_visible(s, officer_button.is_some());
            st.set_follow(s, officer_button);
        }
        // Title: up for a few seconds after each change ([`TITLE_SECONDS`]).
        let title = model.title.unwrap_or(model.station.title_string());
        if self.title_shown != Some(title) {
            self.title_shown = Some(title);
            self.title_age = 0.0;
        }
        if let Some(t) = it.title {
            st.set_text(t, ui.menu_string(title));
        }
        if let Some(b) = it.title_box
            && self.title_age < TITLE_SECONDS
        {
            let text = ui.menu_string(title);
            let width = b.font.and_then(|f| ui.fonts.get(f)).map(|f| {
                crate::draw::text_lines(&text)
                    .iter()
                    .map(|l| f.line_width(l))
                    .fold(0.0, f32::max)
            });
            st.set_canvas_rect(b.id, Some(b.fit(width)));
        }
        if let Some(g) = it.title_group {
            st.set_visible(g, self.title_age < TITLE_SECONDS);
        }
        // Instrument pairs.
        for (i, &(a, b)) in it.pairs.iter().enumerate() {
            show(st, a, !self.alternative[i]);
            show(st, b, self.alternative[i]);
        }
    }

    /// The strip's values from the model: readouts, clock, compression, silent running,
    /// stealth meter or visibility report, message log and the dials' needles.
    pub(in crate::hud) fn update_readouts(&mut self, ui: &Ui, model: &HudModel) {
        let st = &mut self.state;
        let shown = &mut self.shown;
        let it = &self.items;
        let target_speed = model.ordered_speed;
        let speed = model.speed.abs();
        readout(
            st,
            shown,
            it.knots,
            bits(speed),
            || format("%.0f", &[Arg::Float(f64::from(speed))]),
            target_speed.is_some_and(|t| (t - model.speed).abs() > 0.5),
        );
        let rudder = model.rudder.abs();
        readout(
            st,
            shown,
            it.degrees,
            bits(rudder),
            || format("%.0f", &[Arg::Float(f64::from(rudder))]),
            model
                .ordered_course
                .is_some_and(|c| angle_diff(c, model.heading).abs() > 1.0),
        );
        if let Some(side) = it.side {
            let starboard = model.rudder > 0.5;
            if shown.changed(side, u64::from(starboard)) {
                let id = if starboard {
                    STARBOARD_STRING
                } else {
                    PORT_STRING
                };
                let s = ui.strings.get(id).unwrap_or("");
                st.set_text(side, crate::format::first_alternative(s).to_string());
            }
        }
        let depth = model.depth.max(0.0);
        readout(
            st,
            shown,
            it.meters,
            bits(depth),
            || format("%.0f", &[Arg::Float(f64::from(depth))]),
            (model.ordered_depth - model.depth).abs() > 0.5,
        );
        if model.crush_warning()
            && let Some(m) = it.meters
        {
            st.set_text_highlight(m, Some((0, [0xFF, 0x20, 0x20, 0xFF])));
        }
        // Clock and compression.
        let minutes = (model.clock.rem_euclid(86_400.0) / 60.0) as i64;
        let (hour, minute) = (minutes / 60, minutes % 60);
        readout(
            st,
            shown,
            it.hour,
            hour as u64,
            || format("%02d", &[Arg::Int(hour)]),
            false,
        );
        readout(
            st,
            shown,
            it.minute,
            minute as u64,
            || format("%02d", &[Arg::Int(minute)]),
            false,
        );
        let x = if model.paused { 0 } else { model.compression };
        let red = compression_red(model.compression_at_max && !model.paused);
        for item in [it.x_green, it.x_red] {
            readout(st, shown, item, u64::from(x), || x.to_string(), false);
        }
        show(st, it.x_green, !red);
        show(st, it.x_red, red);
        self.update_status(ui, model);
    }

    /// The strip's lower values from the model: silent running, stealth meter or
    /// visibility report, message log and the dials' needles.
    fn update_status(&mut self, ui: &Ui, model: &HudModel) {
        let st = &mut self.state;
        let shown = &mut self.shown;
        let it = &self.items;
        // Silent running sign and stealth meter (levels listed loudest first).
        show(st, it.silent, model.silent_running);
        if it.fog.iter().any(Option::is_some) {
            // The packs rename the realism switch `NoNoiseMeter` "No visibility report"
            // (string 2325, data); GWX hides it deep (`HudModel::visibility_hidden`).
            let on = !model.noise_meter_hidden && !model.visibility_hidden;
            let shown = report_level(model.visibility, model.wind_speed);
            for (i, f) in it.fog.iter().enumerate() {
                if let Some(f) = *f {
                    st.set_visible(f, on && i == shown);
                }
            }
        }
        if !it.stealth.is_empty() {
            let level = match stealth_held(shown.stealth, self.clock) {
                Some(level) => level,
                None => {
                    let level = stealth_level(&it.stealth, model.detection_time);
                    shown.stealth = Some((self.clock, level));
                    level
                }
            };
            for (i, &(s, _)) in it.stealth.iter().enumerate() {
                st.set_visible(s, i == level && !model.noise_meter_hidden);
            }
        }
        // Message log (laid out again only on a new revision).
        if let Some(m) = it.messages
            && shown.log != Some(model.log.revision())
        {
            shown.log = Some(model.log.revision());
            let id = ui.tree.layout.items[m].id;
            let text: Vec<String> = model.log.iter().map(log_line).collect();
            let newest = text.len().saturating_sub(1);
            st.set_text(id, text.join("|"));
            st.set_text_highlight(id, (!text.is_empty()).then_some((newest, ORANGE)));
        }
        // Dials.
        for d in &self.dials {
            set_dial(st, d, model);
        }
        if let Some(drag) = self.drag {
            let d = &self.dials[drag.dial];
            if let Some(new) = d.def.new_needle {
                st.set_angle(new, d.def.angle(drag.value));
                st.set_visible(new, true);
            }
        }
    }
}

/// One message log line: `hh:mm RO: text` (single spaces: the original's role and text
/// columns start about 12 and 24 px left of where double spaces put them, observed),
/// without the role column when the line has no role.
pub(super) fn log_line(l: &LogLine) -> String {
    let text = l.text.replace('|', " ");
    if l.role.trim().is_empty() {
        format!("{:02}:{:02} {}", l.time.0, l.time.1, text)
    } else {
        format!("{:02}:{:02} {}: {}", l.time.0, l.time.1, l.role, text)
    }
}
