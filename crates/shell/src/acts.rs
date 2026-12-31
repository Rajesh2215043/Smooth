//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, panel_owner, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    pub fn show_desktop(&mut self) {
        self.close(false);
        if !taskbar::toggle_desktop() {
            self.say(tr("Show desktop"), tr("That did not work"));
        }
    }
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        if at.slot == Slot::Menu {
            self.close_menu();
        }
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    self.close(false);
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                if let What::AppGroup(ref id) = w {
                    if let Some(g) = self.st.cfg.bar.app_group(id) {
                        let mut tb = TextBox::default();
                        tb.text = g.name.clone();
                        tb.caret = tb.text.len();
                        tb.anchor = tb.caret;
                        self.st.drafts.insert(Field::AppGroupName, tb);
                    }
                }
                let from = matches!(w, What::Windows(_) | What::AppGroup(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    if let What::AppGroup(ref id) = w {
                        if let Some(g) = self.st.cfg.bar.app_group(id) {
                            let mut tb = TextBox::default();
                            tb.text = g.name.clone();
                            tb.caret = tb.text.len();
                            tb.anchor = tb.caret;
                            self.st.drafts.insert(Field::AppGroupName, tb);
                        }
                    }
                    let from = (self.st.cfg.bar.floating_panels && panel_owner(&w).is_some() || matches!(w, What::Widget(smooth_core::config::Island::Apps) | What::AppGroup(_))).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::App(id) => self.app(&id, at.monitor),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::ShowDesktop => self.show_desktop(),
            Act::CloseWindow(h) => {
                wins::close(h);
                self.st.wins.retain(|x| x.hwnd != h);
                self.st.switch.retain(|x| *x != h);
                self.switch_all.retain(|x| *x != h);
                self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                } else if matches!(c, media::Cmd::Next | media::Cmd::Prev) && self.st.look.animations {
                    let dir = if c == media::Cmd::Next { 1 } else { -1 };
                    self.st.media_anim = Some((dir, Instant::now()));
                    self.dirty |= topic::MEDIA;
                    self.after(Tick::MediaAnim, 16);
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::StopwatchToggle => {
                match self.st.stopwatch {
                    (Some(start), base) => {
                        self.st.stopwatch = (None, base + start.elapsed());
                    }
                    (None, base) => {
                        self.st.stopwatch = (Some(Instant::now()), base);
                    }
                }
                self.dirty |= topic::CLOCK | topic::TIMER;
            }
            Act::StopwatchReset => {
                self.st.stopwatch = (None, Duration::ZERO);
                self.dirty |= topic::CLOCK | topic::TIMER;
            }

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::ToggleRecent => {
                self.st.recent_open = !self.st.recent_open;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::TodoFilter(today) => {
                self.st.todo_today = today;
                self.dirty |= topic::LISTS;
            }
            Act::WorldClockToggleAdd => {
                self.st.world_clock_add ^= true;
                if self.st.world_clock_add {
                    self.st.drafts.insert(Field::WorldClock, TextBox::default());
                    self.set_field(Some(Field::WorldClock));
                } else if self.st.field == Some(Field::WorldClock) {
                    self.set_field(None);
                }
                self.dirty |= topic::CLOCK | topic::VIEW;
            }
            Act::WorldClockAdd(city, offset_mins) => {
                self.set(|c| c.home.world_clocks.push((city, offset_mins)));
                self.st.world_clock_add = false;
                if self.st.field == Some(Field::WorldClock) {
                    self.set_field(None);
                }
                self.dirty |= topic::CLOCK | topic::VIEW;
            }
            Act::WorldClockRemove(idx) => {
                self.set(|c| {
                    if idx < c.home.world_clocks.len() {
                        c.home.world_clocks.remove(idx);
                    }
                });
                self.dirty |= topic::CLOCK | topic::VIEW;
            }
            Act::OpenRecycleBin => {
                util::open("shell:RecycleBinFolder");
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesClear => {
                self.to.notes(notify::Cmd::Clear);
                self.st.notes.clear();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::UserNoteNew => {
                let now = util::now();
                let id = (now.max(1) as u64) * 1000 + (self.st.user_notes.len() as u64 % 1000);
                let nb = if self.st.notebook == "__all__" || self.st.notebook == "__trash__" {
                    "Notes".to_owned()
                } else {
                    self.st.notebook.clone()
                };
                let note = UserNote { id, notebook: nb, title: String::new(), body: String::new(), updated: now, created: now, pinned: false, trashed: false };
                save_user_note(&note);
                self.st.user_notes.insert(0, note);
                self.st.note_open = Some(id);
                self.st.note_undo.clear();
                self.st.note_redo.clear();
                self.st.drafts.insert(Field::NoteTitle, TextBox::default());
                self.st.drafts.insert(Field::NoteBody, TextBox::default());
                self.set_field(Some(Field::NoteTitle));
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::UserNoteOpen(id) => {
                self.commit_field();
                if let Some(n) = self.st.user_notes.iter().find(|n| n.id == id).cloned() {
                    let mut tt = TextBox::default();
                    tt.text = n.title;
                    tt.caret = tt.text.chars().count();
                    tt.anchor = tt.caret;
                    self.st.drafts.insert(Field::NoteTitle, tt);
                    let mut tb = TextBox::default();
                    tb.text = n.body;
                    tb.caret = tb.text.chars().count();
                    tb.anchor = tb.caret;
                    self.st.drafts.insert(Field::NoteBody, tb);
                    self.st.note_open = Some(id);
                    self.st.note_undo.clear();
                    self.st.note_redo.clear();
                    self.set_field(Some(Field::NoteBody));
                    self.dirty |= topic::LISTS | topic::VIEW;
                }
            }
            Act::UserNoteClose => {
                self.commit_field();
                self.st.note_open = None;
                self.set_field(None);
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::UserNoteDelete(id) => {
                let was_trashed = self.st.user_notes.iter().find(|n| n.id == id).is_some_and(|n| n.trashed);
                if was_trashed {
                    delete_user_note(id);
                    self.st.user_notes.retain(|n| n.id != id);
                    self.say("Deleted permanently", "");
                } else if let Some(n) = self.st.user_notes.iter_mut().find(|n| n.id == id) {
                    n.trashed = true;
                    n.pinned = false;
                    n.updated = util::now();
                    save_user_note(n);
                    let title = n.display_title();
                    self.say("Moved to Trash", &title);
                }
                if self.st.note_open == Some(id) {
                    self.st.note_open = None;
                    self.set_field(None);
                }
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::UserNoteRestore(id) => {
                if let Some(n) = self.st.user_notes.iter_mut().find(|n| n.id == id) {
                    n.trashed = false;
                    n.updated = util::now();
                    save_user_note(n);
                    let title = n.display_title();
                    self.say("Restored", &title);
                }
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::UserNoteEmptyTrash => {
                let ids: Vec<u64> = self.st.user_notes.iter().filter(|n| n.trashed).map(|n| n.id).collect();
                for id in ids {
                    delete_user_note(id);
                    if self.st.note_open == Some(id) {
                        self.st.note_open = None;
                        self.set_field(None);
                    }
                }
                self.st.user_notes.retain(|n| !n.trashed);
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::UserNotePin(id) => {
                if let Some(n) = self.st.user_notes.iter_mut().find(|n| n.id == id) {
                    n.pinned ^= true;
                    save_user_note(n);
                }
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::UserNoteCopy(id) => {
                self.commit_field();
                if let Some((title, full)) = self.st.user_notes.iter().find(|n| n.id == id).map(|n| {
                    let t = n.display_title();
                    let full = if n.body.is_empty() { t.clone() } else { format!("{t}\n{}", n.body) };
                    (t, full)
                }) {
                    let _ = self.copy(&full);
                    self.say(tr("Copied"), &title);
                }
            }
            Act::SelectNotebook(nb) => {
                self.commit_field();
                self.st.notebook = nb;
                self.st.note_open = None;
                self.set_field(None);
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::NotebookRename(nb) => {
                let next = format!("{nb} 2");
                if !self.st.notebooks.contains(&next) {
                    if let Some(slot) = self.st.notebooks.iter_mut().find(|x| **x == nb) {
                        *slot = next.clone();
                    }
                    if self.st.notebook == nb {
                        self.st.notebook = next.clone();
                    }
                    for n in &mut self.st.user_notes {
                        if n.notebook == nb {
                            n.notebook = next.clone();
                            save_user_note(n);
                        }
                    }
                    if let Some(col) = self.st.notebook_colors.remove(&nb) {
                        self.st.notebook_colors.insert(next, col);
                    }
                }
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::NotebookDelete(nb) => {
                if self.st.notebooks.len() > 1 {
                    self.st.notebooks.retain(|x| *x != nb);
                    for n in &mut self.st.user_notes {
                        if n.notebook == nb {
                            n.notebook = "Notes".to_owned();
                            save_user_note(n);
                        }
                    }
                    if self.st.notebook == nb {
                        self.st.notebook = "Notes".to_owned();
                    }
                }
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::NotebookColor(nb, idx) => {
                self.st.notebook_colors.insert(nb, idx);
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::NoteSortNext => {
                self.st.note_sort = match self.st.note_sort {
                    NoteSort::Modified => NoteSort::Created,
                    NoteSort::Created => NoteSort::Title,
                    NoteSort::Title => NoteSort::Modified,
                };
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::NotesToggleSidebar => {
                self.st.notes_sidebar ^= true;
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::NotesToggleFmt => {
                self.st.notes_fmt_open ^= true;
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::NoteFormat(fmt) => {
                self.apply_note_format(fmt);
            }
            Act::NewNotebook => {
                let n = self.st.notebooks.len() + 1;
                let nb = format!("Notebook {n}");
                self.st.notebooks.push(nb.clone());
                self.st.notebook = nb;
                self.st.note_open = None;
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Act::NoteChecklist => {
                let mut tb = self.st.drafts.get(&Field::NoteBody).cloned().unwrap_or_default();
                if !tb.text.is_empty() && !tb.text.ends_with('\n') {
                    tb.text.push('\n');
                }
                tb.text += "- [ ] ";
                tb.caret = tb.text.len();
                tb.anchor = tb.caret;
                self.st.drafts.insert(Field::NoteBody, tb);
                self.set_field(Some(Field::NoteBody));
                self.commit_field();
                self.dirty |= topic::EDIT | topic::LISTS | topic::VIEW;
            }
            Act::NoteRemind => {
                self.commit_field();
                if let Some(id) = self.st.note_open {
                    if let Some(title) = self.st.user_notes.iter().find(|n| n.id == id).map(|n| n.title.clone()) {
                        let start = self.st.now + 30 * 60;
                        self.st.own.push(OwnEvent { title: title.clone(), start });
                        self.events_changed();
                        self.say("Reminder set", &title);
                    }
                }
            }
            Act::AddReminder(title, start) => {
                self.st.own.push(OwnEvent { title: title.clone(), start });
                self.events_changed();
                self.say("Reminder set", &title);
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::RefreshWifi => self.after(Tick::Rescan, 0),
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::BluetoothToggle(id) => {
                let _ = self.to.net.send(net::Cmd::BluetoothToggle(id));
                self.dirty |= topic::NET;
            }
            Act::Airplane(on) => {
                self.st.net.airplane = on;
                if on {
                    if self.st.net.wifi.is_some() {
                        self.st.net.wifi = Some(false);
                    }
                    if self.st.net.bluetooth.is_some() {
                        self.st.net.bluetooth = Some(false);
                    }
                }
                let _ = self.to.net.send(net::Cmd::AirplaneMode(on));
                self.dirty |= topic::NET;
            }
            Act::Hotspot(on) => {
                self.st.net.hotspot = Some(on);
                let _ = self.to.net.send(net::Cmd::HotspotPower(on));
                self.dirty |= topic::NET;
            }
            Act::NightLight => {
                let next = !self.st.night_light.or_else(util::night_light).unwrap_or(false);
                if util::set_night_light(next) {
                    self.st.night_light = Some(next);
                    self.dirty |= topic::VIEW;
                } else {
                    self.act(Act::Url("ms-settings:nightlight".into()), at);
                }
            }
            Act::NearbySharing => {
                let next = !self.st.nearby_sharing.or_else(util::nearby_sharing).unwrap_or(false);
                if util::set_nearby_sharing(next) {
                    self.st.nearby_sharing = Some(next);
                    self.dirty |= topic::VIEW;
                } else {
                    self.act(Act::Url("ms-settings:nearbysharing".into()), at);
                }
            }
            Act::RotationLock => {
                let next = !self.st.rotation_lock.or_else(util::rotation_lock).unwrap_or(false);
                if util::set_rotation_lock(next) {
                    self.st.rotation_lock = Some(next);
                    self.dirty |= topic::VIEW;
                } else {
                    self.act(Act::Url("ms-settings:display".into()), at);
                }
            }
            Act::Cast => {
                self.expect();
                self.close(false);
                util::thread("cast", || {
                    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_K, VK_LWIN};
                    std::thread::sleep(Duration::from_millis(120));
                    util::send_chord(&[VK_LWIN], VK_K);
                });
            }
            Act::LiveCaptions => {
                self.expect();
                self.close(false);
                util::thread("captions", || {
                    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_L, VK_LWIN};
                    std::thread::sleep(Duration::from_millis(120));
                    util::send_chord(&[VK_LWIN, VK_CONTROL], VK_L);
                });
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::MicMute(m) => {
                self.st.sound.mic_muted = m;
                let _ = self.to.audio.send(audio::Cmd::MicMute(m));
                self.dirty |= topic::SOUND;
            }
            Act::MicDevice(id) => {
                self.st.sound.mic_device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::MicDevice(id));
                self.dirty |= topic::SOUND;
            }
            Act::SessionDevice(exe, id) => {
                let _ = self.to.audio.send(audio::Cmd::SessionDevice(exe, id));
                self.dirty |= topic::SOUND;
            }
            Act::SwitchDesktop(idx) => {
                self.close(false);
                util::thread("desktop", move || wins::switch_desktop(idx));
            }
            Act::NewDesktop => {
                self.close(false);
                util::thread("new-desktop", || wins::create_desktop());
            }
            Act::SnapWindow(hwnd, r) => {
                self.close(false);
                wins::snap_window(hwnd, r);
            }
            Act::EmptyRecycleBin => {
                self.close(false);
                util::thread("recycle-bin", || util::empty_recycle_bin());
                self.say(tr("Recycle Bin emptied"), "");
            }
            Act::RestartAudio => {
                self.close(false);
                util::thread("restart-audio", || {
                    util::run("net", "stop audiosrv /y", true);
                    std::thread::sleep(Duration::from_millis(400));
                    util::run("net", "start audiosrv", true);
                });
            }
            Act::StashFiles(files) => {
                self.close(false);
                if !files.is_empty() {
                    self.keep(smooth_core::stash::StashKind::Files(files));
                }
            }
            Act::FormatJson(id) => {
                if let Some(item) = self.st.stash.get(id) {
                    if let smooth_core::stash::StashKind::Text(t) = &item.kind {
                        if let Some(pretty) = smooth_core::stash::pretty_json(t) {
                            let _ = self.copy(&pretty);
                            self.say(tr("Formatted JSON copied"), "");
                        }
                    }
                }
            }
            Act::ClipEdit(id) => {
                if id == 0 || self.st.clip_edit == Some(id) {
                    self.st.clip_edit = None;
                    self.set_field(Some(Field::Clips));
                } else if let Some(smooth_core::stash::StashKind::Text(t)) = self.st.stash.get(id).map(|i| &i.kind) {
                    self.st.clip_edit = Some(id);
                    let mut tb = TextBox::default();
                    tb.text = t.clone();
                    tb.caret = t.len();
                    tb.anchor = tb.caret;
                    self.st.drafts.insert(Field::ClipEdit, tb);
                    self.set_field(Some(Field::ClipEdit));
                }
                self.dirty |= topic::VIEW;
            }
            Act::ClipSave(id) => {
                let text = self.st.draft(Field::ClipEdit).to_string();
                if self.st.stash.set_text(id, text) {
                    self.forget_pictures(vec![]);
                    self.list_clips();
                    self.say(tr("Updated"), "");
                }
                self.st.clip_edit = None;
                self.set_field(Some(Field::Clips));
                self.dirty |= topic::VIEW;
            }
            Act::CopyOcr(id) => {
                if let Some(text) = self.st.stash.get(id).and_then(|i| i.ocr.clone()) {
                    let _ = self.copy(&text);
                    self.say(tr("Copied"), &text);
                }
            }
            Act::PastePlain(id) => self.paste_plain(id),
            Act::ApplyPreset(p) => {
                self.st.undo_cfg = Some(self.st.cfg.clone());
                self.set(|c| c.look.apply_preset(p));
            }
            Act::ExportTheme => {
                if let Some(t) = self.st.cfg.look.export_theme() {
                    let _ = self.copy(&t);
                    self.say(tr("Theme copied"), "");
                }
            }
            Act::ImportTheme => {
                let txt = self.st.stash.items.iter().find_map(|i| match &i.kind {
                    smooth_core::stash::StashKind::Text(t) => Some(t.clone()),
                    _ => None,
                });
                if let Some(txt) = txt {
                    if let Some(look) = smooth_core::config::Look::import_theme(&txt) {
                        self.st.undo_cfg = Some(self.st.cfg.clone());
                        self.set(|c| c.look = look);
                        self.say(tr("Theme imported"), "");
                    }
                }
            }
            Act::ExportConfig => {
                if let Some(t) = self.st.cfg.export_toml() {
                    let _ = self.copy(&t);
                    self.say(tr("Settings copied"), "");
                }
            }
            Act::ImportConfig => {
                let txt = self.st.stash.items.iter().find_map(|i| match &i.kind {
                    smooth_core::stash::StashKind::Text(t) => Some(t.clone()),
                    _ => None,
                });
                if let Some(txt) = txt {
                    let parsed = smooth_core::config::Config::parse(&txt);
                    self.st.undo_cfg = Some(self.st.cfg.clone());
                    self.set(|c| *c = parsed);
                    self.say(tr("Settings imported"), "");
                }
            }
            Act::UndoConfig => {
                if let Some(prev) = self.st.undo_cfg.take() {
                    self.set(|c| *c = prev);
                }
            }
            Act::RestartSmooth => {
                if let Ok(exe) = std::env::current_exe() {
                    let p = exe.to_string_lossy().into_owned();
                    util::run(&p, "", false);
                    self.quit();
                }
            }
            Act::ChooseFont => jobs::choose_font(&self.link),
            Act::ChooseFolder => jobs::choose_folder(&self.link),
            Act::ToggleFolder(path) => {
                let name = std::path::Path::new(&path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| path.clone());
                let low = name.to_ascii_lowercase();
                let hit = self.st.wins.iter().find(|w| {
                    let t = w.title.to_ascii_lowercase();
                    let is_explorer = w.exe.to_ascii_lowercase().ends_with("explorer.exe")
                        || w.aumid.eq_ignore_ascii_case("Microsoft.Windows.Explorer");
                    is_explorer && (t == low || t.starts_with(&format!("{low} - ")) || t.starts_with(&format!("{low} and ")))
                }).map(|w| (w.hwnd, w.minimized));
                if let Some((hwnd, minimized)) = hit {
                    self.close(false);
                    if !minimized && hwnd == self.st.active {
                        wins::minimize(hwnd);
                    } else {
                        wins::activate(hwnd);
                    }
                    self.after(Tick::Windows, 150);
                } else {
                    self.act(Act::Url(path), at);
                }
            }
            Act::GroupApps(a, b) => {
                let mut created = None;
                self.set(|c| {
                    if let Some(id) = b.strip_prefix("group:") {
                        c.bar.add_to_app_group(id, &a);
                    } else if let Some(id) = a.strip_prefix("group:") {
                        c.bar.add_to_app_group(id, &b);
                    } else {
                        let id = c.bar.create_app_group("", vec![a.clone(), b.clone()]);
                        created = Some(id);
                    }
                });
                if let Some(gid) = created {
                    let gkey = format!("group:{gid}");
                    if let Some(pos) = self.st.order.iter().position(|o| o == &b || o == &a) {
                        self.st.order.insert(pos, gkey);
                    } else {
                        self.st.order.push(gkey);
                    }
                    self.windows();
                }
                self.dirty |= topic::APPS;
            }
            Act::AddToGroup(gid, app_id) => {
                self.set(|c| c.bar.add_to_app_group(&gid, &app_id));
                self.dirty |= topic::APPS;
            }
            Act::RemoveFromGroup(gid, app_id) => {
                let mut dissolved = false;
                let mut leftover = None;
                self.set(|c| {
                    if let Some(g) = c.bar.app_group(&gid) {
                        if g.apps.len() <= 2 {
                            leftover = g.apps.iter().find(|a| *a != &app_id).cloned();
                        }
                    }
                    c.bar.remove_from_app_group(&gid, &app_id);
                    dissolved = c.bar.app_group(&gid).is_none();
                });
                if dissolved {
                    let gkey = format!("group:{gid}");
                    if let Some(pos) = self.st.order.iter().position(|o| o == &gkey) {
                        if let Some(rem) = leftover {
                            self.st.order[pos] = rem;
                        } else {
                            self.st.order.remove(pos);
                        }
                    }
                    if matches!(self.panel(), Some(What::AppGroup(cur)) if cur == &gid) {
                        self.close(false);
                    }
                    self.windows();
                }
                self.dirty |= topic::APPS | topic::VIEW;
            }
            Act::DeleteAppGroup(gid) => {
                self.set(|c| c.bar.delete_app_group(&gid));
                let gkey = format!("group:{gid}");
                self.st.order.retain(|o| o != &gkey);
                if matches!(self.panel(), Some(What::AppGroup(cur)) if cur == &gid) {
                    self.close(false);
                }
                self.windows();
                self.dirty |= topic::APPS | topic::VIEW;
            }
            Act::SetIslandEdge(island, edge) => {
                self.set(|c| c.bar.set_island_edge(island, edge));
                self.dirty |= topic::VIEW;
            }
            Act::SetFont(name) => {
                self.set(|c| {
                    c.look.font = name.clone();
                    c.look.font_file.clear();
                });
                self.st.drafts.insert(Field::Font, TextBox::new(&name));
                self.dirty = topic::ALL;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                self.st.mode = Some(m);
                let _ = self.to.power.send(power::Pick::Mode(m));
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = self.to.power.send(power::Pick::Plan(id));
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                if shot && self.st.cfg.look.liquid_active().is_some() {
                    self.capture_pause_until = Some(Instant::now() + Duration::from_secs(12));
                    for s in &self.screens {
                        smooth_platform::wallpaper::set_capture_excluded(s.show, false);
                    }
                }
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    util::open(&u);
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || util::reveal(&p));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::Claude(to) => {
                let done = if to == Claude::Code { crate::install::claude_setup() } else { crate::install::claude_undo() };
                match &done {
                    Ok(()) if to == Claude::Code => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Ok(()) => {}
                    Err(e) => self.say(tr("That did not work"), e),
                }
                if done.is_ok() || to == Claude::Off {
                    self.set(|c| c.ai.claude = to != Claude::Off);
                }
                self.after(Tick::Limits, 0);
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
    }

    pub(crate) fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.launch(id.to_string(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            self.to.notes(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let point = |x: f32, y: f32| (screen.m.x + (x * screen.scale).round() as i32, screen.m.y + (y * screen.scale).round() as i32);
            let (x, y) = point(at.x, at.y);
            let ((left, top), (right, bottom)) = (point(at.from.x, at.from.y), point(at.from.right(), at.from.bottom()));
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y, RECT { left, top, right, bottom });
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips | Field::TraySearch | Field::NoteSearch => {}
            Field::Reminder => {
                let today = self.st.today();
                let (title, start) = if let Some(e) = quickadd::parse(&text, today, today) {
                    (e.title, e.day.at(e.minutes.unwrap_or_else(|| smooth_core::date::minutes(self.st.now) + 15)))
                } else if !text.trim().is_empty() {
                    (text.trim().to_owned(), self.st.now + 15 * 60)
                } else {
                    return;
                };
                self.st.own.push(OwnEvent { title, start });
                self.events_changed();
                clear(self);
            }
            Field::ClipEdit => {
                if let Some(id) = self.st.clip_edit {
                    let text = self.st.draft(Field::ClipEdit).to_string();
                    if self.st.stash.set_text(id, text) {
                        self.forget_pictures(vec![]);
                        self.list_clips();
                        self.say(tr("Updated"), "");
                    }
                }
                self.st.clip_edit = None;
                self.set_field(Some(Field::Clips));
                self.dirty |= topic::VIEW;
            }
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                let page = if f == Field::Agenda { self.st.day } else { today };
                let Some(e) = quickadd::parse(&text, today, page) else { return };
                let day = e.day;
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::NoteTitle => {
                self.set_field(Some(Field::NoteBody));
                if let Some(tb) = self.st.drafts.get_mut(&Field::NoteBody) {
                    tb.caret = 0;
                    tb.anchor = 0;
                }
                self.dirty |= topic::EDIT;
            }
            Field::WorldClock => {
                if let Some((city, mins)) = parse_world_clock(&self.st.draft(Field::WorldClock)) {
                    self.set(|c| c.home.world_clocks.push((city, mins)));
                    self.st.world_clock_add = false;
                    self.set_field(None);
                    self.dirty |= topic::CLOCK | topic::VIEW;
                }
            }
            Field::Name | Field::Font | Field::Github | Field::AppGroupName | Field::NoteBody => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::NoteTitle => {
                if let Some(id) = self.st.note_open {
                    if let Some(n) = self.st.user_notes.iter_mut().find(|n| n.id == id) {
                        if n.title != t {
                            n.title = t;
                            n.updated = util::now();
                            save_user_note(n);
                            self.dirty |= topic::LISTS | topic::VIEW;
                        }
                    }
                }
            }
            Field::NoteBody => {
                if let Some(id) = self.st.note_open {
                    let body = self.st.draft(Field::NoteBody).to_string();
                    if let Some(n) = self.st.user_notes.iter_mut().find(|n| n.id == id) {
                        if n.body != body {
                            n.body = body;
                            n.updated = util::now();
                            save_user_note(n);
                            self.dirty |= topic::LISTS | topic::VIEW;
                        }
                    }
                }
            }
            Field::AppGroupName => {
                if let Some(What::AppGroup(gid)) = self.panel().cloned() {
                    if !t.is_empty() {
                        self.set(|c| c.bar.rename_app_group(&gid, &t));
                        self.dirty |= topic::APPS | topic::VIEW;
                    }
                }
            }
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => {
                if self.st.cfg.look.font != t {
                    self.set(|c| {
                        c.look.font = t;
                        c.look.font_file.clear();
                    });
                }
            }
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }

    pub fn apply_note_format(&mut self, fmt: NoteFmt) {
        if self.st.note_open.is_none() {
            return;
        }
        let mut tb = self.st.drafts.get(&Field::NoteBody).cloned().unwrap_or_default();
        match fmt {
            NoteFmt::Undo => {
                if let Some(prev) = self.st.note_undo.pop() {
                    self.st.note_redo.push(tb.text.clone());
                    tb = TextBox::new(&prev);
                }
            }
            NoteFmt::Redo => {
                if let Some(next) = self.st.note_redo.pop() {
                    self.st.note_undo.push(tb.text.clone());
                    tb = TextBox::new(&next);
                }
            }
            _ => {
                self.st.note_undo.push(tb.text.clone());
                self.st.note_redo.clear();
                let (wrap_l, wrap_r) = match fmt {
                    NoteFmt::Bold => ("**", "**"),
                    NoteFmt::Italic => ("*", "*"),
                    NoteFmt::Underline => ("__", "__"),
                    NoteFmt::Strike => ("~~", "~~"),
                    NoteFmt::Code => ("`", "`"),
                    NoteFmt::H1 => ("# ", ""),
                    NoteFmt::H2 => ("## ", ""),
                    NoteFmt::Bullet => ("• ", ""),
                    NoteFmt::Numbered => ("1. ", ""),
                    NoteFmt::Undo | NoteFmt::Redo => ("", ""),
                };
                if wrap_r.is_empty() {
                    // Line prefix at current line start.
                    let chars: Vec<char> = tb.text.chars().collect();
                    let mut line_start = tb.caret.min(chars.len());
                    while line_start > 0 && chars[line_start - 1] != '\n' {
                        line_start -= 1;
                    }
                    let mut next = String::new();
                    next.extend(&chars[..line_start]);
                    next.push_str(wrap_l);
                    next.extend(&chars[line_start..]);
                    let shift = wrap_l.chars().count();
                    let new_caret = tb.caret + shift;
                    tb.text = next;
                    tb.caret = new_caret;
                    tb.anchor = new_caret;
                } else {
                    let sel = tb.selected();
                    if sel.is_empty() {
                        tb.insert(&format!("{wrap_l}{wrap_r}"));
                        let back = wrap_r.chars().count();
                        tb.caret = tb.caret.saturating_sub(back);
                        tb.anchor = tb.caret;
                    } else {
                        tb.insert(&format!("{wrap_l}{sel}{wrap_r}"));
                    }
                }
            }
        }
        self.st.drafts.insert(Field::NoteBody, tb);
        self.set_field(Some(Field::NoteBody));
        self.commit_field();
        self.dirty |= topic::LISTS | topic::EDIT;
    }
}

fn parse_world_clock(raw: &str) -> Option<(String, i32)> {
    let s = raw.trim();
    let (city_part, off_part) = s.rsplit_once(char::is_whitespace)?;
    let city = city_part.trim();
    if city.is_empty() {
        return None;
    }
    let off = off_part.trim().trim_start_matches("UTC").trim_start_matches("utc");
    let (sign, rest) = if let Some(r) = off.strip_prefix('+') {
        (1, r)
    } else if let Some(r) = off.strip_prefix('-') {
        (-1, r)
    } else {
        (1, off)
    };
    let (h, m) = if let Some((hs, ms)) = rest.split_once(':') {
        (hs.parse::<i32>().ok()?, ms.parse::<i32>().ok()?)
    } else {
        (rest.parse::<i32>().ok()?, 0)
    };
    if !(0..=14).contains(&h) || !(0..=59).contains(&m) {
        return None;
    }
    Some((city.to_owned(), sign * (h * 60 + m)))
}
