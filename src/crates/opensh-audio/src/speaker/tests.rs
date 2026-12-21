use super::*;

/// The queue with a single voice (the rules apart from the voice count).
const ONE_VOICE: QueueSettings = QueueSettings {
    max_speakers: 1,
    urgent_priority: 2,
    max_pending: 8,
    gap: 0.4,
};

fn req(speaker: u32, priority: u8, file: &str) -> SpeechRequest {
    SpeechRequest {
        speaker,
        priority,
        timeout: 20.0,
        channel: Channel::Direct,
        files: vec![file.to_string()],
    }
}

/// Queues `r` at time `t` (game and audio clock alike).
fn push(q: &mut SpeechQueue, r: SpeechRequest, t: f64) -> bool {
    q.set_game_time(t);
    q.push(r)
}

/// Polls at time `t` (game and audio clock alike).
fn poll(q: &mut SpeechQueue, t: f64) -> Vec<Action> {
    q.set_game_time(t);
    q.poll(t)
}

fn started(actions: &[Action]) -> Vec<String> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Start { request, .. } => Some(request.files[0].clone()),
            Action::Interrupt { .. } => None,
        })
        .collect()
}

fn start_token(actions: &[Action]) -> u64 {
    actions
        .iter()
        .find_map(|a| match a {
            Action::Start { token, .. } => Some(*token),
            Action::Interrupt { .. } => None,
        })
        .unwrap()
}

/// The watch officer's next report waits out his rest, those coming meanwhile merged into
/// one; an order's echo and another officer do not wait.
#[test]
fn a_speaker_rests_before_his_next_report() {
    let mut q = SpeechQueue::new(QueueSettings::default());
    q.set_rest(1, 5.0);
    push(&mut q, req(1, 4, "ship"), 0.0);
    let t = start_token(&poll(&mut q, 0.0));
    q.set_duration(t, 3.0, 0.0);
    for k in 1..=6 {
        push(&mut q, req(1, 4, "ship"), f64::from(k) * 0.5);
    }
    assert_eq!(q.pending_len(), 1, "merged");
    assert!(poll(&mut q, 4.0).is_empty(), "silent, but not ready yet");
    push(&mut q, req(2, 4, "sound"), 4.0);
    assert_eq!(started(&poll(&mut q, 4.0)), ["sound"]);
    push(&mut q, req(1, 3, "echo"), 5.0);
    let t = start_token(&poll(&mut q, 5.0));
    q.set_duration(t, 1.0, 5.0);
    assert!(poll(&mut q, 10.9).is_empty(), "rested from the echo");
    assert_eq!(started(&poll(&mut q, 11.1)), ["ship"]);
}

#[test]
fn one_at_a_time_by_priority_then_age() {
    let mut q = SpeechQueue::new(ONE_VOICE);
    push(&mut q, req(1, 6, "a"), 0.0);
    push(&mut q, req(2, 4, "b"), 0.0);
    push(&mut q, req(3, 6, "c"), 0.0);
    assert!(push(&mut q, req(1, 6, "a"), 0.1), "merged");
    assert_eq!(q.pending_len(), 3);
    let a = poll(&mut q, 0.0);
    assert_eq!(started(&a), ["b"]);
    q.set_duration(start_token(&a), 1.0, 0.0);
    assert!(poll(&mut q, 1.2).is_empty(), "still in the pause");
    let a = poll(&mut q, 1.5);
    assert_eq!(started(&a), ["a"]);
    q.set_duration(start_token(&a), 1.0, 1.5);
    assert_eq!(started(&poll(&mut q, 3.0)), ["c"]);
}

#[test]
fn urgent_interrupts_chatter_not_urgent() {
    let mut q = SpeechQueue::new(QueueSettings {
        urgent_priority: 2,
        ..ONE_VOICE
    });
    push(&mut q, req(1, 6, "chatter"), 0.0);
    let a = poll(&mut q, 0.0);
    q.set_duration(start_token(&a), 5.0, 0.0);
    push(&mut q, req(2, 3, "report"), 0.5);
    assert!(poll(&mut q, 0.5).is_empty(), "a priority 3 report waits");
    push(&mut q, req(3, 1, "flooding"), 1.0);
    let a = poll(&mut q, 1.0);
    assert!(matches!(a[0], Action::Interrupt { .. }));
    assert_eq!(started(&a), ["flooding"]);
    q.set_duration(start_token(&a), 2.0, 1.0);
    push(&mut q, req(4, 2, "impact"), 1.5);
    assert!(poll(&mut q, 1.5).is_empty(), "urgent does not cut urgent");
    assert_eq!(started(&poll(&mut q, 3.5)), ["impact"]);
}

#[test]
fn same_speaker_never_overlaps_with_two_voices() {
    let mut q = SpeechQueue::new(QueueSettings {
        max_speakers: 2,
        ..QueueSettings::default()
    });
    push(&mut q, req(1, 5, "x"), 0.0);
    push(&mut q, req(1, 5, "y"), 0.0);
    push(&mut q, req(2, 5, "z"), 0.0);
    let a = poll(&mut q, 0.0);
    assert_eq!(started(&a), ["x", "z"]);
    assert_eq!(q.pending_len(), 1);
    // Speaker 1 urgent while speaking chatter: replaces it.
    push(&mut q, req(1, 1, "u"), 0.1);
    let a = poll(&mut q, 0.1);
    assert_eq!(started(&a), ["u"]);
    assert_eq!(q.active().iter().filter(|a| a.speaker == 1).count(), 1);
}

#[test]
fn each_speaker_has_his_own_bounded_list() {
    let mut q = SpeechQueue::new(QueueSettings {
        max_pending: 2,
        ..ONE_VOICE
    });
    push(&mut q, req(9, 5, "speaking"), 0.0);
    let a = poll(&mut q, 0.0);
    q.set_duration(start_token(&a), 30.0, 0.0);
    assert!(push(&mut q, req(1, 4, "a"), 0.0));
    assert!(push(&mut q, req(1, 9, "low"), 0.0));
    assert!(push(&mut q, req(1, 3, "high"), 0.0));
    // Speaker 1's list is full: his least urgent went; speaker 2's list is his own.
    let files = |q: &SpeechQueue, s| -> Vec<String> {
        q.waiting(s).iter().map(|r| r.files[0].clone()).collect()
    };
    assert_eq!(files(&q, 1), ["high", "a"]);
    assert!(
        !push(&mut q, req(1, 9, "lower"), 0.0),
        "the newcomer is the least urgent"
    );
    assert!(push(&mut q, req(2, 9, "b"), 0.0));
    assert!(push(&mut q, req(2, 9, "c"), 0.0));
    assert_eq!(files(&q, 2), ["b", "c"]);
    assert_eq!(q.pending_len(), 4);
    q.clear();
    assert!(q.is_idle());
}

#[test]
fn a_report_already_waiting_is_merged() {
    let mut q = SpeechQueue::new(ONE_VOICE);
    push(&mut q, req(9, 1, "speaking"), 0.0);
    let a = poll(&mut q, 0.0);
    q.set_duration(start_token(&a), 600.0, 0.0);
    let contact = |p, bearing: &str| SpeechRequest {
        files: vec!["contact".into(), bearing.into()],
        ..req(1, p, "")
    };
    push(&mut q, contact(5, "045"), 0.0);
    push(&mut q, req(1, 5, "other"), 1.0);
    // The same report again with a newer bearing and more urgent: one entry, the new
    // words, the more urgent priority.
    assert!(push(&mut q, contact(3, "050"), 2.0));
    assert_eq!(q.pending_len(), 2);
    let w = q.waiting(1);
    assert_eq!(w[0].files, ["contact", "050"]);
    assert_eq!(w[0].priority, 3);
    // Less urgent again: keeps the priority and its place before "other".
    push(&mut q, contact(7, "055"), 3.0);
    let w = q.waiting(1);
    assert_eq!((w[0].files[1].as_str(), w[0].priority), ("055", 3));
    assert_eq!(w[1].files, ["other"]);
}

#[test]
fn reports_time_out_in_game_minutes() {
    let mut q = SpeechQueue::new(ONE_VOICE);
    push(&mut q, req(9, 1, "speaking"), 0.0);
    let a = poll(&mut q, 0.0);
    q.set_duration(start_token(&a), 1.0e6, 0.0);
    let mut short = req(1, 4, "five minutes");
    short.timeout = 5.0 * 60.0;
    push(&mut q, short, 0.0);
    push(&mut q, req(2, 4, "twenty minutes"), 0.0);
    q.pending.get_mut(&2).unwrap()[0].request.timeout = 20.0 * 60.0;
    // At 1024× one real second is 1024 game seconds: one real second later (audio
    // clock 1 s) the five-minute report is gone, the twenty-minute one waits.
    q.set_game_time(1024.0);
    q.poll(1.0);
    assert_eq!(q.pending_len(), 1);
    assert_eq!(q.waiting(2).len(), 1);
    q.set_game_time(20.0 * 60.0 + 1.0);
    q.poll(3.1);
    assert_eq!(q.pending_len(), 0, "past its timeout: dropped silently");
    // A clock set back (a loaded game) restarts the ages.
    let mut late = req(3, 4, "late");
    late.timeout = 60.0;
    q.push(late);
    q.set_game_time(10.0);
    q.poll(3.2);
    q.set_game_time(65.0);
    q.poll(3.3);
    assert_eq!(q.pending_len(), 1);
    q.set_game_time(71.0);
    q.poll(3.4);
    assert_eq!(q.pending_len(), 0);
}

#[test]
fn an_utterance_is_said_whole_and_in_order() {
    let mut q = SpeechQueue::new(QueueSettings::default());
    let long = SpeechRequest {
        files: vec!["contact".into(), "0".into(), "4".into(), "5_end".into()],
        ..req(1, 5, "")
    };
    push(&mut q, long.clone(), 0.0);
    push(&mut q, req(1, 5, "second"), 0.0);
    let a = poll(&mut q, 0.0);
    let Action::Start { token, request } = &a[0] else {
        panic!("{a:?}");
    };
    assert_eq!(request.files, long.files, "every piece, in order");
    q.set_duration(*token, 3.0, 0.0);
    // The speaker's next report waits for the whole utterance and its pause.
    assert!(poll(&mut q, 1.0).is_empty());
    assert!(poll(&mut q, 3.2).is_empty());
    assert_eq!(started(&poll(&mut q, 3.5)), ["second"]);
}

#[test]
fn two_voices_at_once_and_only_the_alarm_cuts_in() {
    let mut q = SpeechQueue::new(QueueSettings::default());
    push(&mut q, req(1, 4, "contact"), 0.0);
    push(&mut q, req(2, 2, "impact"), 0.0);
    push(&mut q, req(3, 3, "pinging"), 0.0);
    let a = poll(&mut q, 0.0);
    assert_eq!(
        started(&a),
        ["impact", "pinging"],
        "two officers talk at once"
    );
    for t in a.iter().filter_map(|a| match a {
        Action::Start { token, .. } => Some(*token),
        Action::Interrupt { .. } => None,
    }) {
        q.set_duration(t, 4.0, 0.0);
    }
    assert!(
        poll(&mut q, 1.0).is_empty(),
        "a third waits, priority 2 cuts nobody short"
    );
    push(&mut q, req(4, 2, "urgent"), 1.0);
    assert!(poll(&mut q, 1.0).is_empty());
    push(&mut q, req(5, 1, "crash dive"), 1.5);
    let a = poll(&mut q, 1.5);
    assert!(matches!(a[0], Action::Interrupt { .. }), "{a:?}");
    assert_eq!(started(&a), ["crash dive"]);
    assert_eq!(q.active().len(), 2);
}

/// The files each speaker waits to say, in order.
fn lists(q: &SpeechQueue) -> Vec<(u32, Vec<String>)> {
    [1, 2]
        .into_iter()
        .map(|s| {
            let files = q.waiting(s).iter().map(|r| r.files.join(" ")).collect();
            (s, files)
        })
        .collect()
}

#[test]
fn waiting_reports_survive_a_snapshot_with_their_order_and_ages() {
    let mut q = SpeechQueue::new(ONE_VOICE);
    let timed = |speaker, priority, file: &str, timeout: f32| SpeechRequest {
        timeout,
        channel: Channel::Intercom,
        files: vec![file.to_string(), "045".to_string()],
        ..req(speaker, priority, file)
    };
    push(&mut q, timed(1, 5, "a", 100.0), 0.0);
    push(&mut q, timed(2, 5, "b", 20.0), 10.0);
    push(&mut q, timed(1, 3, "c", 100.0), 20.0);
    q.set_game_time(25.0);
    let snap = q.snapshot();
    assert_eq!(snap.game, 25.0);
    let queued: Vec<(String, f64)> = snap
        .waiting
        .iter()
        .map(|r| (r.request.files[0].clone(), r.queued))
        .collect();
    assert_eq!(
        queued,
        [("a".into(), 0.0), ("b".into(), 10.0), ("c".into(), 20.0)]
    );
    // Into a fresh queue: the same lists in the same order, the same ages, the clock set.
    let mut back = SpeechQueue::new(ONE_VOICE);
    back.restore(&snap);
    assert_eq!(back.game_time(), 25.0);
    assert_eq!(back.snapshot(), snap);
    assert_eq!(lists(&back), lists(&q));
    assert_eq!(
        lists(&back),
        [
            (1, vec!["c 045".into(), "a 045".into()]),
            (2, vec!["b 045".into()])
        ]
    );
    assert_eq!(back.waiting(1)[0].channel, Channel::Intercom);
    // Both run on alike: "b" is past its 20 s at 31 s and goes at the next poll; the rest
    // are said in the same order.
    for t in [31.0, 40.0, 50.0] {
        let (a, b) = (poll(&mut q, t), poll(&mut back, t));
        assert_eq!(started(&a), started(&b), "at {t}");
        for (x, y) in [(&a, &mut q), (&b, &mut back)] {
            if let Some(token) = x.iter().find_map(|a| match a {
                Action::Start { token, .. } => Some(*token),
                Action::Interrupt { .. } => None,
            }) {
                y.set_duration(token, 1.0, t);
            }
        }
        if t == 31.0 {
            assert_eq!(started(&b), ["c"]);
            assert!(back.waiting(2).is_empty(), "past its timeout: dropped");
        }
    }
    assert!(back.is_idle() && q.is_idle());
}

#[test]
fn the_utterance_being_said_at_a_save_is_said_again_from_its_start() {
    let mut q = SpeechQueue::new(ONE_VOICE);
    let long = SpeechRequest {
        files: vec!["contact".into(), "0".into(), "4".into(), "5_end".into()],
        ..req(1, 5, "")
    };
    push(&mut q, long.clone(), 0.0);
    let second = SpeechRequest {
        timeout: 100.0,
        ..req(1, 5, "second")
    };
    push(&mut q, second, 1.0);
    let a = poll(&mut q, 2.0);
    q.set_duration(start_token(&a), 600.0, 2.0);
    // Saved while the first is being said (its age counted from the save).
    q.set_game_time(30.0);
    let snap = q.snapshot();
    assert_eq!(snap.waiting.len(), 2);
    assert_eq!(snap.waiting[0].request, long);
    assert_eq!(snap.waiting[0].queued, 30.0);
    assert_eq!(snap.waiting[1].queued, 1.0);
    let mut back = SpeechQueue::new(ONE_VOICE);
    back.restore(&snap);
    assert!(
        back.active().is_empty(),
        "nothing is being said after a load"
    );
    let a = poll(&mut back, 30.0);
    let Action::Start { request, .. } = &a[0] else {
        panic!("{a:?}");
    };
    assert_eq!(request, &long, "every piece again, from the first");
    assert_eq!(back.waiting(1)[0].files, ["second"]);
    // An utterance ended is not saved again.
    let token = q.active()[0].token;
    q.finish(token);
    assert_eq!(q.snapshot().waiting.len(), 1);
}

#[test]
fn a_report_without_voice_lines_is_not_restored() {
    let snap = SpeechSnapshot {
        game: 5.0,
        waiting: vec![
            WaitingReport {
                request: SpeechRequest {
                    files: Vec::new(),
                    ..req(1, 5, "")
                },
                queued: 1.0,
            },
            WaitingReport {
                request: req(2, 5, "kept"),
                queued: f64::NAN,
            },
        ],
    };
    let mut q = SpeechQueue::new(ONE_VOICE);
    q.restore(&snap);
    assert_eq!(q.pending_len(), 1);
    // A time that does not read counts from the clock.
    assert_eq!(q.snapshot().waiting[0].queued, 5.0);
}

#[test]
fn intercom_filter_cuts_lows_and_highs() {
    let rate = 44_100u32;
    let n = rate as usize / 2;
    let mix = PcmBuffer {
        sample_rate: rate,
        channels: 1,
        samples: (0..n)
            .map(|i| {
                let t = i as f32 / rate as f32;
                let s = [60.0f32, 1000.0, 12_000.0]
                    .iter()
                    .map(|hz| (t * hz * std::f32::consts::TAU).sin())
                    .sum::<f32>();
                (s * 3000.0) as i16
            })
            .collect(),
    };
    // Power at one frequency over the second half (Goertzel).
    let power = |b: &PcmBuffer, hz: f32| {
        let w = std::f32::consts::TAU * hz / rate as f32;
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for x in &b.samples[n / 2..] {
            let s0 = f32::from(*x) + 2.0 * w.cos() * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2
    };
    let out = intercom_filter(&mix);
    assert_eq!(out.samples.len(), n);
    let ratio = |b: &PcmBuffer, hz: f32| power(b, hz) / power(b, 1000.0);
    // Input: equal parts. Output: 60 Hz and 12 kHz at least 20 dB under 1 kHz.
    assert!(ratio(&mix, 60.0) > 0.5 && ratio(&mix, 12_000.0) > 0.5);
    assert!(ratio(&out, 60.0) < 0.01, "{}", ratio(&out, 60.0));
    assert!(ratio(&out, 12_000.0) < 0.01, "{}", ratio(&out, 12_000.0));
    let peak = |b: &PcmBuffer| b.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
    assert!(peak(&out).abs_diff(peak(&mix)) <= 2, "peak kept");
}
