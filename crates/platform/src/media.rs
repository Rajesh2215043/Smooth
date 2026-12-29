//! What is playing, from whichever app plays it.
use crate::image::{self, Pixels};
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Instant;
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::*;

type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

#[derive(Clone, Debug)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    /// How many apps offer something to play.
    pub sources: usize,
}
impl Track {
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}
impl PartialEq for Track {
    fn eq(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek, self.sources)
                == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek, o.sources)
            && (self.now() - o.now()).abs() < 1.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Sessions came or went; look again.
    Sessions,
    /// Something about the current one changed.
    Changed,
    /// Title or cover changed.
    Song,
    Toggle,
    Next,
    Prev,
    Seek(f64),
    /// Follow the next app that has something to play.
    Other,
    Players,
    Preview(u64, Button),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Previous,
    Play,
    Pause,
    Next,
}

/// Window previews need only the transport state, even for players that are not current.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub key: u64,
    pub app: String,
    pub playing: bool,
    pub can_play_pause: bool,
    pub can_prev: bool,
    pub can_next: bool,
}

struct Transport {
    key: u64,
    app: String,
    session: Session,
    token: i64,
}
impl Transport {
    fn new(key: u64, session: Session, tx: &Sender<Cmd>) -> Result<Self> {
        let app = session.SourceAppUserModelId()?.to_string();
        let tx = tx.clone();
        let token = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Cmd::Players);
            Ok(())
        }))?;
        Ok(Self { key, app, session, token })
    }

    fn state(&self) -> Result<Player> {
        let info = self.session.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        Ok(Player {
            key: self.key,
            app: self.app.clone(),
            playing,
            can_play_pause: c.IsPlayPauseToggleEnabled()? || if playing { c.IsPauseEnabled()? } else { c.IsPlayEnabled()? },
            can_prev: c.IsPreviousEnabled()?,
            can_next: c.IsNextEnabled()?,
        })
    }

    fn press(&self, button: Button) -> Result<()> {
        let s = &self.session;
        let info = s.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        match button {
            Button::Previous if c.IsPreviousEnabled()? => {
                s.TrySkipPreviousAsync()?;
            }
            Button::Next if c.IsNextEnabled()? => {
                s.TrySkipNextAsync()?;
            }
            Button::Pause if playing && c.IsPauseEnabled()? => {
                s.TryPauseAsync()?;
            }
            Button::Play if !playing && c.IsPlayEnabled()? => {
                s.TryPlayAsync()?;
            }
            Button::Play | Button::Pause if playing == (button == Button::Pause) && c.IsPlayPauseToggleEnabled()? => {
                s.TryTogglePlayPauseAsync()?;
            }
            _ => {}
        }
        Ok(())
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.token);
    }
}

const TICKS: f64 = 1e7;

fn cover(r: &IRandomAccessStreamReference) -> Option<Pixels> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()?;
    if n == 0 || n > 20_000_000 {
        return None;
    }
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    rd.LoadAsync(n as u32).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b).ok()?;
    image::decode(&b, 400).ok()
}

struct Watch {
    session: Session,
    tokens: [i64; 3],
}
impl Watch {
    fn new(session: Session, tx: &Sender<Cmd>) -> Result<Watch> {
        let send = |c: Cmd| {
            let tx = tx.clone();
            move || {
                let _ = tx.send(c);
                Ok(())
            }
        };
        let (a, b, c) = (send(Cmd::Song), send(Cmd::Changed), send(Cmd::Changed));
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a()))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b()))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c()))?,
        ];
        Ok(Watch { session, tokens })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Returns the track and the timeline's LastUpdatedTime (Unix seconds).
fn read(s: &Session, song: &(String, String, Option<Arc<Pixels>>), sources: usize) -> Result<(Track, f64)> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let t = s.GetTimelineProperties()?;
    let playing = i.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let start_ticks = t.StartTime()?.Duration;
    let end_ticks = t.EndTime()?.Duration;
    let pos_ticks = t.Position()?.Duration;
    let end = if end_ticks > start_ticks { (end_ticks - start_ticks) as f64 / TICKS } else { 0.0 };
    let raw_pos = if pos_ticks > start_ticks { (pos_ticks - start_ticks) as f64 / TICKS } else { 0.0 };
    // The position is as old as its timestamp says, unless the player left LastUpdatedTime stale.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let raw_age = if playing && stamp > 1e9 { (unix_now() - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
    // Ignore stale LastUpdatedTime when the player reports the track near 0:00 or when age alone hits the end.
    let stale_near_start = raw_pos < 2.0 && raw_age > 15.0;
    let hits_end = end > 0.0 && raw_pos < end - 2.0 && raw_pos + raw_age >= end - 1.0;
    let age = if stale_near_start || hits_end { 0.0 } else { raw_age };
    let track = Track {
        app: s.SourceAppUserModelId()?.to_string(),
        title: song.0.clone(),
        artist: song.1.clone(),
        cover: song.2.clone(),
        playing,
        position: raw_pos + age,
        duration: end,
        at: Instant::now(),
        can_next: c.IsNextEnabled()?,
        can_prev: c.IsPreviousEnabled()?,
        can_seek: c.IsPlaybackPositionEnabled()? && end > 0.0,
        sources,
    };
    Ok((track, stamp))
}

/// Decides whether the timeline belongs to the song whose title we are showing.
#[derive(Default)]
struct Timeline {
    title: String,
    /// Last non-zero length seen, and when it last changed.
    end: f64,
    end_changed: Option<Instant>,
    /// The previous song's length, while the player still reports it.
    stale_end: Option<f64>,
    since: Option<Instant>,
    since_unix: f64,
    /// Our own elapsed time for the current song, used while the timeline is stale.
    elapsed: f64,
    ticked: Option<Instant>,
    was_playing: bool,
}

impl Timeline {
    fn age(&self) -> f64 {
        self.since.map_or(f64::MAX, |s| s.elapsed().as_secs_f64())
    }

    fn fix(&mut self, t: &mut Track, stamp: f64) {
        let now = Instant::now();
        if self.was_playing {
            self.elapsed += self.ticked.map_or(0.0, |at| now.duration_since(at).as_secs_f64());
        }
        self.ticked = Some(now);
        self.was_playing = t.playing;

        if t.duration > 0.0 && (t.duration - self.end).abs() > 0.5 {
            self.end = t.duration;
            self.end_changed = Some(now);
        }

        // Title only: a later change to the artist text must not hide the length.
        let new_song = self.title != t.title;
        if new_song {
            let had_previous = !self.title.is_empty();
            // Some transitions deliver the new timeline before the new title.
            let already_new = self.end_changed.is_some_and(|at| at.elapsed().as_secs_f64() < 3.0);
            self.stale_end = (had_previous && !already_new && self.end > 0.0).then_some(self.end);
            self.since = Some(now);
            self.since_unix = unix_now();
            self.elapsed = 0.0;
        }
        self.title = t.title.clone();

        if let Some(old) = self.stale_end {
            let other_length = t.duration > 0.0 && (t.duration - old).abs() > 0.5;
            // Two songs of equal length: accept a fresh stamp with a plausible position.
            let republished = t.duration > 0.0 && stamp > self.since_unix + 1.0 && t.position <= self.age() + 3.0;
            // Don't hide it for good: after 5s, accept any timeline that isn't stuck at the end.
            let waited = self.age() > 5.0 && t.position < t.duration - 2.0;
            if other_length || republished || waited {
                self.stale_end = None;
            } else {
                // Unknown is better than the previous song's numbers.
                t.duration = 0.0;
                t.position = self.elapsed;
                t.at = now;
                t.can_seek = false;
            }
        }
    }
}

pub fn start(post: Post<Option<Track>>, post_players: Post<Vec<Player>>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("media", move || {
        let Ok(m) = Manager::RequestAsync().and_then(|a| a.join()) else { return };
        let send = own.clone();
        let _ = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let send = own.clone();
        let _ = m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let mut watch: Option<Watch> = None;
        let mut picked: Option<String> = None;
        let mut song = (String::new(), String::new(), None);
        let mut timeline = Timeline::default();
        let mut last: Option<Track> = None;
        let mut cmd = Cmd::Sessions;
        let mut transports = Vec::new();
        let mut players = Vec::new();
        let mut sequence = 0;
        let mut all: Vec<Session> = vec![];
        loop {
            if cmd == Cmd::Sessions {
                all = m.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
                // A stale preview click must never control a replacement session.
                transports = all
                    .iter()
                    .filter_map(|s| {
                        sequence += 1;
                        Transport::new(sequence, s.clone(), &own).ok()
                    })
                    .collect();
            }
            if let Cmd::Preview(key, button) = cmd {
                if let Some(p) = transports.iter().find(|p| p.key == key) {
                    let _ = p.press(button);
                }
            }
            if matches!(cmd, Cmd::Sessions | Cmd::Players) {
                let next: Vec<_> = transports.iter().filter_map(|p| p.state().ok()).collect();
                if players != next {
                    players = next;
                    post_players(players.clone());
                }
            }
            let name = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            if cmd == Cmd::Other && all.len() > 1 {
                let at = watch.as_ref().and_then(|w| all.iter().position(|s| name(s) == name(&w.session))).unwrap_or(0);
                picked = Some(name(&all[(at + 1) % all.len()]));
            }
            if matches!(cmd, Cmd::Sessions | Cmd::Other) || watch.is_none() {
                let chosen = picked.as_ref().and_then(|p| all.iter().find(|s| name(s) == *p).cloned()).or_else(|| m.GetCurrentSession().ok());
                let same = matches!((&watch, &chosen), (Some(w), Some(c)) if w.session == *c);
                if !same {
                    let before = watch.as_ref().map(|w| name(&w.session));
                    watch = chosen.and_then(|c| Watch::new(c, &own).ok());
                    if before != watch.as_ref().map(|w| name(&w.session)) {
                        song = Default::default();
                        timeline = Timeline::default();
                    }
                    cmd = Cmd::Song;
                }
            }
            if matches!(cmd, Cmd::Song | Cmd::Changed) && timeline.stale_end.is_some() {
                if let Ok(fresh) = m.GetCurrentSession() {
                    if !watch.as_ref().is_some_and(|w| w.session == fresh) {
                        watch = Watch::new(fresh, &own).ok();
                    }
                }
            }
            if let Some(w) = &watch {
                let s = &w.session;
                let _ = match cmd {
                    Cmd::Toggle => s.TryTogglePlayPauseAsync().map(|_| ()),
                    Cmd::Next | Cmd::Prev => {
                        let tx2 = own.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(500));
                            let _ = tx2.send(Cmd::Song);
                        });
                        if cmd == Cmd::Next {
                            s.TrySkipNextAsync().map(|_| ())
                        } else {
                            s.TrySkipPreviousAsync().map(|_| ())
                        }
                    }
                    Cmd::Seek(t) => s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ()),
                    _ => Ok(()),
                };
                // Always check title and artist, so an auto-advance can't be missed.
                if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.join()) {
                    let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
                    let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
                    let changed = song.0 != title || song.1 != artist;
                    // Decoding the cover is the costly part, so only do it when needed.
                    if changed || song.2.is_none() || cmd == Cmd::Song {
                        let new = p.Thumbnail().ok().and_then(|t| cover(&t));
                        let keep = !changed && (song.2.as_deref() == new.as_ref() || (new.is_none() && song.2.is_some()));
                        if !keep {
                            song = (title, artist, new.map(Arc::new));
                        }
                    }
                }
            } else {
                song = Default::default();
                timeline = Timeline::default();
            }
            let now = watch
                .as_ref()
                .and_then(|w| read(&w.session, &song, all.len()).ok())
                .filter(|(t, _)| !t.title.is_empty())
                .map(|(mut t, stamp)| {
                    timeline.fix(&mut t, stamp);
                    t
                });
            if now != last {
                last = now.clone();
                post(now);
            }
            let at_end = last.as_ref().is_some_and(|t| t.playing && t.duration > 0.0 && t.now() >= t.duration - 0.5);
            let playing_now = last.as_ref().is_some_and(|t| t.playing);
            let settling = timeline.age() < 5.0;
            let timeout = if settling {
                Some(std::time::Duration::from_millis(500))
            } else if at_end {
                Some(std::time::Duration::from_secs(1))
            } else if playing_now {
                Some(std::time::Duration::from_secs(2))
            } else {
                None
            };
            cmd = match timeout {
                Some(dur) => match rx.recv_timeout(dur) {
                    Ok(c) => c,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if at_end || settling { Cmd::Song } else { Cmd::Changed }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(c) => c,
                    Err(_) => break,
                },
            };
            // Players announce every change several times over.
            while cmd == Cmd::Changed {
                match rx.try_recv() {
                    Ok(c) => cmd = c,
                    Err(_) => break,
                }
            }
        }
    });
    tx
}
