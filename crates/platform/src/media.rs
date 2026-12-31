//! What is playing, from whichever app plays it.
use crate::image::{self, Pixels};
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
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

#[derive(Default, PartialEq, Debug)]
struct News {
    sessions: bool,
    song: bool,
    players: bool,
}
impl News {
    fn note(&mut self, c: Cmd) -> Option<Cmd> {
        match c {
            Cmd::Sessions => self.sessions = true,
            Cmd::Song => self.song = true,
            Cmd::Players => self.players = true,
            Cmd::Changed => {}
            other => return Some(other),
        }
        None
    }
}

fn gather(first: Cmd, rx: &std::sync::mpsc::Receiver<Cmd>) -> (News, Option<Cmd>) {
    let mut n = News::default();
    if let Some(w) = n.note(first) {
        return (n, Some(w));
    }
    while let Ok(c) = rx.try_recv() {
        if let Some(w) = n.note(c) {
            return (n, Some(w));
        }
    }
    (n, None)
}

fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Rejects a stale timeline that a player carries over from the previous song.
#[derive(Default)]
struct Timeline {
    title: String,
    end: f64,
    pos: f64,
    stale: bool,
    /// The stale duration is the previous song's length; advancing its position
    /// does not make that length belong to the new song.
    held: bool,
    /// When the duration changed under the same title, so a new song may have
    /// published its timeline just before its title.
    end_changed_at: Option<Instant>,
}

impl Timeline {
    /// Durations come from 100ns ticks, so even a small change means new data.
    const SAME_END: f64 = 0.01;

    fn fix(&mut self, t: &mut Track, raw: f64) {
        let end = t.duration;
        let title = t.title.clone();
        let invalid = end > 0.0 && (raw > end + 1.0 || (t.playing && t.position > end + 2.0));
        let new_song = !self.title.is_empty() && self.title != title;
        let same_end = end > 0.0 && self.end > 0.0 && (end - self.end).abs() <= Self::SAME_END;
        let recent_end = self.end_changed_at.is_some_and(|at| at.elapsed() <= Duration::from_secs(5));
        let moved = (self.pos > 2.0 && (raw - self.pos).abs() <= 3.0) || (self.end > 2.0 && (raw - self.end).abs() <= 3.0);
        // Keep the previous song's duration hidden: on a title change the same
        // duration is stale, even if the player reset the position to 0:00.
        let reused = new_song && (invalid || (!recent_end && (same_end || moved)));
        let changed = (end - self.end).abs() > Self::SAME_END || (raw - self.pos).abs() > 1.0;

        if new_song {
            self.title = title;
            self.stale = reused;
            self.held = reused && same_end && !invalid;
            self.end_changed_at = None;
        } else {
            let first = self.title.is_empty();
            if invalid {
                self.stale = true;
                self.held = false;
            } else if self.stale && changed && !(self.held && (end - self.end).abs() <= Self::SAME_END) {
                self.stale = false;
                self.held = false;
            }
            if first {
                self.title = title;
            } else if (end - self.end).abs() > Self::SAME_END {
                self.end_changed_at = Some(Instant::now());
            }
        }
        if invalid {
            self.stale = true;
            self.held = false;
        }
        self.end = end;
        self.pos = raw;

        if self.stale || is_bitchord(&t.app) {
            t.duration = 0.0;
            t.position = 0.0;
            t.can_seek = false;
        }
    }
}

fn is_bitchord(app: &str) -> bool {
    app.to_ascii_lowercase().contains("bitchord")
}

fn read(s: &Session, song: &(String, String, Option<Arc<Pixels>>), sources: usize) -> Result<(Track, f64)> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let t = s.GetTimelineProperties()?;
    let status = i.PlaybackStatus()?;
    if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed {
        return Err(windows::core::Error::empty());
    }
    let playing = status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let start_ticks = t.StartTime()?.Duration;
    let end_ticks = t.EndTime()?.Duration;
    let pos_ticks = t.Position()?.Duration;
    let end = if end_ticks > start_ticks { (end_ticks - start_ticks) as f64 / TICKS } else { 0.0 };
    let raw_pos = if pos_ticks > start_ticks { (pos_ticks - start_ticks) as f64 / TICKS } else { 0.0 };
    // The position is as old as its timestamp says, unless the player left LastUpdatedTime stale.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let raw_age = if playing && stamp > 1e9 { (unix_now() - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
    let age = if end > 0.0 && raw_pos < end - 2.0 && raw_pos + raw_age >= end - 1.0 { 0.0 } else { raw_age };
    Ok((
        Track {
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
        },
        raw_pos,
    ))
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
        let mut song_at = Instant::now();
        let mut again = false;
        let mut last: Option<Track> = None;
        let (mut news, mut wish) = (News { sessions: true, ..Default::default() }, None);
        let mut transports = Vec::new();
        let mut players = Vec::new();
        let mut sequence = 0;
        let mut all: Vec<Session> = vec![];
        loop {
            if news.sessions {
                all = m.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
                let mut old = std::mem::take(&mut transports);
                transports = all
                    .iter()
                    .filter_map(|s| match old.iter().position(|t: &Transport| t.session == *s) {
                        Some(i) => Some(old.swap_remove(i)),
                        None => {
                            sequence += 1;
                            Transport::new(sequence, s.clone(), &own).ok()
                        }
                    })
                    .collect();
            }
            if let Some(Cmd::Preview(key, button)) = wish {
                if let Some(p) = transports.iter().find(|p| p.key == key) {
                    let _ = p.press(button);
                }
            }
            if news.sessions || news.players {
                let next: Vec<_> = transports.iter().filter_map(|p| p.state().ok()).collect();
                if players != next {
                    players = next;
                    post_players(players.clone());
                }
            }
            let name = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            let turn = wish == Some(Cmd::Other) && all.len() > 1;
            if turn {
                let at = watch.as_ref().and_then(|w| all.iter().position(|s| name(s) == name(&w.session))).unwrap_or(0);
                picked = Some(name(&all[(at + 1) % all.len()]));
            }
            if news.sessions || turn || watch.is_none() {
                let before = watch.as_ref().map(|w| name(&w.session)).unwrap_or_default();
                let chosen = picked
                    .as_ref()
                    .and_then(|p| all.iter().find(|s| name(s) == *p).cloned())
                    .or_else(|| m.GetCurrentSession().ok().filter(|c| all.iter().any(|s| name(s) == name(c))));
                let same = matches!((&watch, &chosen), (Some(w), Some(c)) if w.session == *c || !news.sessions && !turn && name(c) == before);
                if !same {
                    watch = chosen.and_then(|c| Watch::new(c, &own).ok());
                    timeline = Timeline::default();
                    news.song = true;
                }
            }
            if let Some(w) = &watch {
                let s = &w.session;
                let _ = match wish {
                    Some(Cmd::Toggle) => s.TryTogglePlayPauseAsync().map(|_| ()),
                    Some(Cmd::Next) | Some(Cmd::Prev) => {
                        let tx2 = own.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(500));
                            let _ = tx2.send(Cmd::Song);
                        });
                        if wish == Some(Cmd::Next) {
                            s.TrySkipNextAsync().map(|_| ())
                        } else {
                            s.TrySkipPreviousAsync().map(|_| ())
                        }
                    }
                    Some(Cmd::Seek(t)) => s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ()),
                    _ => Ok(()),
                };
                if !(news.song || again || song.0.is_empty()) && song.2.is_none() {
                    (news.song, again) = (true, true);
                }
                if news.song {
                    if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.join()) {
                        let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
                        let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
                        let new = p.Thumbnail().ok().and_then(|t| cover(&t));
                        let keep = song.0 == title && song.1 == artist && (song.2.as_deref() == new.as_ref() || (new.is_none() && song.2.is_some()));
                        if !keep {
                            again &= song.0 == title && song.1 == artist;
                            if song.0 != title {
                                song_at = Instant::now();
                            }
                            song = (title, artist, new.map(Arc::new));
                        }
                    }
                }
            } else {
                song = Default::default();
                timeline = Timeline::default();
            }
            let now = watch.as_ref().and_then(|w| read(&w.session, &song, all.len()).ok()).filter(|(t, _)| !t.title.is_empty()).map(|(mut t, raw)| {
                timeline.fix(&mut t, raw);
                t
            });
            if now != last {
                last = now.clone();
                post(now);
            }
            let _ = song_at;
            let next_cmd = if watch.is_some() {
                match rx.recv_timeout(std::time::Duration::from_secs(2)) {
                    Ok(c) => c,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Cmd::Sessions,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match rx.recv() {
                    Ok(c) => c,
                    Err(_) => break,
                }
            };
            (news, wish) = gather(next_cmd, &rx);
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, duration: f64, raw_position: f64) -> Track {
        Track {
            app: String::new(),
            title: title.into(),
            artist: String::new(),
            cover: None,
            playing: true,
            position: raw_position,
            duration,
            at: Instant::now(),
            can_next: false,
            can_prev: false,
            can_seek: duration > 0.0,
            sources: 1,
        }
    }

    #[test]
    fn hides_a_timeline_reused_from_the_previous_song() {
        let mut timeline = Timeline::default();
        let mut old = track("Sakkarai Nilave", 340.501, 297.074);
        timeline.fix(&mut old, 297.074);
        assert_eq!(old.duration, 340.501);
        assert!(old.can_seek);

        let mut next = track("Nenjam Ennum", 340.501, 340.456);
        timeline.fix(&mut next, 340.456);
        assert_eq!(next.duration, 0.0);
        assert!(!next.can_seek);

        // Repeated events with the same stale values must not make them valid.
        let mut still_stale = track("Nenjam Ennum", 340.501, 340.456);
        timeline.fix(&mut still_stale, 340.456);
        assert_eq!(still_stale.duration, 0.0);
        assert!(!still_stale.can_seek);
    }

    #[test]
    fn hides_previous_length_when_the_new_song_restarts_at_zero() {
        let mut timeline = Timeline::default();
        let mut old = track("Pondatti", 182.0, 182.0);
        timeline.fix(&mut old, 182.0);

        // BitChord keeps the old length but resets position to 0 for the next song.
        let mut next = track("Othakada Othakada Machan", 182.0, 0.0);
        timeline.fix(&mut next, 0.0);
        assert_eq!(next.duration, 0.0);
        assert_eq!(next.position, 0.0);
        assert!(!next.can_seek);
    }

    #[test]
    fn keeps_hiding_reused_length_while_the_position_of_the_new_song_advances() {
        let mut timeline = Timeline::default();
        let mut old = track("Pondatti", 182.0, 180.0);
        timeline.fix(&mut old, 180.0);

        let mut next = track("Othakada Othakada Machan", 182.0, 28.0);
        timeline.fix(&mut next, 28.0);
        assert_eq!(next.duration, 0.0);

        // The position moved on, but 182 seconds still belongs to the old song.
        let mut later = track("Othakada Othakada Machan", 182.0, 31.0);
        timeline.fix(&mut later, 31.0);
        assert_eq!(later.duration, 0.0);
        assert!(!later.can_seek);

        // Only a different duration proves the new song's timeline is here.
        let mut fresh = track("Othakada Othakada Machan", 266.0, 31.0);
        timeline.fix(&mut fresh, 31.0);
        assert_eq!(fresh.duration, 266.0);
        assert!(fresh.can_seek);
    }

    #[test]
    fn shows_a_refreshed_timeline_whose_length_moved_slightly() {
        let mut timeline = Timeline::default();
        let mut old = track("Pondatti", 257.325, 250.0);
        timeline.fix(&mut old, 250.0);

        let mut next = track("Pudikale Pudikudhu", 257.325, 0.013);
        timeline.fix(&mut next, 0.013);
        assert_eq!(next.duration, 0.0);

        // The player later refreshes with the real position and a 24ms length correction.
        let mut fresh = track("Pudikale Pudikudhu", 257.301, 205.385);
        timeline.fix(&mut fresh, 205.385);
        assert_eq!(fresh.duration, 257.301);
        assert_eq!(fresh.position, 205.385);
        assert!(fresh.can_seek);
    }

    #[test]
    fn hides_a_position_that_does_not_fit_the_reported_length() {
        let mut timeline = Timeline::default();
        let mut old = track("Sakkarai Nilave", 340.501, 339.5);
        timeline.fix(&mut old, 339.5);

        let mut next = track("Nenjam Ennum", 233.741, 340.456);
        timeline.fix(&mut next, 340.456);
        assert_eq!(next.duration, 0.0);
        assert_eq!(next.position, 0.0);
        assert!(!next.can_seek);
    }

    #[test]
    fn shows_the_fresh_timeline_once_the_player_reports_it() {
        let mut timeline = Timeline::default();
        let mut old = track("Sakkarai Nilave", 340.501, 339.5);
        timeline.fix(&mut old, 339.5);
        let mut next = track("Nenjam Ennum", 340.501, 340.456);
        timeline.fix(&mut next, 340.456);
        assert_eq!(next.duration, 0.0);

        let mut fresh = track("Nenjam Ennum", 220.0, 0.5);
        timeline.fix(&mut fresh, 0.5);
        assert_eq!(fresh.duration, 220.0);
        assert_eq!(fresh.position, 0.5);
        assert!(fresh.can_seek);
    }

    #[test]
    fn hides_a_playing_timeline_that_ran_past_its_end() {
        let mut timeline = Timeline::default();
        let mut track = track("Kaadhal Vaithu", 340.501, 340.501);
        track.position += 10.0;
        timeline.fix(&mut track, 340.501);
        assert_eq!(track.duration, 0.0);
        assert_eq!(track.position, 0.0);
        assert!(!track.can_seek);
    }

    #[test]
    fn accepts_a_timeline_published_before_the_new_title() {
        let mut timeline = Timeline::default();
        let mut old = track("Sakkarai Nilave", 180.0, 179.0);
        timeline.fix(&mut old, 179.0);

        // Some players update the timeline a moment before the title.
        let mut early = track("Sakkarai Nilave", 220.0, 0.5);
        timeline.fix(&mut early, 0.5);
        let mut next = track("Nenjam Ennum", 220.0, 0.5);
        timeline.fix(&mut next, 0.5);
        assert_eq!(next.duration, 220.0);
        assert_eq!(next.position, 0.5);
        assert!(next.can_seek);
    }

    #[test]
    fn always_hides_duration_for_bitchord() {
        let mut timeline = Timeline::default();
        let mut t = track("Chinna Chinna Asai", 294.0, 30.0);
        t.app = "in.bitchord.desktop".into();
        timeline.fix(&mut t, 30.0);
        assert_eq!(t.duration, 0.0);
        assert_eq!(t.position, 0.0);
        assert!(!t.can_seek);
    }
}
