//! The wire format: frames and the messages' binary encoding.
//!
//! A frame is a `u32` little-endian payload length, then the payload. A payload is a `u8`
//! tag, then the message's fields: integers little-endian at fixed width, strings as a `u32`
//! length and UTF-8, vectors as a `u32` count and the items, bools as one byte, `f64` as its
//! bits. Decoding never panics: cut, flipped or random bytes give a [`CodecError`]. A length
//! word over [`MAX_FRAME`] or over the bytes left is refused, and a count is checked against
//! the bytes its items need before anything is allocated for them. A chat line is cut to
//! [`crate::msg::MAX_CHAT_BYTES`] both ways ([`crate::msg::cut_chat`]).

use std::io::{self, Read, Write};

use crate::msg::{
    Difficulty, GameMode, GameRules, GeneratedChoices, Hello, PlayerId, PlayerInfo, Refusal,
    ResultLine, Seat, SessionSettings, Start, TickOrders, Ticks, ToClient, ToHost, cut_chat,
};

/// Largest payload a frame may carry (a start save may be several MB).
pub const MAX_FRAME: u32 = 64 * 1024 * 1024;

/// Most items a decoded list reserves room for before they are read (*ours*); a longer
/// list grows as its items arrive, so a count costs nothing until its bytes are there.
const RESERVE_ITEMS: usize = 64;

/// The fewest bytes one item of each list takes on the wire (what a count is checked
/// against).
mod least {
    /// A string: its length word.
    pub const STR: usize = 4;
    /// A switch: name and bool.
    pub const SWITCH: usize = STR + 1;
    /// A tunable: key and `f64`.
    pub const TUNABLE: usize = STR + 8;
    /// A seat: player and unit.
    pub const SEAT: usize = 1 + 4;
    /// A tick's orders: tick and count.
    pub const TICK_ORDERS: usize = 8 + 4;
    /// A hash: tick and hash.
    pub const HASH: usize = 8 + 4;
    /// A player: id, name, ready, boat, crew, ping.
    pub const PLAYER: usize = 1 + STR + 1 + STR + 1 + 2;
    /// A result line: player, boat, ships and four `f64`.
    pub const RESULT: usize = 1 + STR + 4 + 4 * 8;
}

/// Why bytes did not decode.
#[derive(Debug, thiserror::Error)]
pub enum CodecError {
    /// The stream failed (including an end before a frame was complete).
    #[error("i/o: {0}")]
    Io(#[from] io::Error),
    /// A frame announced more than [`MAX_FRAME`] bytes.
    #[error("frame of {0} bytes is over the limit")]
    TooLarge(u32),
    /// The payload ended inside a field.
    #[error("message cut short")]
    Truncated,
    /// A tag or enum byte no variant has.
    #[error("unknown {what} {tag}")]
    BadTag {
        /// What the byte was meant to be.
        what: &'static str,
        /// The byte.
        tag: u8,
    },
    /// A string was not UTF-8.
    #[error("text is not UTF-8")]
    BadUtf8,
    /// Bytes remained after the message.
    #[error("{0} bytes left after the message")]
    Trailing(usize),
}

/// Writes one frame (length, payload).
///
/// # Errors
/// The stream's, or `InvalidInput` for a payload over [`MAX_FRAME`].
pub fn write_frame(w: &mut impl Write, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len())
        .ok()
        .filter(|l| *l <= MAX_FRAME)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(payload)
}

/// Reads one frame's payload.
///
/// # Errors
/// [`CodecError::TooLarge`] for a length over [`MAX_FRAME`], [`CodecError::Io`] for the
/// stream (an end before the frame is whole is `UnexpectedEof`).
pub fn read_frame(r: &mut impl Read) -> Result<Vec<u8>, CodecError> {
    let mut head = [0u8; 4];
    r.read_exact(&mut head)?;
    let len = u32::from_le_bytes(head);
    if len > MAX_FRAME {
        return Err(CodecError::TooLarge(len));
    }
    // Grow with what arrives, so a bogus length costs nothing.
    let mut buf = Vec::new();
    r.by_ref().take(u64::from(len)).read_to_end(&mut buf)?;
    if buf.len() != len as usize {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
    }
    Ok(buf)
}

/// Reads frames from a socket with a read timeout, keeping a half-read frame between
/// calls. (A blocked read is not woken by a shutdown on every platform, so connection
/// threads poll and look at their stop flag in between.)
#[derive(Debug, Default)]
pub struct FrameReader {
    head: [u8; 4],
    have: usize,
    len: Option<usize>,
    body: Vec<u8>,
}

impl FrameReader {
    /// A reader at the start of a frame.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads what is there: `Ok(Some(payload))` for a whole frame, `Ok(None)` when the
    /// read timed out (call again).
    ///
    /// # Errors
    /// [`CodecError::TooLarge`], or the stream's (an end is `UnexpectedEof`).
    pub fn poll(&mut self, r: &mut impl Read) -> Result<Option<Vec<u8>>, CodecError> {
        loop {
            let got = match self.len {
                None => {
                    let r = r.read(&mut self.head[self.have..]);
                    r.inspect(|&n| {
                        self.have += n;
                        if n > 0 && self.have == 4 {
                            self.have = 0;
                            self.len = Some(u32::from_le_bytes(self.head) as usize);
                        }
                    })
                }
                Some(len) if self.body.len() == len => {
                    self.len = None;
                    return Ok(Some(std::mem::take(&mut self.body)));
                }
                Some(len) => {
                    let mut tmp = [0u8; 16384];
                    let want = (len - self.body.len()).min(tmp.len());
                    r.read(&mut tmp[..want]).inspect(|&n| {
                        self.body.extend_from_slice(&tmp[..n]);
                    })
                }
            };
            match got {
                Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into()),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(None);
                }
                Err(e) => return Err(e.into()),
            }
            if let Some(len) = self.len
                && len > MAX_FRAME as usize
            {
                return Err(CodecError::TooLarge(len as u32));
            }
        }
    }
}

/// A frame ready to write: length and payload in one buffer.
#[must_use]
pub fn framed(payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 4);
    v.extend_from_slice(
        &u32::try_from(payload.len())
            .unwrap_or(u32::MAX)
            .to_le_bytes(),
    );
    v.extend_from_slice(payload);
    v
}

// ---------------------------------------------------------------------------------------
// Primitive writer and reader.

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.u64(v.to_bits());
    }
    fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }
    fn len(&mut self, n: usize) {
        self.u32(u32::try_from(n).unwrap_or(u32::MAX));
    }
    fn str(&mut self, s: &str) {
        self.len(s.len());
        self.0.extend_from_slice(s.as_bytes());
    }
}

struct In<'a> {
    b: &'a [u8],
}

impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], CodecError> {
        if self.b.len() < n {
            return Err(CodecError::Truncated);
        }
        let (a, rest) = self.b.split_at(n);
        self.b = rest;
        Ok(a)
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N], CodecError> {
        let mut a = [0u8; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8, CodecError> {
        Ok(self.arr::<1>()?[0])
    }
    fn u16(&mut self) -> Result<u16, CodecError> {
        Ok(u16::from_le_bytes(self.arr()?))
    }
    fn u32(&mut self) -> Result<u32, CodecError> {
        Ok(u32::from_le_bytes(self.arr()?))
    }
    fn u64(&mut self) -> Result<u64, CodecError> {
        Ok(u64::from_le_bytes(self.arr()?))
    }
    fn f64(&mut self) -> Result<f64, CodecError> {
        Ok(f64::from_bits(self.u64()?))
    }
    fn bool(&mut self) -> Result<bool, CodecError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            tag => Err(CodecError::BadTag { what: "bool", tag }),
        }
    }
    /// An item count of a list whose items take at least `least` bytes each: a count whose
    /// items cannot fit in the bytes left is cut short before anything is allocated.
    fn count(&mut self, least: usize) -> Result<usize, CodecError> {
        let n = self.u32()? as usize;
        if n.saturating_mul(least.max(1)) > self.b.len() {
            return Err(CodecError::Truncated);
        }
        Ok(n)
    }
    fn str(&mut self) -> Result<String, CodecError> {
        let n = self.u32()? as usize;
        let bytes = self.take(n)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| CodecError::BadUtf8)
    }
    fn finish(self) -> Result<(), CodecError> {
        if self.b.is_empty() {
            Ok(())
        } else {
            Err(CodecError::Trailing(self.b.len()))
        }
    }
}

fn bad(what: &'static str, tag: u8) -> CodecError {
    CodecError::BadTag { what, tag }
}

/// Room for `n` items read one by one: at most [`RESERVE_ITEMS`] reserved up front.
fn list<T>(n: usize) -> Vec<T> {
    Vec::with_capacity(n.min(RESERVE_ITEMS))
}

// ---------------------------------------------------------------------------------------
// Shared structures.

fn put_choices(o: &mut Out, c: &GeneratedChoices) {
    o.u32(c.year_month);
    for v in [
        c.time_of_day,
        c.sea_state,
        c.precipitation,
        c.target_type,
        c.target_size,
        c.escort_size,
        c.escort_experience,
        c.air_cover,
        c.range,
    ] {
        o.u8(v);
    }
    o.u64(c.seed);
}

fn get_choices(i: &mut In) -> Result<GeneratedChoices, CodecError> {
    Ok(GeneratedChoices {
        year_month: i.u32()?,
        time_of_day: i.u8()?,
        sea_state: i.u8()?,
        precipitation: i.u8()?,
        target_type: i.u8()?,
        target_size: i.u8()?,
        escort_size: i.u8()?,
        escort_experience: i.u8()?,
        air_cover: i.u8()?,
        range: i.u8()?,
        seed: i.u64()?,
    })
}

fn put_settings(o: &mut Out, s: &SessionSettings) {
    o.str(&s.name);
    o.str(&s.password);
    o.u8(s.max_players);
    o.u8(match s.difficulty {
        Difficulty::Easy => 0,
        Difficulty::Normal => 1,
        Difficulty::Hard => 2,
        Difficulty::Realistic => 3,
    });
    match &s.mode {
        GameMode::Mission(m) => {
            o.u8(0);
            o.str(m);
        }
        GameMode::Generated(c) => {
            o.u8(1);
            put_choices(o, c);
        }
    }
    o.bool(s.free_chat);
    o.bool(s.boat_choice);
    o.bool(s.crew_choice);
    o.bool(s.unlimited_torpedoes);
    put_rules(o, &s.rules);
}

fn put_rules(o: &mut Out, r: &GameRules) {
    o.str(&r.profile);
    o.str(&r.escorts);
    o.len(r.switches.len());
    for (name, on) in &r.switches {
        o.str(name);
        o.bool(*on);
    }
    o.len(r.tunables.len());
    for (key, value) in &r.tunables {
        o.str(key);
        o.f64(*value);
    }
}

fn get_rules(i: &mut In) -> Result<GameRules, CodecError> {
    let profile = i.str()?;
    let escorts = i.str()?;
    let n = i.count(least::SWITCH)?;
    let mut switches = list(n);
    for _ in 0..n {
        switches.push((i.str()?, i.bool()?));
    }
    let n = i.count(least::TUNABLE)?;
    let mut tunables = list(n);
    for _ in 0..n {
        tunables.push((i.str()?, i.f64()?));
    }
    Ok(GameRules {
        profile,
        escorts,
        switches,
        tunables,
    })
}

fn get_settings(i: &mut In) -> Result<SessionSettings, CodecError> {
    Ok(SessionSettings {
        name: i.str()?,
        password: i.str()?,
        max_players: i.u8()?,
        difficulty: match i.u8()? {
            0 => Difficulty::Easy,
            1 => Difficulty::Normal,
            2 => Difficulty::Hard,
            3 => Difficulty::Realistic,
            t => return Err(bad("difficulty", t)),
        },
        mode: match i.u8()? {
            0 => GameMode::Mission(i.str()?),
            1 => GameMode::Generated(get_choices(i)?),
            t => return Err(bad("game mode", t)),
        },
        free_chat: i.bool()?,
        boat_choice: i.bool()?,
        crew_choice: i.bool()?,
        unlimited_torpedoes: i.bool()?,
        rules: get_rules(i)?,
    })
}

fn put_info(o: &mut Out, p: &PlayerInfo) {
    o.u8(p.id.0);
    o.str(&p.name);
    o.bool(p.ready);
    o.str(&p.boat);
    o.u8(p.crew);
    o.u16(p.ping_ms);
}

fn get_info(i: &mut In) -> Result<PlayerInfo, CodecError> {
    Ok(PlayerInfo {
        id: PlayerId(i.u8()?),
        name: i.str()?,
        ready: i.bool()?,
        boat: i.str()?,
        crew: i.u8()?,
        ping_ms: i.u16()?,
    })
}

fn put_hello(o: &mut Out, h: &Hello) {
    o.u32(h.protocol);
    o.str(&h.build);
    o.str(&h.profile);
    o.len(h.layers.len());
    for l in &h.layers {
        o.str(l);
    }
    o.u64(h.fingerprint);
    o.str(&h.name);
    o.str(&h.password);
}

fn get_hello(i: &mut In) -> Result<Hello, CodecError> {
    let protocol = i.u32()?;
    let build = i.str()?;
    let profile = i.str()?;
    let n = i.count(least::STR)?;
    let mut layers = list(n);
    for _ in 0..n {
        layers.push(i.str()?);
    }
    Ok(Hello {
        protocol,
        build,
        profile,
        layers,
        fingerprint: i.u64()?,
        name: i.str()?,
        password: i.str()?,
    })
}

fn put_refusal(o: &mut Out, r: Refusal) {
    o.u8(match r {
        Refusal::Protocol => 0,
        Refusal::Build => 1,
        Refusal::Data => 2,
        Refusal::Password => 3,
        Refusal::Full => 4,
        Refusal::Started => 5,
    });
}

fn get_refusal(i: &mut In) -> Result<Refusal, CodecError> {
    Ok(match i.u8()? {
        0 => Refusal::Protocol,
        1 => Refusal::Build,
        2 => Refusal::Data,
        3 => Refusal::Password,
        4 => Refusal::Full,
        5 => Refusal::Started,
        t => return Err(bad("refusal", t)),
    })
}

fn put_start(o: &mut Out, s: &Start) {
    o.str(&s.mission);
    o.str(&s.save);
    o.u64(s.tick);
    o.len(s.seats.len());
    for seat in &s.seats {
        o.u8(seat.player.0);
        o.u32(seat.unit);
    }
}

fn get_start(i: &mut In) -> Result<Start, CodecError> {
    let mission = i.str()?;
    let save = i.str()?;
    let tick = i.u64()?;
    let n = i.count(least::SEAT)?;
    let mut seats = list(n);
    for _ in 0..n {
        seats.push(Seat {
            player: PlayerId(i.u8()?),
            unit: i.u32()?,
        });
    }
    Ok(Start {
        mission,
        save,
        tick,
        seats,
    })
}

fn put_ticks(o: &mut Out, t: &Ticks) {
    o.u64(t.from);
    o.u64(t.to);
    o.len(t.orders.len());
    for at in &t.orders {
        o.u64(at.tick);
        o.len(at.orders.len());
        for s in &at.orders {
            o.str(s);
        }
    }
    o.len(t.hashes.len());
    for (tick, hash) in &t.hashes {
        o.u64(*tick);
        o.u32(*hash);
    }
    o.u32(t.compression);
}

fn get_ticks(i: &mut In) -> Result<Ticks, CodecError> {
    let from = i.u64()?;
    let to = i.u64()?;
    let n = i.count(least::TICK_ORDERS)?;
    let mut orders = list(n);
    for _ in 0..n {
        let tick = i.u64()?;
        let m = i.count(least::STR)?;
        let mut texts = list(m);
        for _ in 0..m {
            texts.push(i.str()?);
        }
        orders.push(TickOrders {
            tick,
            orders: texts,
        });
    }
    let n = i.count(least::HASH)?;
    let mut hashes = list(n);
    for _ in 0..n {
        hashes.push((i.u64()?, i.u32()?));
    }
    Ok(Ticks {
        from,
        to,
        orders,
        hashes,
        compression: i.u32()?,
    })
}

fn put_result(o: &mut Out, r: &ResultLine) {
    o.u8(r.player.0);
    o.str(&r.boat);
    o.u32(r.ships);
    o.f64(r.merchant_tons);
    o.f64(r.warship_tons);
    o.f64(r.renown);
    o.f64(r.seconds);
}

fn get_result(i: &mut In) -> Result<ResultLine, CodecError> {
    Ok(ResultLine {
        player: PlayerId(i.u8()?),
        boat: i.str()?,
        ships: i.u32()?,
        merchant_tons: i.f64()?,
        warship_tons: i.f64()?,
        renown: i.f64()?,
        seconds: i.f64()?,
    })
}

// ---------------------------------------------------------------------------------------
// Messages.

/// Encodes a client message (payload only; see [`framed`]).
#[must_use]
pub fn encode_to_host(m: &ToHost) -> Vec<u8> {
    let mut o = Out::default();
    match m {
        ToHost::Hello(h) => {
            o.u8(0);
            put_hello(&mut o, h);
        }
        ToHost::Chat(t) => {
            o.u8(1);
            o.str(cut_chat(t));
        }
        ToHost::Ready(b) => {
            o.u8(2);
            o.bool(*b);
        }
        ToHost::Boat(s) => {
            o.u8(3);
            o.str(s);
        }
        ToHost::Crew(c) => {
            o.u8(4);
            o.u8(*c);
        }
        ToHost::Order(s) => {
            o.u8(5);
            o.str(s);
        }
        ToHost::Compression(c) => {
            o.u8(6);
            o.u32(*c);
        }
        ToHost::Ack(t) => {
            o.u8(7);
            o.u64(*t);
        }
        ToHost::Resync => o.u8(8),
        ToHost::Leave => o.u8(9),
        ToHost::Ping(t) => {
            o.u8(10);
            o.u64(*t);
        }
    }
    o.0
}

/// Decodes a client message.
///
/// # Errors
/// A [`CodecError`] for bytes that are not exactly one message.
pub fn decode_to_host(b: &[u8]) -> Result<ToHost, CodecError> {
    let mut i = In { b };
    let m = match i.u8()? {
        0 => ToHost::Hello(get_hello(&mut i)?),
        1 => ToHost::Chat(cut_chat(&i.str()?).to_string()),
        2 => ToHost::Ready(i.bool()?),
        3 => ToHost::Boat(i.str()?),
        4 => ToHost::Crew(i.u8()?),
        5 => ToHost::Order(i.str()?),
        6 => ToHost::Compression(i.u32()?),
        7 => ToHost::Ack(i.u64()?),
        8 => ToHost::Resync,
        9 => ToHost::Leave,
        10 => ToHost::Ping(i.u64()?),
        t => return Err(bad("client message tag", t)),
    };
    i.finish()?;
    Ok(m)
}

/// Encodes a host message (payload only; see [`framed`]).
#[must_use]
pub fn encode_to_client(m: &ToClient) -> Vec<u8> {
    let mut o = Out::default();
    match m {
        ToClient::Welcome { you, settings } => {
            o.u8(0);
            o.u8(you.0);
            put_settings(&mut o, settings);
        }
        ToClient::Refused(r) => {
            o.u8(1);
            put_refusal(&mut o, *r);
        }
        ToClient::Lobby { players, settings } => {
            o.u8(2);
            o.len(players.len());
            for p in players {
                put_info(&mut o, p);
            }
            put_settings(&mut o, settings);
        }
        ToClient::Chat { from, text } => {
            o.u8(3);
            o.u8(from.0);
            o.str(cut_chat(text));
        }
        ToClient::Kicked => o.u8(4),
        ToClient::Closed => o.u8(5),
        ToClient::Locked(s) => {
            o.u8(6);
            o.u8(*s);
        }
        ToClient::Start(s) => {
            o.u8(7);
            put_start(&mut o, s);
        }
        ToClient::Ticks(t) => {
            o.u8(8);
            put_ticks(&mut o, t);
        }
        ToClient::Resync { save, tick } => {
            o.u8(9);
            o.str(save);
            o.u64(*tick);
        }
        ToClient::Gone(p) => {
            o.u8(10);
            o.u8(p.0);
        }
        ToClient::Results(lines) => {
            o.u8(11);
            o.len(lines.len());
            for l in lines {
                put_result(&mut o, l);
            }
        }
        ToClient::Pong(t) => {
            o.u8(12);
            o.u64(*t);
        }
    }
    o.0
}

/// Decodes a host message.
///
/// # Errors
/// A [`CodecError`] for bytes that are not exactly one message.
pub fn decode_to_client(b: &[u8]) -> Result<ToClient, CodecError> {
    let mut i = In { b };
    let m = match i.u8()? {
        0 => ToClient::Welcome {
            you: PlayerId(i.u8()?),
            settings: get_settings(&mut i)?,
        },
        1 => ToClient::Refused(get_refusal(&mut i)?),
        2 => {
            let n = i.count(least::PLAYER)?;
            let mut players = list(n);
            for _ in 0..n {
                players.push(get_info(&mut i)?);
            }
            ToClient::Lobby {
                players,
                settings: get_settings(&mut i)?,
            }
        }
        3 => ToClient::Chat {
            from: PlayerId(i.u8()?),
            text: cut_chat(&i.str()?).to_string(),
        },
        4 => ToClient::Kicked,
        5 => ToClient::Closed,
        6 => ToClient::Locked(i.u8()?),
        7 => ToClient::Start(get_start(&mut i)?),
        8 => ToClient::Ticks(get_ticks(&mut i)?),
        9 => ToClient::Resync {
            save: i.str()?,
            tick: i.u64()?,
        },
        10 => ToClient::Gone(PlayerId(i.u8()?)),
        11 => {
            let n = i.count(least::RESULT)?;
            let mut lines = list(n);
            for _ in 0..n {
                lines.push(get_result(&mut i)?);
            }
            ToClient::Results(lines)
        }
        12 => ToClient::Pong(i.u64()?),
        t => return Err(bad("host message tag", t)),
    };
    i.finish()?;
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> SessionSettings {
        SessionSettings {
            name: "Wolves".into(),
            password: "pw".into(),
            max_players: 8,
            difficulty: Difficulty::Realistic,
            mode: GameMode::Generated(GeneratedChoices {
                year_month: 194103,
                time_of_day: 3,
                sea_state: 4,
                precipitation: 1,
                target_type: 2,
                target_size: 3,
                escort_size: 2,
                escort_experience: 1,
                air_cover: 0,
                range: 2,
                seed: u64::MAX - 7,
            }),
            free_chat: true,
            boat_choice: true,
            crew_choice: false,
            unlimited_torpedoes: true,
            rules: GameRules {
                profile: "opensh+".into(),
                escorts: "hard".into(),
                switches: vec![
                    ("charge_deafening".into(), false),
                    ("pack_night_vision_cut".into(), true),
                ],
                tunables: vec![("guns.ai_ranging_start".into(), 12.5), ("x".into(), -0.0)],
            },
        }
    }

    fn info(id: u8) -> PlayerInfo {
        PlayerInfo {
            id: PlayerId(id),
            name: format!("Käpt'n {id}"),
            ready: id.is_multiple_of(2),
            boat: "SSTypeVIIC".into(),
            crew: 2,
            ping_ms: 33,
        }
    }

    fn hello() -> Hello {
        Hello {
            protocol: 1,
            build: "0.1 x86_64".into(),
            profile: "stock".into(),
            layers: vec!["a".into(), "bb".into(), String::new()],
            fingerprint: 0xDEAD_BEEF_0123_4567,
            name: "Otto".into(),
            password: "pw".into(),
        }
    }

    fn start() -> Start {
        Start {
            mission: "[Mission]\nx=1\n".into(),
            save: "save body\n".repeat(50),
            tick: 1200,
            seats: vec![
                Seat {
                    player: PlayerId(0),
                    unit: 5,
                },
                Seat {
                    player: PlayerId(3),
                    unit: 9,
                },
            ],
        }
    }

    pub(crate) fn all_to_host() -> Vec<ToHost> {
        vec![
            ToHost::Hello(hello()),
            ToHost::Chat("hello wörld".into()),
            ToHost::Ready(true),
            ToHost::Ready(false),
            ToHost::Boat("SSTypeIX".into()),
            ToHost::Crew(2),
            ToHost::Order("rudder 10".into()),
            ToHost::Compression(32),
            ToHost::Ack(u64::MAX),
            ToHost::Resync,
            ToHost::Leave,
            ToHost::Ping(12345),
        ]
    }

    pub(crate) fn all_to_client() -> Vec<ToClient> {
        vec![
            ToClient::Welcome {
                you: PlayerId(2),
                settings: settings(),
            },
            ToClient::Welcome {
                you: PlayerId(1),
                settings: SessionSettings {
                    mode: GameMode::Mission("TaskForce".into()),
                    ..settings()
                },
            },
            ToClient::Refused(Refusal::Protocol),
            ToClient::Refused(Refusal::Build),
            ToClient::Refused(Refusal::Data),
            ToClient::Refused(Refusal::Password),
            ToClient::Refused(Refusal::Full),
            ToClient::Refused(Refusal::Started),
            ToClient::Lobby {
                players: vec![info(0), info(1), info(2)],
                settings: settings(),
            },
            ToClient::Chat {
                from: PlayerId(4),
                text: "contact bearing 090".into(),
            },
            ToClient::Kicked,
            ToClient::Closed,
            ToClient::Locked(30),
            ToClient::Start(start()),
            ToClient::Ticks(Ticks {
                from: 10,
                to: 20,
                orders: vec![
                    TickOrders {
                        tick: 12,
                        orders: vec!["a 1".into(), "b 2".into()],
                    },
                    TickOrders {
                        tick: 15,
                        orders: vec!["c".into()],
                    },
                ],
                hashes: vec![(600, 0xABCD), (1200, 1)],
                compression: 4,
            }),
            ToClient::Resync {
                save: "body".into(),
                tick: 9000,
            },
            ToClient::Gone(PlayerId(6)),
            ToClient::Results(vec![
                ResultLine {
                    player: PlayerId(0),
                    boat: "VIIC".into(),
                    ships: 3,
                    merchant_tons: 12345.5,
                    warship_tons: 0.0,
                    renown: -4.25,
                    seconds: 3600.125,
                },
                ResultLine {
                    player: PlayerId(1),
                    boat: String::new(),
                    ships: 0,
                    merchant_tons: 0.0,
                    warship_tons: 900.0,
                    renown: 10.0,
                    seconds: 1.0,
                },
            ]),
            ToClient::Results(Vec::new()),
            ToClient::Pong(77),
        ]
    }

    #[test]
    fn every_to_host_round_trips() {
        for m in all_to_host() {
            let b = encode_to_host(&m);
            assert_eq!(decode_to_host(&b).unwrap(), m);
        }
    }

    #[test]
    fn every_to_client_round_trips() {
        for m in all_to_client() {
            let b = encode_to_client(&m);
            assert_eq!(decode_to_client(&b).unwrap(), m);
        }
    }

    #[test]
    fn the_lobby_carries_every_outcome_changing_setting() {
        let full = settings();
        let plain = SessionSettings {
            difficulty: Difficulty::Easy,
            ..SessionSettings::default()
        };
        for s in [full, plain] {
            let m = ToClient::Lobby {
                players: vec![info(0)],
                settings: s.clone(),
            };
            let ToClient::Lobby { settings, .. } = decode_to_client(&encode_to_client(&m)).unwrap()
            else {
                panic!("not a lobby");
            };
            assert_eq!(settings.difficulty, s.difficulty);
            assert_eq!(settings.rules, s.rules);
            for (a, b) in settings.rules.tunables.iter().zip(&s.rules.tunables) {
                assert_eq!(a.1.to_bits(), b.1.to_bits(), "{} bit for bit", a.0);
            }
        }
        // A lobby cut inside its rules is refused.
        let b = encode_to_client(&ToClient::Lobby {
            players: Vec::new(),
            settings: settings(),
        });
        assert!(decode_to_client(&b[..b.len() - 3]).is_err());
    }

    #[test]
    fn frames_round_trip_and_refuse_over_limit() {
        let mut buf = Vec::new();
        write_frame(&mut buf, b"abc").unwrap();
        write_frame(&mut buf, b"").unwrap();
        let mut r = &buf[..];
        assert_eq!(read_frame(&mut r).unwrap(), b"abc");
        assert_eq!(read_frame(&mut r).unwrap(), b"");
        assert!(read_frame(&mut r).is_err());

        let big = (MAX_FRAME + 1).to_le_bytes();
        assert!(matches!(
            read_frame(&mut &big[..]),
            Err(CodecError::TooLarge(_))
        ));
        // A length that promises more than comes is an error, not a huge allocation.
        let lie = [0xFF, 0xFF, 0xFF, 0x03, 1, 2];
        assert!(read_frame(&mut &lie[..]).is_err());
        assert_eq!(framed(b"xy"), [2, 0, 0, 0, b'x', b'y']);
    }

    #[test]
    fn trailing_and_unknown_are_errors() {
        let mut b = encode_to_host(&ToHost::Leave);
        b.push(0);
        assert!(matches!(decode_to_host(&b), Err(CodecError::Trailing(1))));
        assert!(decode_to_host(&[200]).is_err());
        assert!(decode_to_client(&[200]).is_err());
        assert!(decode_to_host(&[]).is_err());
        assert!(decode_to_host(&[2, 7]).is_err());
        // Bad UTF-8 in a chat.
        assert!(matches!(
            decode_to_host(&[1, 1, 0, 0, 0, 0xFF]),
            Err(CodecError::BadUtf8)
        ));
        // A count larger than the bytes left.
        assert!(decode_to_client(&[11, 0xFF, 0xFF, 0xFF, 0x7F]).is_err());
    }

    #[test]
    fn a_long_chat_line_is_cut_both_ways() {
        use crate::msg::MAX_CHAT_BYTES;
        // Over 64 KB, with a two-byte character across the cut.
        let long = format!("a{}", "é".repeat(60_000));
        assert!(long.len() > 64 * 1024);
        let m = decode_to_host(&encode_to_host(&ToHost::Chat(long.clone()))).unwrap();
        let ToHost::Chat(text) = m else {
            panic!("{m:?}")
        };
        assert!(text.len() <= MAX_CHAT_BYTES && text.len() >= MAX_CHAT_BYTES - 1);
        assert!(long.starts_with(&text));
        // A line another build sent whole is cut when it is read.
        let mut raw = vec![3, 1];
        raw.extend(u32::try_from(long.len()).unwrap().to_le_bytes());
        raw.extend(long.as_bytes());
        let ToClient::Chat { from, text } = decode_to_client(&raw).unwrap() else {
            panic!("no chat")
        };
        assert_eq!(from, PlayerId(1));
        assert!(text.len() <= MAX_CHAT_BYTES && long.starts_with(&text));
        // Through a frame and the polling reader, in one go: no wait for more bytes.
        let framed = framed(&encode_to_client(&ToClient::Chat {
            from: PlayerId(0),
            text: long,
        }));
        assert!(framed.len() < MAX_CHAT_BYTES + 16);
        let payload = FrameReader::new().poll(&mut &framed[..]).unwrap().unwrap();
        assert!(matches!(
            decode_to_client(&payload),
            Ok(ToClient::Chat { .. })
        ));
    }

    #[test]
    fn a_bad_length_word_is_refused() {
        // A frame over the limit, from both readers.
        let head = (MAX_FRAME + 1).to_le_bytes();
        assert!(matches!(
            read_frame(&mut &head[..]),
            Err(CodecError::TooLarge(_))
        ));
        assert!(matches!(
            FrameReader::new().poll(&mut &head[..]),
            Err(CodecError::TooLarge(_))
        ));
        let head = u32::MAX.to_le_bytes();
        assert!(matches!(
            read_frame(&mut &head[..]),
            Err(CodecError::TooLarge(_))
        ));
        // A string whose length word runs past the message.
        let mut b = vec![5];
        b.extend(1000u32.to_le_bytes());
        b.extend(b"short");
        assert!(matches!(decode_to_host(&b), Err(CodecError::Truncated)));
        let mut b = vec![9];
        b.extend(u32::MAX.to_le_bytes());
        assert!(matches!(decode_to_client(&b), Err(CodecError::Truncated)));
    }

    #[test]
    fn a_count_is_checked_before_anything_is_allocated() {
        // Each list's count is checked against the bytes its items need: a count that
        // fits a byte per item but not the item's least size is refused.
        let many = |tag: u8, count: u32, pad: usize| {
            let mut b = vec![tag];
            b.extend(count.to_le_bytes());
            b.extend(std::iter::repeat_n(0u8, pad));
            b
        };
        // Results: 41 bytes each at least; 100 items over 1000 bytes is refused.
        assert!(matches!(
            decode_to_client(&many(11, 100, 1000)),
            Err(CodecError::Truncated)
        ));
        // Players: 13 bytes each at least.
        assert!(matches!(
            decode_to_client(&many(2, 100, 1000)),
            Err(CodecError::Truncated)
        ));
        // Start seats, after two empty strings and the tick.
        let mut b = vec![7];
        b.extend([0u8; 4 + 4 + 8]);
        b.extend(1000u32.to_le_bytes());
        b.extend([0u8; 1000]);
        assert!(matches!(decode_to_client(&b), Err(CodecError::Truncated)));
        // Ticks: orders, then hashes (12 bytes each at least).
        let mut b = vec![8];
        b.extend([0u8; 16]);
        b.extend(0u32.to_le_bytes());
        b.extend(100u32.to_le_bytes());
        b.extend([0u8; 1000]);
        assert!(matches!(decode_to_client(&b), Err(CodecError::Truncated)));
        // A hello's layers: four bytes each at least.
        let mut b = vec![0];
        b.extend([0u8; 4 + 4 + 4]);
        b.extend(500u32.to_le_bytes());
        b.extend([0u8; 1000]);
        assert!(matches!(decode_to_host(&b), Err(CodecError::Truncated)));
        // The largest count a whole frame of bytes could back reserves only a few items:
        // a frame of empty results of the right size decodes, item by item.
        let lines = vec![
            ResultLine {
                player: PlayerId(1),
                boat: String::new(),
                ships: 0,
                merchant_tons: 0.0,
                warship_tons: 0.0,
                renown: 0.0,
                seconds: 0.0,
            };
            1000
        ];
        let m = ToClient::Results(lines);
        assert_eq!(decode_to_client(&encode_to_client(&m)).unwrap(), m);
        assert!(list::<ResultLine>(1_000_000).capacity() <= RESERVE_ITEMS);
    }

    /// Hands out one byte per read, with a timeout between bytes.
    struct Trickle {
        data: Vec<u8>,
        at: usize,
        stall: bool,
    }
    impl Read for Trickle {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.stall = !self.stall;
            if self.stall {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            if self.at >= self.data.len() {
                return Ok(0);
            }
            buf[0] = self.data[self.at];
            self.at += 1;
            Ok(1)
        }
    }

    #[test]
    fn frame_reader_survives_timeouts() {
        let mut data = framed(b"hello");
        data.extend(framed(b""));
        data.extend(framed(b"x"));
        let mut r = Trickle {
            data,
            at: 0,
            stall: false,
        };
        let mut fr = FrameReader::new();
        let mut got = Vec::new();
        loop {
            match fr.poll(&mut r) {
                Ok(Some(p)) => got.push(p),
                Ok(None) => {}
                Err(_) => break,
            }
        }
        assert_eq!(got, vec![b"hello".to_vec(), Vec::new(), b"x".to_vec()]);
        let mut big = Trickle {
            data: (MAX_FRAME + 1).to_le_bytes().to_vec(),
            at: 0,
            stall: false,
        };
        let mut fr = FrameReader::new();
        let err = loop {
            if let Err(e) = fr.poll(&mut big) {
                break e;
            }
        };
        assert!(matches!(err, CodecError::TooLarge(_)));
    }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    #[test]
    fn bad_bytes_never_panic() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let mut samples: Vec<(bool, Vec<u8>)> = Vec::new();
        samples.extend(all_to_host().iter().map(|m| (true, encode_to_host(m))));
        samples.extend(all_to_client().iter().map(|m| (false, encode_to_client(m))));
        let run = |host: bool, b: &[u8]| {
            if host {
                let _ = decode_to_host(b);
            } else {
                let _ = decode_to_client(b);
            }
        };
        for (host, bytes) in &samples {
            // Every cut.
            for n in 0..bytes.len() {
                run(*host, &bytes[..n]);
            }
            // Flipped bytes.
            for _ in 0..200 {
                let mut b = bytes.clone();
                for _ in 0..=(rng.next() % 3) {
                    let at = (rng.next() as usize) % b.len();
                    b[at] ^= (rng.next() % 255 + 1) as u8;
                }
                run(*host, &b);
            }
        }
        // Random bytes, with a plausible tag first.
        for _ in 0..3000 {
            let n = (rng.next() % 64) as usize;
            let mut b: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
            if let Some(first) = b.first_mut() {
                *first %= 14;
            }
            run(true, &b);
            run(false, &b);
        }
    }
}
