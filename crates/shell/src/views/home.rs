//! The pill's main panel: music, timer, things kept, the day.
use super::bar::{greeting, music_color};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::date::{clock, countdown, minutes};
use smooth_core::i18n::{capital, long_date, tr, weekday_short};
use smooth_core::stash::StashKind;
use smooth_core::{rect, Rect};

const W: f32 = 520.0;
const W_CLOCK: f32 = 640.0;
const PAD: f32 = 18.0;
const LIST: f32 = 196.0;

fn tabs(st: &State) -> Vec<Tab> {
    let h = &st.cfg.home;
    [(h.stash, Tab::Stash), (h.todo, Tab::Todo), (true, Tab::Notes)].into_iter().filter(|t| t.0).map(|t| t.1).collect()
}
/// The tab on show; the chosen one may have been switched off.
fn tab(st: &State) -> Option<Tab> {
    let t = tabs(st);
    t.iter().copied().find(|x| *x == st.tab).or(t.first().copied())
}
fn weeks(st: &State) -> usize {
    if !st.month {
        return 1;
    }
    let first = smooth_core::date::Date::new(st.day.y, st.day.m, 1);
    let start = first.week_start(st.cfg.general.week_starts_monday);
    ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7)
}
fn agenda_height(st: &State) -> f32 {
    let n = st.agenda(st.day).len();
    if n == 0 {
        40.0
    } else {
        n.min(4) as f32 * 40.0
    }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    use smooth_core::config::HomeLayout;
    let h = &st.cfg.home;
    let has_media = h.media && st.track.is_some();
    let has_stats = h.stats;
    let media_h = if has_media { 89.0 + 10.0 } else { 0.0 };
    let (w, body_h) = match h.layout {
        HomeLayout::Split => {
            let left_h: f32 = media_h + if has_stats { 166.0 + 10.0 + 94.0 } else { 0.0 };
            let right_h: f32 = 230.0 + if has_stats { 10.0 + 94.0 } else { 0.0 };
            (640.0f32.min(ctx.w - 24.0), left_h.max(right_h))
        }
        HomeLayout::Compact => {
            let stats_h = if has_stats { 76.0 + 10.0 } else { 0.0 };
            (500.0f32.min(ctx.w - 24.0), media_h + stats_h + 188.0)
        }
        HomeLayout::Cards | HomeLayout::Dashboard => {
            let stats_h = if has_stats { 184.0 + 10.0 } else { 0.0 };
            (600.0f32.min(ctx.w - 24.0), media_h + stats_h + 206.0)
        }
        HomeLayout::Classic | HomeLayout::Focus => {
            let stats_h = if has_stats { 94.0 + 10.0 } else { 0.0 };
            (W, media_h + stats_h + 224.0)
        }
    };
    let y = PAD + 50.0 + 12.0 + body_h + PAD;
    (w, y.min(ctx.h - 24.0))
}

pub fn notes_size(_st: &State, ctx: Ctx) -> (f32, f32) {
    (720.0f32.min(ctx.w - 24.0), 430.0f32.min(ctx.h - 24.0))
}

pub fn notes_draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(14.0, 14.0);
    if st.notes_sidebar {
        let mut side = a.cut_left(166.0);
        a.cut_left(10.0);

        let mut back = side.cut_top(34.0);
        ui.icon_button(back.cut_left(28.0).center(26.0, 26.0), g::LEFT, "Collapse sidebar", Act::NotesToggleSidebar);
        ui.icon_button(back.cut_right(28.0).center(26.0, 26.0), g::HOME, "Home", Act::Open(What::Home));
        ui.text("Notes", back.inset(6.0, 0.0), 15.0, 600, c.text);
        side.cut_top(8.0);

        // All Notes row
        let all_active = st.notebook == "__all__";
        let all_r = side.cut_top(32.0).inset(0.0, 1.0);
        if all_active {
            ui.p.fill(all_r, 9.0, c.card);
        }
        ui.spot(all_r, "All Notes", 9.0, Act::SelectNotebook("__all__".into())).role = Role::Radio(all_active);
        ui.p.icon(g::TODO, rect(all_r.x + 8.0, all_r.y, 20.0, all_r.h), 13.0, c.accent);
        let all_cnt = st.user_notes.iter().filter(|n| !n.trashed).count();
        if all_cnt > 0 {
            ui.right(&all_cnt.to_string(), rect(all_r.right() - 28.0, all_r.y, 20.0, all_r.h), 11.5, 500, c.dim);
        }
        ui.text("All Notes", rect(all_r.x + 32.0, all_r.y, all_r.w - 60.0, all_r.h), 13.0, if all_active { 600 } else { 400 }, if all_active { c.text } else { c.dim });

        let nb_colors = [c.warn, c.accent, smooth_core::color::rgb(0xa78bfa), c.good];
        for (idx, nb) in st.notebooks.iter().enumerate() {
            let active = st.notebook == *nb;
            let r = side.cut_top(32.0).inset(0.0, 1.0);
            if active {
                ui.p.fill(r, 9.0, c.card);
            }
            let s = ui.spot(r, nb, 9.0, Act::SelectNotebook(nb.clone()));
            s.role = Role::Radio(active);
            s.alt = Act::Open(What::Menu(Menu::Notebook(nb.clone())));
            let ci = st.notebook_colors.get(nb).copied().unwrap_or(idx);
            let col = nb_colors[ci % nb_colors.len()];
            ui.p.icon(g::EDIT, rect(r.x + 8.0, r.y, 20.0, r.h), 13.0, col);
            ui.icon_button(rect(r.right() - 24.0, r.cy() - 11.0, 22.0, 22.0), g::MORE, "Notebook options", Act::Open(What::Menu(Menu::Notebook(nb.clone()))));
            let cnt = st.user_notes.iter().filter(|n| !n.trashed && n.notebook == *nb).count();
            if cnt > 0 {
                ui.right(&cnt.to_string(), rect(r.right() - 44.0, r.y, 18.0, r.h), 11.5, 500, c.dim);
            }
            ui.text(nb, rect(r.x + 32.0, r.y, r.w - 76.0, r.h), 13.0, if active { 600 } else { 400 }, if active { c.text } else { c.dim });
        }
        side.cut_top(4.0);
        ui.button(side.cut_top(28.0), Some(g::ADD), "New notebook", Kind::Quiet, Act::NewNotebook);

        // Trash at bottom of sidebar
        let trash_r = side.cut_bottom(32.0).inset(0.0, 1.0);
        let trash_active = st.notebook == "__trash__";
        if trash_active {
            ui.p.fill(trash_r, 9.0, c.card);
        }
        ui.spot(trash_r, "Trash", 9.0, Act::SelectNotebook("__trash__".into())).role = Role::Radio(trash_active);
        ui.p.icon(g::DELETE, rect(trash_r.x + 8.0, trash_r.y, 20.0, trash_r.h), 13.0, c.dim);
        let trash_cnt = st.user_notes.iter().filter(|n| n.trashed).count();
        if trash_cnt > 0 {
            ui.right(&trash_cnt.to_string(), rect(trash_r.right() - 28.0, trash_r.y, 20.0, trash_r.h), 11.5, 500, c.dim);
        }
        ui.text("Trash", rect(trash_r.x + 32.0, trash_r.y, trash_r.w - 60.0, trash_r.h), 13.0, if trash_active { 600 } else { 400 }, if trash_active { c.text } else { c.dim });
    }

    let mut mid = a.cut_left(if st.notes_sidebar { 216.0 } else { 236.0 });
    a.cut_left(10.0);
    let mut ed_col = a;

    // Middle column: Expand (if collapsed) + Search + Sort + (+) button + Note list
    let mut top = mid.cut_top(34.0);
    if !st.notes_sidebar {
        ui.icon_button(top.cut_left(28.0).center(26.0, 26.0), g::RIGHT, "Show sidebar", Act::NotesToggleSidebar);
        top.cut_left(4.0);
    }
    let add_r = top.cut_right(32.0).center(30.0, 30.0);
    ui.p.fill(add_r, 15.0, c.warn);
    ui.p.icon(g::ADD, add_r, 14.0, c.solid);
    ui.spot(add_r, "New note", 15.0, Act::UserNoteNew);
    top.cut_right(4.0);
    let sort_lbl = match st.note_sort {
        NoteSort::Modified => "Mod",
        NoteSort::Created => "New",
        NoteSort::Title => "A-Z",
    };
    ui.button(top.cut_right(44.0).center(44.0, 28.0), None, sort_lbl, Kind::Quiet, Act::NoteSortNext);
    top.cut_right(4.0);
    ui.field(top, Field::NoteSearch, "Search every note", Some(g::SEARCH), 12.0);
    mid.cut_top(8.0);

    let q = st.draft(Field::NoteSearch).trim().to_ascii_lowercase();
    let is_trash = st.notebook == "__trash__";
    if is_trash && q.is_empty() && st.user_notes.iter().any(|n| n.trashed) {
        ui.button(mid.cut_bottom(30.0), Some(g::DELETE), "Empty trash", Kind::Quiet, Act::UserNoteEmptyTrash);
        mid.cut_bottom(4.0);
    }
    let mut list: Vec<&UserNote> = st
        .user_notes
        .iter()
        .filter(|n| {
            if !q.is_empty() {
                !n.trashed && (n.display_title().to_ascii_lowercase().contains(&q) || n.body.to_ascii_lowercase().contains(&q))
            } else if is_trash {
                n.trashed
            } else if st.notebook == "__all__" {
                !n.trashed
            } else {
                !n.trashed && n.notebook == st.notebook
            }
        })
        .collect();
    list.sort_by(|a, b| {
        b.pinned.cmp(&a.pinned).then_with(|| match st.note_sort {
            NoteSort::Modified => b.updated.cmp(&a.updated),
            NoteSort::Created => b.created.cmp(&a.created),
            NoteSort::Title => a.display_title().to_ascii_lowercase().cmp(&b.display_title().to_ascii_lowercase()),
        })
    });
    if list.is_empty() {
        let (msg, sub) = if !q.is_empty() {
            ("No matching notes", "Try another keyword")
        } else if is_trash {
            ("Trash is empty", "Deleted notes wait here")
        } else {
            ("No notes here", "Tap + to create a note")
        };
        ui.empty(mid, g::EDIT, msg, sub);
    } else {
        for n in list.iter().take(6) {
            let mut r = mid.cut_top(64.0).inset(0.0, 2.0);
            let sel = st.note_open == Some(n.id);
            if sel {
                ui.p.fill(r, 11.0, c.accent.alpha(0.18));
                ui.p.stroke(r, 11.0, 1.2, c.accent.alpha(0.6));
            } else {
                ui.p.fill(r, 11.0, c.card.alpha(0.5));
            }
            let s = ui.spot(r, &n.display_title(), 11.0, Act::UserNoteOpen(n.id));
            s.role = Role::Radio(sel);
            s.alt = Act::Open(What::Menu(Menu::UserNote(n.id)));
            r = r.inset(10.0, 6.0);
            let mut top_r = r.cut_top(18.0);
            ui.right(&ago(st, n.updated), top_r.cut_right(48.0), 10.5, 400, c.faint);
            if n.pinned {
                ui.p.icon(g::PIN, top_r.cut_left(14.0), 10.5, c.accent);
                top_r.cut_left(3.0);
            }
            let title_s = n.display_title();
            ui.text(&title_s, top_r, 12.5, 600, c.text);
            let preview: String = n.body.lines().map(str::trim).filter(|l| !l.is_empty()).take(2).collect::<Vec<_>>().join(" · ");
            if !preview.is_empty() {
                if !q.is_empty() && preview.to_ascii_lowercase().contains(&q) {
                    ui.p.fill(rect(r.x, r.y + 3.0, r.w, 15.0), 4.0, c.warn.alpha(0.16));
                }
                ui.p.text(&preview, rect(r.x, r.y + 2.0, r.w, 28.0), smooth_compose::TextStyle { size: 11.0, weight: 400, align: Align::Left, color: c.dim, wrap: true });
            }
        }
    }

    // Right column: Editor + Optional Formatting Bar + Bottom toolbar
    ui.p.fill(ed_col, 14.0, c.card);
    let mut foot = ed_col.cut_bottom(44.0).inset(12.0, 6.0);
    if let Some(nid) = st.note_open {
        let cur_note = st.user_notes.iter().find(|n| n.id == nid);
        let trashed = cur_note.is_some_and(|n| n.trashed);
        let pinned = cur_note.is_some_and(|n| n.pinned);

        // Right utility group: fixed 32x32 icons with 6px gaps, reserved first so they never collide.
        let icon_s = 32.0;
        let gap = 6.0;
        let del_r = foot.cut_right(icon_s);
        ui.icon_button(del_r, g::DELETE, if trashed { "Delete permanently" } else { "Move to Trash" }, Act::UserNoteDelete(nid));
        foot.cut_right(gap);
        let copy_r = foot.cut_right(icon_s);
        ui.icon_button(copy_r, g::COPY, "Copy note", Act::UserNoteCopy(nid));
        foot.cut_right(gap);
        let pin_r = foot.cut_right(icon_s);
        if trashed {
            ui.icon_button(pin_r, g::REFRESH, "Restore note", Act::UserNoteRestore(nid));
        } else {
            ui.icon_button(pin_r, if pinned { g::UNPIN } else { g::PIN }, if pinned { "Unpin" } else { "Pin to top" }, Act::UserNotePin(nid));
        }
        foot.cut_right(8.0);

        // Left action group: full labels when there is room, compact icon-only pills when narrow.
        let aa_w = 38.0;
        let chk_w = ui.p.measure("Checklist", 13.0, 600).ceil() + 36.0;
        let rem_w = ui.p.measure("Remind me", 13.0, 600).ceil() + 36.0;
        let full_w = aa_w + gap + chk_w + gap + rem_w;

        let aa_r = foot.cut_left(aa_w);
        ui.button(aa_r, None, "Aa", if st.notes_fmt_open { Kind::Primary } else { Kind::Normal }, Act::NotesToggleFmt).tip = Some("Formatting".into());
        foot.cut_left(gap);

        if full_w <= foot.w + aa_w + gap {
            let chk_r = foot.cut_left(chk_w);
            ui.button(chk_r, Some(g::CHECK), "Checklist", Kind::Normal, Act::NoteChecklist).tip = Some("Insert checklist".into());
            foot.cut_left(gap);
            let rem_r = foot.cut_left(rem_w);
            ui.button(rem_r, Some(g::BELL), "Remind me", Kind::Normal, Act::NoteRemind).tip = Some("Set reminder".into());
        } else {
            let pill_w = 34.0;
            let chk_r = foot.cut_left(pill_w);
            ui.button(chk_r, Some(g::CHECK), "", Kind::Normal, Act::NoteChecklist).tip = Some("Checklist".into());
            foot.cut_left(gap);
            let rem_r = foot.cut_left(pill_w);
            ui.button(rem_r, Some(g::BELL), "", Kind::Normal, Act::NoteRemind).tip = Some("Remind me".into());
        }

        if st.notes_fmt_open {
            let fmt_bar = ed_col.cut_bottom(36.0).inset(12.0, 3.0);
            let bar_bg = if c.dark { smooth_core::color::rgb(0x262830).alpha(0.95) } else { c.solid.alpha(0.92) };
            ui.p.fill(fmt_bar, 10.0, bar_bg);
            ui.p.stroke(fmt_bar, 10.0, 1.0, c.text.alpha(0.14));

            let empty = smooth_core::edit::TextBox::default();
            let tb = st.drafts.get(&Field::NoteBody).unwrap_or(&empty);
            let chars: Vec<char> = tb.text.chars().collect();
            let pos = tb.caret.min(chars.len());
            let mut ls = pos;
            while ls > 0 && chars[ls - 1] != '\n' {
                ls -= 1;
            }
            let cur_line: String = chars[ls..pos].iter().collect();

            let items = [
                ("B", "Bold", NoteFmt::Bold, false),
                ("I", "Italic", NoteFmt::Italic, false),
                ("U", "Underline", NoteFmt::Underline, false),
                ("S", "Strikethrough", NoteFmt::Strike, false),
                ("H1", "Heading 1", NoteFmt::H1, cur_line.starts_with("# ") && !cur_line.starts_with("## ")),
                ("H2", "Heading 2", NoteFmt::H2, cur_line.starts_with("## ")),
                ("•", "Bullet list", NoteFmt::Bullet, cur_line.starts_with("• ") || cur_line.starts_with("- ")),
                ("1.", "Numbered list", NoteFmt::Numbered, cur_line.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|ch| ch.is_ascii_digit()))),
                ("</>", "Code", NoteFmt::Code, false),
                ("↶", "Undo (Ctrl+Z)", NoteFmt::Undo, false),
                ("↷", "Redo (Ctrl+Shift+Z)", NoteFmt::Redo, false),
            ];
            let cols = fmt_bar.inset(5.0, 3.0).columns(items.len(), 3.0);
            for (cr, (lbl, tip, fmt, active)) in cols.into_iter().zip(items) {
                if active {
                    ui.p.fill(cr, 7.0, c.accent.alpha(0.28));
                }
                ui.center(lbl, cr, 12.0, 700, if active { c.accent } else { c.text });
                ui.spot(cr, tip, 7.0, Act::NoteFormat(fmt)).tip = Some(tip.into());
            }
        }

        let mut ed = ed_col.inset(18.0, 14.0);
        let mut title_row = ed.cut_top(34.0);
        let saved_txt = cur_note.map_or("Saved".to_owned(), |n| {
            let age = (smooth_platform::util::now() - n.updated).max(0);
            if age < 5 { "Edited just now".into() } else { format!("Saved · {}", ago(st, n.updated)) }
        });
        let sw = ui.p.measure(&saved_txt, 10.5, 400) + 6.0;
        ui.right(&saved_txt, title_row.cut_right(sw), 10.5, 400, c.faint);
        title_row.cut_right(6.0);
        let ts = ui.spot(title_row, "Untitled note", 12.0, Act::Field(Field::NoteTitle));
        ts.role = Role::Field;
        ts.glow = None;
        ui.edit(title_row, Field::NoteTitle, "Untitled note", 16.0);
        ui.p.fill(ed.cut_top(1.0), 0.5, c.track);
        ed.cut_top(14.0);

        let bs = ui.spot(ed, "Notes", 12.0, Act::Field(Field::NoteBody));
        bs.role = Role::Field;
        bs.glow = None;
        let on = st.field == Some(Field::NoteBody);
        let empty = smooth_core::edit::TextBox::default();
        let tb = st.drafts.get(&Field::NoteBody).unwrap_or(&empty);
        let text = if on { tb.display_text() } else { tb.text.clone() };
        let caret_ch = if on { tb.display_caret() } else { tb.caret };
        let sel = if on && tb.preedit_range().is_none() {
            let m = tb.selection();
            (m.0 != m.1).then_some(m)
        } else {
            None
        };
        let lines = wrap_note_lines(ui.p.shared(), &text, 13.5, ed.w - 4.0);
        let (mut caret_line, mut caret_x) = (0usize, 0.0f32);
        for (li, (s_idx, e_idx, line_str)) in lines.iter().enumerate() {
            if caret_ch >= *s_idx && caret_ch <= *e_idx {
                caret_line = li;
                let prefix: String = line_str.chars().take(caret_ch - *s_idx).collect();
                caret_x = ui.p.measure(&prefix, 13.5, 400);
                break;
            }
        }
        let max_scroll = ((lines.len() as f32 * NOTE_LINE_H) - ed.h).max(0.0);
        let caret_y_raw = caret_line as f32 * NOTE_LINE_H;
        let scroll_y = if caret_y_raw + NOTE_LINE_H > ed.h {
            (caret_y_raw + NOTE_LINE_H - ed.h).min(max_scroll)
        } else {
            0.0
        };
        ui.out.edits.push((Field::NoteBody, rect(ed.x, ed.y - scroll_y, ed.w, ed.h + scroll_y), 13.5));
        ui.p.clip(ed);
        if text.is_empty() {
            ui.p.text("Start writing…", rect(ed.x, ed.y, ed.w, NOTE_LINE_H), smooth_compose::TextStyle { size: 13.5, weight: 400, align: Align::Left, color: c.faint, wrap: false });
        } else {
            for (li, (s_idx, e_idx, line_str)) in lines.iter().enumerate() {
                let ly = ed.y + li as f32 * NOTE_LINE_H - scroll_y;
                if ly + NOTE_LINE_H < ed.y || ly > ed.bottom() {
                    continue;
                }
                if let Some((sa, sb)) = sel {
                    let lo = sa.max(*s_idx);
                    let hi = sb.min(*e_idx);
                    if lo < hi {
                        let p0: String = line_str.chars().take(lo - *s_idx).collect();
                        let p1: String = line_str.chars().take(hi - *s_idx).collect();
                        let x0 = ui.p.measure(&p0, 13.5, 400);
                        let x1 = ui.p.measure(&p1, 13.5, 400);
                        ui.p.fill(rect(ed.x + x0, ly + 1.0, (x1 - x0).max(4.0), NOTE_LINE_H - 2.0), 4.0, c.accent.alpha(0.32));
                    }
                }
                ui.p.text(line_str, rect(ed.x, ly, ed.w, NOTE_LINE_H), smooth_compose::TextStyle { size: 13.5, weight: 400, align: Align::Left, color: c.text, wrap: false });
            }
        }
        if on {
            let cy = (ed.y + caret_line as f32 * NOTE_LINE_H - scroll_y + 2.0).clamp(ed.y, (ed.bottom() - 18.0).max(ed.y));
            let cr = rect((ed.x + caret_x).min(ed.right() - 2.0), cy, 1.6, 18.0);
            ui.out.caret = Some(cr);
        }
        ui.p.unclip();
    } else {
        ui.empty(ed_col, g::EDIT, "Select or create a note", "Saved as plain text on your PC");
    }
}

pub const NOTE_LINE_H: f32 = 22.0;

pub fn wrap_note_lines(sh: &smooth_compose::painter::Shared, text: &str, size: f32, max_w: f32) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let max_w = max_w.max(40.0);
    let mut idx = 0usize;
    for raw_line in text.split('\n') {
        let line_chars: Vec<char> = raw_line.chars().collect();
        if line_chars.is_empty() {
            out.push((idx, idx, String::new()));
            idx += 1;
            continue;
        }
        let mut start = 0usize;
        while start < line_chars.len() {
            let mut end = start;
            let mut last_space = None;
            while end < line_chars.len() {
                if line_chars[end].is_whitespace() {
                    last_space = Some(end);
                }
                let cand: String = line_chars[start..=end].iter().collect();
                if sh.measure(&cand, size, 400, None).0 > max_w && end > start {
                    break;
                }
                end += 1;
            }
            if end < line_chars.len() {
                if let Some(sp) = last_space.filter(|&sp| sp > start) {
                    end = sp + 1;
                }
            }
            let slice: String = line_chars[start..end].iter().collect();
            out.push((idx + start, idx + end, slice));
            start = end;
        }
        idx += line_chars.len() + 1;
    }
    if out.is_empty() {
        out.push((0, 0, String::new()));
    }
    out
}

pub fn todo_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let rows = st.todos.len().clamp(1, 6) as f32;
    (W, (PAD * 2.0 + 44.0 + 12.0 + rows * 38.0 + 48.0).min(ctx.h - 24.0))
}

pub fn todo_draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(40.0);
    ui.icon_button(head.cut_left(32.0).center(30.0, 30.0), g::LEFT, tr("Back"), Act::Open(What::Home));
    head.cut_left(8.0);
    ui.text(tr("To do"), head, 17.0, 600, c.text);
    a.cut_top(10.0);
    ui.field(a.cut_bottom(38.0), Field::Todo, tr("Add a to-do"), Some(g::ADD), 13.0);
    a.cut_bottom(8.0);
    if st.todos.is_empty() {
        ui.empty(a, g::TODO, tr("All done"), tr("Write down what you must not forget"));
    } else {
        ui.out.body = Some((a, st.todos.len() as f32 * 38.0));
    }
}

pub fn todo_body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for (i, t) in st.todos.iter().enumerate() {
        let mut r = a.cut_top(38.0);
        let hit = rect(r.x, r.y + 1.0, r.w, 36.0);
        let s = ui.spot(hit, &t.text, 10.0, Act::TodoDone(i));
        s.role = Role::Toggle(t.done);
        r.cut_left(8.0);
        let b = r.cut_left(20.0).center(18.0, 18.0);
        if t.done {
            ui.p.fill(b, 6.0, c.good);
            ui.p.icon(g::CHECK, b, 11.0, c.solid);
        } else {
            ui.p.stroke(b, 6.0, 1.6, c.good.alpha(0.7));
        }
        r.cut_left(10.0);
        ui.icon_button(r.cut_right(30.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::TodoDelete(i));
        ui.text(&t.text, r, 13.0, 400, if t.done { c.faint } else { c.text });
    }
}

pub fn reminders_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let rows = st.own.len().clamp(1, 5) as f32;
    (W, (PAD * 2.0 + 44.0 + 36.0 + 16.0 + rows * 44.0 + 48.0).min(ctx.h - 24.0))
}

pub fn reminders_draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(40.0);
    ui.icon_button(head.cut_left(32.0).center(30.0, 30.0), g::LEFT, tr("Back"), Act::Open(What::Home));
    head.cut_left(8.0);
    ui.text("Reminders", head, 17.0, 600, c.text);
    a.cut_top(8.0);

    // Quick-time preset chips
    let chips = a.cut_top(30.0).columns(4, 6.0);
    let today = st.today();
    let presets = [
        ("In 15m", st.now + 15 * 60),
        ("In 1h", st.now + 60 * 60),
        ("20:00", today.at(20 * 60)),
        ("9:00 Tom.", today.add(1).at(9 * 60)),
    ];
    for (r, (label, ts)) in chips.into_iter().zip(presets) {
        ui.button(r, None, label, Kind::Normal, Act::AddReminder(format!("Reminder ({label})"), ts));
    }
    a.cut_top(10.0);
    ui.field(a.cut_bottom(38.0), Field::Reminder, "Add reminder: Call Alex 17:30", Some(g::ADD), 13.0);
    a.cut_bottom(8.0);
    if st.own.is_empty() {
        ui.empty(a, g::BELL, "No reminders", "Pick a quick time or type e.g. Call 17:30");
    } else {
        ui.out.body = Some((a, st.own.len() as f32 * 44.0));
    }
}

pub fn reminders_body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for (idx, e) in st.own.iter().enumerate() {
        let mut r = a.cut_top(44.0).inset(0.0, 2.0);
        ui.p.fill(r, 11.0, c.card);
        ui.p.circle(r.x + 14.0, r.cy(), 4.5, c.warn);
        r.cut_left(26.0);
        ui.icon_button(r.cut_right(30.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::EventDelete(idx));
        let when = clock(minutes(e.start), st.h24());
        let w_when = ui.p.measure(&when, 12.0, 600) + 14.0;
        let badge = r.cut_right(w_when).inset(2.0, 6.0);
        ui.p.fill(badge, 8.0, c.warn.alpha(0.18));
        ui.center(&when, badge, 11.5, 600, c.warn);
        ui.text(&e.title, r, 13.0, 500, c.text);
    }
}

fn month_weeks(st: &State) -> usize {
    let first = smooth_core::date::Date::new(st.day.y, st.day.m, 1);
    let start = first.week_start(st.cfg.general.week_starts_monday);
    ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7)
}

fn world_clock_height(st: &State) -> f32 {
    let n = st.cfg.home.world_clocks.len().max(1);
    let rows = n.div_ceil(3).min(2) as f32;
    let add_h = if st.world_clock_add { 98.0 } else { 0.0 };
    46.0 + rows * 102.0 + add_h
}

pub fn clock_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let h = &st.cfg.home;
    let mut y = PAD + 48.0 + 10.0;
    if !st.downloads.is_empty() {
        y += 78.0 + (st.downloads.len().saturating_sub(1).min(2) as f32) * 52.0 + 10.0;
    } else if st.last_download.is_some() {
        y += 38.0 + 10.0;
    }
    if h.timer {
        y += 52.0 + 12.0;
    }
    let wc_h = world_clock_height(st);
    let w = if h.calendar {
        let cal_h = 34.0 + 22.0 + month_weeks(st) as f32 * 38.0 + 10.0 + 40.0;
        let pending_n = st.todos.iter().filter(|t| !t.done).count().max(1);
        let todo_h = 32.0 + pending_n.min(6) as f32 * 24.0;
        let agenda_h = st.agenda(st.day).len().max(1).min(4) as f32 * 44.0 + if st.agenda(st.day).is_empty() { 34.0 } else { 0.0 };
        let right_h = 46.0 + agenda_h + todo_h + 44.0;
        y += cal_h.max(right_h) + 10.0 + wc_h + PAD;
        W_CLOCK
    } else {
        y += wc_h + PAD;
        W
    };
    (w, y.min(ctx.h - 24.0))
}

pub fn clock_draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let h = &st.cfg.home;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(48.0);
    a.cut_top(10.0);
    let time = super::bar::clock_text(st);
    let like = if st.h24() { "88:88:88" } else { "12:88:88 PM" };
    let w = ui.p.measure(&time, 28.0, 600).max(ui.p.measure(like, 28.0, 600)) + 8.0;
    ui.right(&time, head.cut_right(w), 28.0, 600, c.text);
    head.cut_right(10.0);
    ui.text(&capital(&long_date(st.today())), rect(head.x, head.y + 8.0, head.w, 24.0), 17.0, 600, c.text);

    if !st.downloads.is_empty() {
        for (idx, d) in st.downloads.iter().take(3).enumerate() {
            let frac = d.fraction();
            let spd = if d.speed > 0.0 { format!("{}/s", bytes(d.speed as u64)) } else { String::new() };
            if idx == 0 {
                let card = a.cut_top(72.0);
                ui.p.fill(card, 14.0, c.card);
                if frac > 0.0 {
                    ui.p.fill(rect(card.x, card.y, card.w * frac, card.h), 14.0, c.accent.alpha(0.16));
                }
                if let Some(p) = &d.path {
                    ui.spot(card, &d.name, 14.0, Act::Reveal(p.clone()));
                }
                let ring_r = rect(card.x + 14.0, card.cy() - 20.0, 40.0, 40.0);
                ui.p.ring(ring_r.cx(), ring_r.cy(), 17.5, 3.0, frac, c.accent, c.track);
                ui.p.icon(g::DOWNLOAD, ring_r, 15.0, c.accent);

                let mut info = rect(ring_r.right() + 12.0, card.y + 10.0, card.right() - ring_r.right() - 22.0, card.h - 20.0);
                ui.text(&d.name, info.cut_top(19.0), 13.5, 600, c.text);
                let sub = if d.total > 0 {
                    format!("{} · {} of {}", d.app, bytes(d.received), bytes(d.total))
                } else {
                    format!("{} · {}", d.app, bytes(d.received))
                };
                ui.text(&sub, info.cut_top(17.0), 12.0, 400, c.dim);
                if !spd.is_empty() {
                    ui.text(&spd, info.cut_top(16.0), 12.0, 600, c.accent);
                }
                a.cut_top(6.0);
            } else {
                let row = a.cut_top(46.0);
                ui.p.fill(row, 12.0, c.card.alpha(0.6));
                if let Some(p) = &d.path {
                    ui.spot(row, &d.name, 12.0, Act::Reveal(p.clone()));
                }
                let ring_r = rect(row.x + 12.0, row.cy() - 11.0, 22.0, 22.0);
                ui.p.ring(ring_r.cx(), ring_r.cy(), 9.5, 2.4, frac, c.accent, c.track);
                let pct = if d.total > 0 { format!("{}%", (frac * 100.0).round() as u32) } else { String::new() };
                let pct_w = if pct.is_empty() { 0.0 } else { ui.p.measure(&pct, 12.0, 600) + 14.0 };
                if !pct.is_empty() {
                    ui.right(&pct, rect(row.right() - pct_w - 8.0, row.y, pct_w, row.h), 12.0, 600, c.accent);
                }
                let mut info = rect(ring_r.right() + 10.0, row.y + 6.0, row.right() - ring_r.right() - pct_w - 20.0, row.h - 12.0);
                ui.text(&d.name, info.cut_top(17.0), 12.5, 600, c.text);
                let sub = if spd.is_empty() { d.app.clone() } else { format!("{} · {}", d.app, spd) };
                ui.text(&sub, info.cut_top(15.0), 11.5, 400, c.dim);
                a.cut_top(6.0);
            }
        }
        a.cut_top(4.0);
    } else if let Some(d) = &st.last_download {
        let mut row = a.cut_top(38.0);
        ui.p.fill(row, 11.0, c.card);
        if let Some(p) = &d.path {
            ui.spot(row, &d.name, 11.0, Act::Reveal(p.clone()));
            let open_r = row.cut_right(96.0).inset(4.0, 5.0);
            ui.button(open_r, None, "Open folder", Kind::Normal, Act::Reveal(p.clone()));
        }
        ui.p.icon(g::DOWNLOAD, row.cut_left(30.0), 13.0, c.good);
        ui.text(&format!("Last: {}", d.name), row.inset(4.0, 0.0), 12.0, 500, c.dim);
        a.cut_top(10.0);
    }

    if h.timer {
        timer(ui, a.cut_top(52.0));
        a.cut_top(12.0);
    }
    let wc_h = world_clock_height(st);
    if h.calendar {
        let world_r = a.cut_bottom(wc_h);
        a.cut_bottom(10.0);
        calendar(ui, a);
        world_clock(ui, world_r);
    } else {
        world_clock(ui, a.cut_top(wc_h));
    }
}

fn world_clock(ui: &mut Ui, area: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(area, 18.0, c.card);
    let mut inner = area.inset(14.0, 10.0);
    let mut hdr = inner.cut_top(24.0);
    ui.p.icon(g::CLOCK, hdr.cut_left(20.0), 14.0, c.text);
    hdr.cut_left(4.0);
    ui.icon_button(hdr.cut_right(24.0).center(22.0, 22.0), if st.world_clock_add { g::CLOSE } else { g::ADD }, "Add clock", Act::WorldClockToggleAdd);
    ui.text("World clock", hdr, 13.5, 600, c.text);
    inner.cut_top(6.0);

    if st.world_clock_add {
        let mut add_box = inner.cut_top(92.0);
        ui.field(add_box.cut_top(34.0), Field::WorldClock, "City +5:30 (press Enter)", Some(g::CLOCK), 12.0);
        add_box.cut_top(6.0);
        let presets = [
            ("New York", -300),
            ("London", 0),
            ("Paris", 60),
            ("Dubai", 240),
            ("Mumbai", 330),
            ("Singapore", 480),
            ("Tokyo", 540),
            ("Sydney", 600),
        ];
        let row1 = add_box.cut_top(24.0);
        let row2 = add_box.cut_top(24.0);
        for (r, chunk) in [(row1, &presets[0..4]), (row2, &presets[4..8])] {
            let cols = r.columns(4, 4.0);
            for (cr, &(city, mins)) in cols.into_iter().zip(chunk) {
                ui.button(cr, None, city, Kind::Normal, Act::WorldClockAdd(city.into(), mins));
            }
        }
        inner.cut_top(6.0);
    }

    let utc = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let clocks = &st.cfg.home.world_clocks;
    if clocks.is_empty() {
        ui.empty(inner, g::CLOCK, "No clocks", "Tap + to add a city");
        return;
    }
    for (row_idx, chunk) in clocks.chunks(3).take(2).enumerate() {
        let row_r = if row_idx == 0 && clocks.len() > 3 {
            let r = inner.cut_top(100.0);
            inner.cut_top(4.0);
            r
        } else {
            inner.cut_top(100.0)
        };
        let cols = row_r.columns(3, 10.0);
        for (j, (col, (name, offset_mins))) in cols.into_iter().zip(chunk.iter()).enumerate() {
            let idx = row_idx * 3 + j;
            let local = utc + (*offset_mins as i64) * 60;
            let secs_in_day = local.rem_euclid(86400);
            let hour24 = (secs_in_day / 3600) as f32;
            let min = ((secs_in_day % 3600) / 60) as f32;
            let wkd = smooth_core::date::Date::of(local).weekday();
            let wkd_s = weekday_short(wkd);
            let day_clock = (6.0..18.0).contains(&hour24);

            let dial_r = col.x + col.w * 0.5;
            let dial_cy = col.y + 29.0;
            let radius = 26.0;
            let (face_col, rim_col, tick_col, hand_col) = if day_clock {
                (smooth_core::color::rgb(0x282c37), c.text.alpha(0.14), c.text.alpha(0.55), c.text)
            } else {
                (smooth_core::color::rgb(0x181a20), c.track, c.text.alpha(0.4), c.text.alpha(0.9))
            };
            ui.p.circle(dial_r, dial_cy, radius, face_col);
            ui.p.stroke(rect(dial_r - radius, dial_cy - radius, radius * 2.0, radius * 2.0), radius, 1.0, rim_col);
            for t in 0..12 {
                let ang = (t as f32) * std::f32::consts::TAU / 12.0;
                let (s, cs) = ang.sin_cos();
                let r0 = radius - if t % 3 == 0 { 5.0 } else { 3.2 };
                let r1 = radius - 1.5;
                ui.p.line(dial_r + r0 * s, dial_cy - r0 * cs, dial_r + r1 * s, dial_cy - r1 * cs, if t % 3 == 0 { 1.3 } else { 0.9 }, tick_col);
            }
            let sec = (secs_in_day % 60) as f32;
            let h_ang = ((hour24 % 12.0) + min / 60.0) * std::f32::consts::TAU / 12.0;
            let m_ang = min * std::f32::consts::TAU / 60.0;
            let s_ang = sec * std::f32::consts::TAU / 60.0;
            let (hs, hc) = h_ang.sin_cos();
            let (ms, mc) = m_ang.sin_cos();
            let (ss, sc) = s_ang.sin_cos();
            ui.p.line(dial_r, dial_cy, dial_r + radius * 0.50 * hs, dial_cy - radius * 0.50 * hc, 2.1, hand_col);
            ui.p.line(dial_r, dial_cy, dial_r + radius * 0.74 * ms, dial_cy - radius * 0.74 * mc, 1.4, hand_col);
            ui.p.line(dial_r, dial_cy, dial_r + radius * 0.80 * ss, dial_cy - radius * 0.80 * sc, 0.9, c.accent);
            ui.p.circle(dial_r, dial_cy, 2.0, c.accent);

            if clocks.len() > 1 {
                ui.icon_button(rect(dial_r + radius - 6.0, dial_cy - radius - 4.0, 16.0, 16.0), g::CLOSE, "Remove", Act::WorldClockRemove(idx));
            }
            ui.center(name, rect(col.x, dial_cy + radius + 5.0, col.w, 17.0), 12.5, 600, c.text);
            let hhmm = format!("{}, {}", clock(minutes(local), st.h24()), wkd_s);
            ui.center(&hhmm, rect(col.x, dial_cy + radius + 22.0, col.w, 15.0), 11.0, 400, c.dim);
        }
    }
}

pub fn notifications_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let rows = st.notes.len().clamp(1, 5) as f32;
    (W, (PAD * 2.0 + 44.0 + 12.0 + rows * 62.0 + 16.0).min(ctx.h - 24.0))
}

pub fn notifications_draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(40.0);
    ui.icon_button(head.cut_left(32.0).center(30.0, 30.0), g::LEFT, tr("Back"), Act::Open(What::Home));
    head.cut_left(8.0);
    if !st.notes.is_empty() {
        ui.button(head.cut_right(130.0).inset(0.0, 4.0), None, tr("Clear everything"), Kind::Quiet, Act::NotesClear);
    }
    ui.text(tr("Notifications"), head, 17.0, 600, c.text);
    a.cut_top(10.0);
    if st.notes.is_empty() {
        if st.notes_denied {
            ui.empty(rect(a.x, a.y, a.w, a.h - 44.0), g::BELL, tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"));
            let b = rect(a.cx() - 80.0, a.bottom() - 44.0, 160.0, 32.0);
            ui.button(b, None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-notifications".into()));
        } else {
            ui.empty(a, g::BELL, tr("No notifications"), tr("Enjoy the quiet"));
        }
    } else {
        ui.out.body = Some((a, st.notes.len() as f32 * 62.0));
    }
}

pub fn notifications_body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for n in &st.notes {
        let mut r = a.cut_top(62.0);
        let hit = rect(r.x, r.y + 1.0, r.w, 60.0);
        ui.spot(hit, &format!("{}: {}. {}", n.app, n.title, n.body), 12.0, Act::NoteOpen(n.id));
        r.cut_left(8.0);
        ui.sender(n, r.cut_left(34.0).center(32.0, 32.0));
        r.cut_left(10.0);
        ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
        ui.right(&ago(st, n.at), rect(r.right() - 60.0, r.y + 8.0, 56.0, 16.0), 11.5, 400, c.faint);
        ui.text(&n.title, rect(r.x, r.y + 6.0, r.w - 64.0, 20.0), 13.0, 600, c.text);
        let body = if n.body.is_empty() { n.app.clone() } else { n.body.replace('\n', " ") };
        ui.p.text(&body, rect(r.x, r.y + 25.0, r.w, 32.0), smooth_compose::TextStyle { size: 12.0, weight: 400, align: Align::Left, color: c.dim, wrap: true });
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let h = &st.cfg.home;
    if h.media && st.track.is_some() {
        if let Some(blur) = &st.cover_blur {
            let full = ui.p.area();
            ui.p.image(blur, full, 0.0, if c.dark { 0.85 } else { 0.55 });
            ui.p.fill_gradient(
                full,
                0.0,
                &[(0.0, c.solid.alpha(0.18)), (0.55, c.solid.alpha(0.55)), (1.0, c.solid.alpha(0.92))],
                false,
            );
        }
    }
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(50.0);
    a.cut_top(12.0);
    let set = head.cut_right(36.0);
    ui.icon_button(set.center(34.0, 34.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    head.cut_right(4.0);
    let bell = head.cut_right(36.0);
    let bell_r = bell.center(34.0, 34.0);
    ui.icon_button(bell_r, g::BELL, tr("Notifications"), Act::Open(What::Notifications));
    if st.unread() > 0 {
        ui.p.circle(bell_r.right() - 7.0, bell_r.y + 7.0, 3.5, c.accent);
    }
    head.cut_right(4.0);
    let note_btn = head.cut_right(36.0).center(34.0, 34.0);
    ui.icon_button(note_btn, g::EDIT, "Notes", Act::Open(What::Notes));
    if let Some(r) = st.update.newer() {
        let b = head.cut_right(36.0).center(30.0, 30.0);
        ui.p.fill(b, 15.0, c.accent.alpha(0.18));
        ui.p.icon(g::DOWNLOAD, b, 14.0, c.accent);
        ui.spot(b, &tr("Update to {}").replace("{}", &r.version.to_string()), 15.0, Act::Open(What::Update));
        head.cut_right(8.0);
    }
    ui.text(&greeting(st), rect(head.x, head.y + 10.0, head.w, 26.0), 19.0, 600, c.text);

    use smooth_core::config::HomeLayout;
    let show_media = h.media && st.track.is_some();
    let show_stats = h.stats;
    match h.layout {
        HomeLayout::Classic => {
            if show_media {
                media(ui, a.cut_top(89.0));
                a.cut_top(10.0);
            }
            if show_stats {
                let stats_r = a.cut_bottom(94.0);
                a.cut_bottom(10.0);
                draw_stats_row(ui, stats_r);
            }
            draw_lists(ui, a, false);
        }
        HomeLayout::Dashboard => {
            if show_stats {
                draw_stats_panel(ui, a.cut_top(184.0));
                a.cut_top(10.0);
            }
            if show_media {
                media(ui, a.cut_top(89.0));
                a.cut_top(10.0);
            }
            draw_lists(ui, a, false);
        }
        HomeLayout::Split => {
            let [mut left, mut right] = a.columns(2, 10.0)[..] else { return };
            if show_media {
                media(ui, left.cut_top(89.0));
                left.cut_top(10.0);
            }
            if show_stats {
                let mem_gpu = left.cut_bottom(94.0);
                left.cut_bottom(10.0);
                draw_cpu_card(ui, left, true);
                let [m_r, g_r] = mem_gpu.columns(2, 8.0)[..] else { return };
                draw_mem_card(ui, m_r);
                draw_gpu_card(ui, g_r);

                let bin_r = right.cut_bottom(94.0);
                right.cut_bottom(10.0);
                draw_bin_card(ui, bin_r, false);
            }
            draw_lists(ui, right, true);
        }
        HomeLayout::Compact => {
            if show_media {
                media(ui, a.cut_top(89.0));
                a.cut_top(10.0);
            }
            if show_stats {
                draw_stats_row(ui, a.cut_top(76.0));
                a.cut_top(10.0);
            }
            draw_lists(ui, a, false);
        }
        HomeLayout::Focus => {
            if show_stats {
                let stats_r = a.cut_bottom(94.0);
                a.cut_bottom(10.0);
                draw_stats_row(ui, stats_r);
            }
            if show_media {
                let m_r = a.cut_bottom(89.0);
                a.cut_bottom(10.0);
                media(ui, m_r);
            }
            draw_lists(ui, a, false);
        }
        HomeLayout::Cards => {
            if show_media {
                media(ui, a.cut_top(89.0));
                a.cut_top(10.0);
            }
            if show_stats {
                draw_stats_panel(ui, a.cut_top(184.0));
                a.cut_top(10.0);
            }
            draw_lists(ui, a, false);
        }
    }
}

fn draw_stats_panel(ui: &mut Ui, area: Rect) {
    let [cpu_r, mut right] = area.columns(2, 10.0)[..] else { return };
    draw_cpu_card(ui, cpu_r, true);
    let top_r = right.cut_top((right.h - 10.0) * 0.5);
    right.cut_top(10.0);
    let [mem_r, gpu_r] = top_r.columns(2, 10.0)[..] else { return };
    draw_mem_card(ui, mem_r);
    draw_gpu_card(ui, gpu_r);
    draw_bin_card(ui, right, false);
}

fn draw_stats_row(ui: &mut Ui, area: Rect) {
    let [c0, c1, c2, c3] = area.columns(4, 8.0)[..] else { return };
    draw_cpu_card(ui, c0, false);
    draw_mem_card(ui, c1);
    draw_gpu_card(ui, c2);
    draw_bin_card(ui, c3, true);
}

fn draw_cpu_card(ui: &mut Ui, r: Rect, detailed: bool) {
    use smooth_core::color::rgb;
    use smooth_core::config::Island;
    use smooth_core::i18n::percent;
    let (st, c) = (ui.st, ui.c);
    let s = &st.stats;
    let col = rgb(0x60a5fa);
    ui.p.fill(r, 16.0, c.card);
    ui.spot(r, tr("Processor"), 16.0, Act::Open(What::Widget(Island::Cpu)));
    let mut inner = r.inset(12.0, 10.0);

    let mut hdr = inner.cut_top(18.0);
    ui.p.icon(g::CPU, hdr.cut_left(16.0), 13.0, col);
    hdr.cut_left(5.0);
    if detailed && s.cpu_cores > 0 {
        ui.right(&format!("{} cores", s.cpu_cores), hdr, 11.0, 500, c.dim);
    }
    ui.text("CPU", hdr, 12.5, 600, c.dim);

    let mut big = inner.cut_top(if detailed { 30.0 } else { 24.0 });
    let pct = percent(s.cpu * 100.0);
    ui.text(&pct, big, if detailed { 22.0 } else { 17.0 }, 700, c.text);
    if detailed {
        if let Some(top) = st.top.first() {
            let name = top.exe.trim_end_matches(".exe");
            let tag = format!("Top: {name} {}", percent(top.cpu * 100.0));
            let tw = (ui.p.measure(&tag, 10.5, 500) + 14.0).min(big.w * 0.62);
            let pill = big.cut_right(tw).center(tw, 20.0);
            ui.p.fill(pill, 10.0, c.track);
            ui.center(&tag, pill.inset(5.0, 0.0), 10.5, 500, c.dim);
        }
    }

    if detailed {
        inner.cut_top(4.0);
        let hist: Vec<f32> = st.cpu.iter().copied().collect();
        let chart_r = inner.cut_top(34.0);
        if hist.len() >= 2 {
            ui.p.chart(chart_r, &hist, 1.8, col, true);
        }
        inner.cut_top(6.0);
        let mem_frac = (s.mem_used as f32 / s.mem_total.max(1) as f32).clamp(0.0, 1.0);
        let mem_row = inner.cut_top(14.0);
        ui.text(tr("Memory"), mem_row, 10.5, 500, c.dim);
        ui.right(&format!("{} of {}", bytes(s.mem_used), bytes(s.mem_total)), mem_row, 10.5, 600, c.text);
        let mb = inner.cut_top(4.0);
        ui.p.fill(mb, 2.0, c.track);
        ui.p.fill(rect(mb.x, mb.y, (mb.w * mem_frac).max(4.0), mb.h), 2.0, col);
        inner.cut_top(6.0);

        let gpu_frac = if s.gpu_vram_total > 0 { (s.gpu_vram_used as f32 / s.gpu_vram_total as f32).clamp(0.0, 1.0) } else { 0.0 };
        let gpu_row = inner.cut_top(14.0);
        ui.text("GPU", gpu_row, 10.5, 500, c.dim);
        ui.right(&percent(gpu_frac * 100.0), gpu_row, 10.5, 600, c.text);
        let gb = inner.cut_top(4.0);
        ui.p.fill(gb, 2.0, c.track);
        ui.p.fill(rect(gb.x, gb.y, (gb.w * gpu_frac).max(4.0), gb.h), 2.0, col);
    } else {
        let hist: Vec<f32> = st.cpu.iter().copied().collect();
        if hist.len() >= 2 {
            ui.p.chart(inner, &hist, 1.6, col, true);
        }
    }
}

fn draw_mem_card(ui: &mut Ui, r: Rect) {
    use smooth_core::color::rgb;
    use smooth_core::config::Island;
    use smooth_core::i18n::percent;
    let (st, c) = (ui.st, ui.c);
    let s = &st.stats;
    let col = rgb(0x818cf8);
    let frac = (s.mem_used as f32 / s.mem_total.max(1) as f32).clamp(0.0, 1.0);
    ui.p.fill(r, 16.0, c.card);
    ui.spot(r, tr("Memory"), 16.0, Act::Open(What::Widget(Island::Memory)));
    let mut inner = r.inset(11.0, 8.0);
    let mut hdr = inner.cut_top(18.0);
    ui.p.icon(g::MEMORY, hdr.cut_left(16.0), 12.5, col);
    hdr.cut_left(4.0);
    ui.text(tr("Memory"), hdr, 11.5, 600, c.dim);
    let val = if s.mem_total > 0 { bytes(s.mem_used) } else { "--".into() };
    ui.text(&val, inner.cut_top(24.0), 16.5, 700, c.text);
    let sub = if s.mem_total > 0 { format!("{} of {} in use", percent(frac * 100.0), bytes(s.mem_total)) } else { String::new() };
    ui.text(&sub, inner.cut_bottom(14.0), 10.0, 400, c.dim);
    inner.cut_bottom(4.0);
    let bar = inner.cut_bottom(4.0);
    ui.p.fill(bar, 2.0, c.track);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * frac).max(4.0), bar.h), 2.0, col);
}

fn draw_gpu_card(ui: &mut Ui, r: Rect) {
    use smooth_core::color::rgb;
    use smooth_core::config::Island;
    use smooth_core::i18n::percent;
    let (st, c) = (ui.st, ui.c);
    let s = &st.stats;
    let col = rgb(0x38bdf8);
    let frac = if s.gpu_vram_total > 0 { (s.gpu_vram_used as f32 / s.gpu_vram_total as f32).clamp(0.0, 1.0) } else { 0.0 };
    ui.p.fill(r, 16.0, c.card);
    ui.spot(r, "GPU", 16.0, Act::Open(What::Widget(Island::Disk)));
    let mut inner = r.inset(11.0, 8.0);
    let mut hdr = inner.cut_top(18.0);
    ui.p.icon(g::SCREEN, hdr.cut_left(16.0), 12.5, col);
    hdr.cut_left(4.0);
    ui.text("GPU", hdr, 11.5, 600, c.dim);
    let val = if s.gpu_vram_total > 0 { percent(frac * 100.0) } else { "--".into() };
    ui.text(&val, inner.cut_top(24.0), 16.5, 700, c.text);
    let sub = if s.gpu_vram_total > 0 { format!("VRAM {} / {}", bytes(s.gpu_vram_used), bytes(s.gpu_vram_total)) } else { "No GPU VRAM".into() };
    ui.text(&sub, inner.cut_bottom(14.0), 10.0, 400, c.dim);
    inner.cut_bottom(4.0);
    let bar = inner.cut_bottom(4.0);
    ui.p.fill(bar, 2.0, c.track);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * frac).max(4.0), bar.h), 2.0, col);
}

fn draw_bin_card(ui: &mut Ui, r: Rect, compact: bool) {
    use smooth_core::color::rgb;
    let (st, c) = (ui.st, ui.c);
    let s = &st.stats;
    let col = rgb(0xfbbf24);
    ui.p.fill(r, 16.0, c.card);
    let mut inner = r.inset(11.0, 8.0);
    let mut hdr = inner.cut_top(18.0);
    ui.p.icon(g::DELETE, hdr.cut_left(16.0), 12.5, col);
    hdr.cut_left(4.0);
    ui.text("Recycle Bin", hdr, 11.5, 600, c.dim);

    if compact {
        let val = bytes(s.bin_bytes);
        ui.text(&val, inner.cut_top(22.0), 15.5, 700, c.text);
        let btn_r = inner.cut_bottom(22.0);
        let [open_r, empty_r] = btn_r.columns(2, 4.0)[..] else { return };
        ui.button(open_r, None, "Open", Kind::Normal, Act::OpenRecycleBin);
        ui.button(empty_r, None, "Empty", Kind::Quiet, Act::EmptyRecycleBin);
    } else {
        let mut mid = inner.cut_top(26.0);
        let val = bytes(s.bin_bytes);
        let vw = ui.p.measure(&val, 17.5, 700) + 6.0;
        ui.text(&val, mid.cut_left(vw), 17.5, 700, c.text);
        ui.text(&format!("{} items", s.bin_items), rect(mid.x, mid.y + 4.0, mid.w, mid.h - 4.0), 11.0, 400, c.dim);
        let btns = inner.cut_bottom(26.0);
        let [open_r, empty_r] = btns.columns(2, 8.0)[..] else { return };
        ui.button(open_r, None, "Open", Kind::Normal, Act::OpenRecycleBin);
        ui.button(empty_r, Some(g::DELETE), "Empty bin", Kind::Normal, Act::EmptyRecycleBin);
    }
}

fn draw_lists(ui: &mut Ui, area: Rect, stacked: bool) {
    let (st, c) = (ui.st, ui.c);
    let (todo_card, rem_card) = if stacked {
        let mut a = area;
        let t = a.cut_top((a.h - 10.0) * 0.5);
        a.cut_top(10.0);
        (t, a)
    } else {
        let [t, r] = area.columns(2, 10.0)[..] else { return };
        (t, r)
    };
    {
        ui.p.fill(todo_card, 16.0, c.card);
        let mut inner = todo_card.inset(12.0, 10.0);
        let mut hdr = inner.cut_top(26.0);
        ui.p.icon(g::TODO, hdr.cut_left(22.0), 15.0, c.accent);
        // Segmented [ Today | All ] filter pill on the right.
        let seg = hdr.cut_right(94.0).center(94.0, 24.0);
        ui.p.fill(seg, 12.0, c.track);
        let [today_r, all_r] = seg.inset(2.0, 2.0).columns(2, 2.0)[..] else { return };
        if st.todo_today {
            ui.p.fill(today_r, 10.0, c.accent);
        } else {
            ui.p.fill(all_r, 10.0, c.accent);
        }
        ui.center("Today", today_r, 11.5, 600, if st.todo_today { c.on_accent } else { c.dim });
        ui.spot(today_r, "Today", 10.0, Act::TodoFilter(true)).role = Role::Radio(st.todo_today);
        ui.center("All", all_r, 11.5, 600, if !st.todo_today { c.on_accent } else { c.dim });
        ui.spot(all_r, "All", 10.0, Act::TodoFilter(false)).role = Role::Radio(!st.todo_today);
        ui.text("To-dos", hdr.inset(4.0, 0.0), 13.5, 600, c.text);

        let today = st.today();
        let shown: Vec<(usize, &smooth_core::store::Todo)> = st
            .todos
            .iter()
            .enumerate()
            .filter(|(_, t)| !st.todo_today || t.day == today)
            .collect();
        let total_n = shown.len();
        let done_n = shown.iter().filter(|(_, t)| t.done).count();
        let left_n = total_n.saturating_sub(done_n);

        inner.cut_top(4.0);
        let prog_txt = inner.cut_top(16.0);
        ui.text(&format!("{done_n} of {total_n} done"), prog_txt, 11.0, 500, c.dim);
        ui.right(&format!("{left_n} left"), prog_txt, 11.0, 600, c.text);
        inner.cut_top(3.0);
        let pbar = inner.cut_top(4.0);
        ui.p.fill(pbar, 2.0, c.track);
        if total_n > 0 && done_n > 0 {
            let frac = (done_n as f32 / total_n as f32).clamp(0.0, 1.0);
            ui.p.fill(rect(pbar.x, pbar.y, (pbar.w * frac).max(4.0), pbar.h), 2.0, c.accent);
        }
        inner.cut_top(6.0);

        ui.field(inner.cut_bottom(34.0), Field::Todo, tr("Add a to-do"), Some(g::ADD), 12.0);
        inner.cut_bottom(4.0);
        if shown.is_empty() {
            ui.empty(inner, g::TODO, tr("All done"), tr("Write down what you must not forget"));
        } else {
            for (i, t) in shown.into_iter().take(4) {
                let mut r = inner.cut_top(30.0);
                let hit = rect(r.x, r.y + 1.0, r.w, 28.0);
                ui.spot(hit, &t.text, 9.0, Act::TodoDone(i)).role = Role::Toggle(t.done);
                let b = r.cut_left(18.0).center(16.0, 16.0);
                if t.done {
                    ui.p.fill(b, 4.5, c.accent);
                    ui.p.icon(g::CHECK, b, 10.0, c.on_accent);
                } else {
                    ui.p.stroke(b, 4.5, 1.5, c.dim);
                }
                r.cut_left(6.0);
                ui.icon_button(r.cut_right(22.0).center(20.0, 20.0), g::CLOSE, tr("Delete"), Act::TodoDelete(i));
                // Due-day badge pill on the right.
                let is_today = t.day == today;
                let badge_txt = if is_today { "Today".to_string() } else { weekday_short(t.day.weekday()).to_string() };
                let bw = ui.p.measure(&badge_txt, 10.5, 600) + 22.0;
                let badge = r.cut_right(bw).center(bw, 20.0);
                ui.p.fill(badge, 10.0, if is_today { c.accent.alpha(0.20) } else { c.track });
                let bcol = if is_today { c.accent } else { c.dim };
                ui.p.icon(g::CALENDAR, rect(badge.x + 6.0, badge.y, 11.0, badge.h), 10.0, bcol);
                ui.text(&badge_txt, rect(badge.x + 19.0, badge.y, badge.w - 22.0, badge.h), 10.5, 600, bcol);
                r.cut_right(4.0);
                let col = if t.done { c.faint } else { c.text };
                ui.text(&t.text, r, 12.5, 400, col);
                if t.done {
                    let tw = ui.p.measure(&t.text, 12.5, 400).min(r.w);
                    ui.p.line(r.x, r.cy(), r.x + tw, r.cy(), 1.2, c.faint);
                }
            }
        }
    }
    {
        ui.p.fill(rem_card, 16.0, c.accent.alpha(0.12));
        let mut inner = rem_card.inset(12.0, 10.0);
        let mut hdr = inner.cut_top(24.0);
        ui.p.icon(g::STASH, hdr.cut_left(22.0), 15.0, c.accent);
        ui.icon_button(hdr.cut_right(24.0).center(22.0, 22.0), g::RIGHT, tr("Show everything"), Act::Open(What::Clips));
        ui.right(&st.stash.items.len().to_string(), hdr.cut_right(24.0), 12.5, 600, c.accent);
        ui.text(tr("Stash"), hdr.inset(4.0, 0.0), 13.5, 600, c.text);
        inner.cut_top(4.0);
        if !st.stash.items.is_empty() {
            let bar_r = inner.cut_bottom(26.0);
            let [more, clear] = bar_r.columns(2, 6.0)[..] else { return };
            ui.button(more, None, tr("Show everything"), Kind::Quiet, Act::Open(What::Clips));
            ui.button(clear, None, tr("Clear everything"), Kind::Quiet, Act::StashClear);
            inner.cut_bottom(4.0);
        }
        if st.stash.items.is_empty() {
            ui.empty(inner, g::STASH, tr("Nothing here yet"), tr("What you copy waits here for you"));
        } else {
            for i in st.stash.items.iter().take(4) {
                let mut r = inner.cut_top(34.0);
                let title = super::clips::title(i);
                let hit = rect(r.x, r.y + 1.0, r.w, 32.0);
                let s = ui.spot(hit, &format!("{}: {title}", tr("Copy")), 10.0, Act::StashCopy(i.id));
                s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
                s.take = Some(i.id);
                super::clips::tile(ui, i, r.cut_left(24.0).center(22.0, 22.0), 6.0);
                r.cut_left(8.0);
                ui.icon_button(r.cut_right(24.0).center(22.0, 22.0), g::CLOSE, tr("Delete"), Act::StashDelete(i.id));
                ui.text(&title, r, 12.5, 400, c.text);
            }
        }
    }
}

fn player_target(st: &State, source: &str) -> Option<Act> {
    if source.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    if let Some(id) = smooth_core::tasks::media_owner(source, windows) {
        return Some(Act::App(id.to_owned()));
    }
    let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
    let idx = smooth_core::tasks::match_app(source, source, &apps)?;
    Some(Act::Launch(st.apps[idx].id.clone()))
}

fn media(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let tint = music_color(st);
    let open = player_target(st, &t.app);
    let slide = st.media_slide();
    let dx = slide.map_or(0.0, |(dir, e)| (1.0 - e) * 26.0 * dir as f32);

    // Album-colored backdrop + subtle dark contrast scrim + 1px translucent border.
    ui.p.fill_gradient(r, 18.0, &[(0.0, tint.alpha(0.28)), (1.0, tint.alpha(0.08))], true);
    ui.p.fill_gradient(
        r,
        18.0,
        &[
            (0.0, smooth_core::color::Color::BLACK.alpha(0.36)),
            (0.6, smooth_core::color::Color::BLACK.alpha(0.26)),
            (1.0, smooth_core::color::Color::BLACK.alpha(0.34)),
        ],
        true,
    );
    ui.p.stroke(r, 18.0, 1.0, c.text.alpha(0.14));

    let mut a = r.inset(12.0, 12.0);
    let cover = a.cut_left(65.0);
    // Soft depth shadow behind thumbnail.
    ui.p.fill(cover.offset(0.0, 3.0).inset(-2.0, -2.0), 16.0, smooth_core::color::Color::BLACK.alpha(0.26));
    ui.p.fill(cover.offset(0.0, 1.0).inset(-1.0, -1.0), 15.0, smooth_core::color::Color::BLACK.alpha(0.20));
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, 14.0, 1.0),
        None => {
            ui.p.fill(cover, 14.0, c.track);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(36.0, 36.0));
        }
    }
    if let Some(act) = &open {
        let s = ui.spot(cover, tr("Open"), 14.0, act.clone());
        s.detail = t.title.clone();
    }
    a.cut_left(14.0);

    // Right side: transport controls with circular surface fill on Play/Pause + quick Sound/Player controls.
    let controls = a.cut_right(106.0);
    a.cut_right(10.0);
    let [p, k, n] = [0.0, 37.0, 74.0].map(|x| rect(controls.x + x, controls.cy() - 16.0, 32.0, 32.0));
    use smooth_platform::media::Cmd;
    if let Some((dir, e)) = slide {
        let pulse = (1.0 - e) * 0.35;
        let target = if dir < 0 { p } else { n };
        ui.p.fill(target, 10.0, tint.alpha(pulse));
    }
    if t.can_prev {
        ui.icon_button(p, g::PREV, tr("Previous"), Act::Media(Cmd::Prev));
    }
    ui.p.circle(k.cx(), k.cy(), 17.0, c.text.alpha(0.16));
    ui.p.stroke(rect(k.cx() - 17.0, k.cy() - 17.0, 34.0, 34.0), 17.0, 1.0, c.text.alpha(0.18));
    ui.icon_button(k, if t.playing { g::PAUSE } else { g::PLAY }, if t.playing { tr("Pause") } else { tr("Play") }, Act::Media(Cmd::Toggle));
    if t.can_next {
        ui.icon_button(n, g::NEXT, tr("Next"), Act::Media(Cmd::Next));
    }

    // Middle: Title + Artist + animated equalizer + secondary Sound/Source controls.
    let mut top = a.cut_top(40.0);
    let eq_r = top.cut_right(26.0);
    ui.out.wave = Some((eq_r.center(22.0, 16.0), tint));
    top.cut_right(4.0);
    let snd_r = top.cut_right(24.0);
    ui.icon_button(rect(snd_r.x, snd_r.y + 4.0, 24.0, 24.0), if st.sound.muted { g::MUTE } else { g::SPEAKER }, tr("Sound"), Act::Open(What::Quick(Quick::Sound)));
    if t.sources > 1 {
        top.cut_right(2.0);
        let b = top.cut_right(24.0);
        ui.icon_button(rect(b.x, b.y + 4.0, 24.0, 24.0), g::CAST, tr("Another player"), Act::Media(Cmd::Other));
    }
    top.cut_right(4.0);
    let artist = if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist };
    ui.p.clip(top);
    ui.text(&t.title, rect(top.x + dx, top.y, top.w, 20.0), 14.5, 600, c.text);
    ui.text(artist, rect(top.x + dx, top.y + 19.0, top.w, 17.0), 12.5, 400, c.text.alpha(0.78));
    ui.p.unclip();
    if let Some(act) = open {
        let tw = ui.p.measure(&t.title, 14.5, 600).max(ui.p.measure(artist, 12.5, 400));
        let hit = rect(top.x - 4.0, top.y, (tw + 8.0).min(top.w + 4.0), top.h);
        let s = ui.spot(hit, tr("Open"), 8.0, act);
        s.detail = t.title.clone();
    }

    let now = t.now();
    let mut seek = a.cut_bottom(22.0);
    if t.duration > 0.0 {
        let left_t = countdown(now as i64);
        let right_t = countdown(t.duration as i64);
        let tw_min = ui.p.measure("88:88", 11.0, 500) + 6.0;
        let lw = (ui.p.measure(&left_t, 11.0, 500) + 6.0).max(tw_min);
        let rw = (ui.p.measure(&right_t, 11.0, 500) + 6.0).max(tw_min);
        ui.text(&left_t, seek.cut_left(lw), 11.0, 500, c.text.alpha(0.78));
        ui.right(&right_t, seek.cut_right(rw), 11.0, 500, c.text.alpha(0.78));
        let line = seek.inset(4.0, 0.0);
        let bar = rect(line.x, line.cy() - 1.5, line.w, 3.0);
        let v = (now / t.duration).clamp(0.0, 1.0) as f32;
        ui.p.fill(bar, 1.5, c.track);
        ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(3.0), 3.0), 1.5, c.text);
        if t.can_seek {
            ui.p.circle(bar.x + bar.w * v, bar.cy(), 4.5, c.text);
            let s = ui.spot(line, tr("Position"), 0.0, Act::Slide(Slide::Seek));
            s.role = Role::Slider;
            s.glow = None;
            s.value = v;
        }
    } else {
        let line = seek.inset(2.0, 0.0);
        let bar = rect(line.x, line.cy() - 1.5, line.w, 3.0);
        ui.p.fill(bar, 1.5, c.track.alpha(0.55));
    }
}

pub(super) fn transport_keys(
    ui: &mut Ui,
    keys: Rect,
    playing: bool,
    prev: Option<smooth_platform::media::Cmd>,
    toggle: Option<smooth_platform::media::Cmd>,
    next: Option<smooth_platform::media::Cmd>,
) {
    let c = ui.c;
    let m = keys.center(128.0, 32.0);
    let [p, k, n] = [0.0, 48.0, 96.0].map(|x| rect(m.x + x, m.y, 32.0, 32.0));
    if let Some(cmd) = prev {
        ui.icon_button(p, g::PREV, tr("Previous"), Act::Media(cmd));
    }
    if let Some(cmd) = toggle {
        ui.p.circle(k.cx(), k.cy(), 16.0, c.text);
        let ink = if c.dark { smooth_core::color::rgb(0x111114) } else { smooth_core::color::Color::WHITE };
        ui.p.icon(if playing { g::PAUSE } else { g::PLAY }, k, 14.0, ink);
        ui.spot(k, if playing { tr("Pause") } else { tr("Play") }, 16.0, Act::Media(cmd));
    }
    if let Some(cmd) = next {
        ui.icon_button(n, g::NEXT, tr("Next"), Act::Media(cmd));
    }
}

fn timer(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let mut a = r.inset(10.0, 9.0);
    if let Some(t) = &st.timer {
        let left = t.left().as_secs_f32();
        let ring = a.cut_left(34.0);
        ui.p.ring(ring.cx(), ring.cy(), 13.0, 3.2, left / t.total.max(1) as f32, c.accent, c.track);
        a.cut_left(10.0);
        ui.text(&countdown(left.ceil() as i64), a.cut_left(86.0), 20.0, 600, c.text);
        ui.icon_button(a.cut_right(34.0), g::CLOSE, tr("End"), Act::TimerStop);
        a.cut_right(4.0);
        let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
        ui.icon_button(a.cut_right(34.0), gl, l, Act::TimerPause);
        ui.text(if t.focus { tr("Focus: alerts are quiet") } else { tr("Timer") }, a, 12.5, 400, c.dim);
        return;
    }
    let focus = a.cut_right(118.0);
    let m = st.cfg.home.focus_minutes;
    ui.button(focus, Some(g::FOCUS), &format!("{} {m}", tr("Focus")), Kind::Primary, Act::Focus);
    a.cut_right(8.0);
    for n in [15, 5] {
        ui.button(a.cut_right(if n > 9 { 62.0 } else { 55.0 }), None, &format!("{n} {}", tr("min")), Kind::Normal, Act::Timer(n * 60)).label = format!("{} {n} {}", tr("Timer"), tr("min"));
        a.cut_right(6.0);
    }
    ui.spot(a, tr("Set a timer"), 10.0, Act::Field(Field::Timer)).role = Role::Field;
    ui.p.icon(g::TIMER, a.cut_left(20.0), 15.0, c.dim);
    a.cut_left(6.0);
    ui.edit(a, Field::Timer, "Set timer (1h 30m)", 13.0);
}

fn rows(st: &State, t: Tab) -> usize {
    match t {
        Tab::Stash => st.stash.items.len(),
        Tab::Todo => st.todos.len(),
        Tab::Notes => st.user_notes.len(),
    }
}
fn row_height(t: Tab) -> f32 {
    match t {
        Tab::Stash => 46.0,
        Tab::Todo => 36.0,
        Tab::Notes => 62.0,
    }
}
pub fn ago(st: &State, utc: i64) -> String {
    let s = (super::bar::utc(st) - utc).max(0);
    match s {
        0..=59 => tr("now").into(),
        60..=3599 => format!("{} {}", s / 60, tr("min")),
        3600..=86399 => format!("{} {}", s / 3600, tr("h")),
        _ => smooth_core::i18n::plural((s / 86400) as u64, "day", "days"),
    }
}

pub fn body(ui: &mut Ui) {
    todo_body(ui);
}

fn calendar(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let monday = st.cfg.general.week_starts_monday;
    let today = st.today();
    let [mut left, mut right] = a.columns(2, 16.0)[..] else { return };
    ui.p.fill(rect(left.right() + 7.5, left.y + 4.0, 1.0, left.h - 8.0), 0.5, c.track);

    // Left column: full month grid + quick-add bar
    let mut head = left.cut_top(34.0);
    let step = |n: i64| Act::Day(st.day.add_months(n as i32));
    let next_r = head.cut_right(28.0).center(26.0, 26.0);
    ui.p.circle(next_r.cx(), next_r.cy(), 13.0, c.track.alpha(0.55));
    ui.icon_button(next_r, g::RIGHT, tr("Later"), step(1));
    head.cut_right(4.0);
    let prev_r = head.cut_right(28.0).center(26.0, 26.0);
    ui.p.circle(prev_r.cx(), prev_r.cy(), 13.0, c.track.alpha(0.55));
    ui.icon_button(prev_r, g::LEFT, tr("Earlier"), step(-1));
    if st.day.y != today.y || st.day.m != today.m {
        head.cut_right(4.0);
        ui.button(head.cut_right(56.0).inset(0.0, 4.0), None, tr("Today"), Kind::Normal, Act::Day(today));
    }
    let title = smooth_core::i18n::month_year(st.day);
    ui.text(&title, head, 14.5, 600, c.text);

    let first = smooth_core::date::Date::new(st.day.y, st.day.m, 1).week_start(monday);
    let names = left.cut_top(22.0).columns(7, 2.0);
    for (i, r) in names.into_iter().enumerate() {
        ui.center(weekday_short(first.add(i as i64).weekday()).trim_end_matches('.'), r, 11.0, 400, c.faint);
    }
    let m_weeks = month_weeks(st);
    for week in 0..m_weeks {
        for (i, r) in left.cut_top(38.0).inset(0.0, 1.0).columns(7, 2.0).into_iter().enumerate() {
            let d = first.add((week * 7 + i) as i64);
            let on = d == st.day;
            let q = r.center(34.0, 34.0);
            if on {
                ui.p.fill(q, 17.0, c.text);
            } else if d == today {
                ui.p.stroke(q, 17.0, 1.5, c.accent);
            }
            let col = if on {
                c.solid
            } else if d.m != st.day.m {
                c.faint
            } else {
                c.text
            };
            ui.center(&d.d.to_string(), rect(q.x, q.y - 1.0, q.w, q.h - 4.0), 13.0, 600, col);
            let ev_n = st.agenda(d).len().min(3);
            for k in 0..ev_n {
                let dot_c = match k {
                    0 => c.accent,
                    1 => c.good,
                    _ => c.warn,
                };
                ui.p.circle(q.cx() + (k as f32 - (ev_n as f32 - 1.0) / 2.0) * 5.0, q.bottom() - 5.5, 1.6, if on { c.solid } else { dot_c });
            }
            ui.spot(q, &long_date(d), 17.0, Act::Day(d)).role = Role::Radio(on);
        }
    }
    ui.field(left.cut_bottom(38.0), Field::Agenda, "Add event or task...", Some(g::ADD), 12.5);

    // Right column: Today / Agenda header + weather, agenda list, flexible To do card, and aligned Stopwatch bar
    let list = st.agenda(st.day);
    let mut r_hdr = right.cut_top(26.0);
    if let Some(w) = &st.weather {
        let deg = format!("{} {}", super::bar::sky_glyph(w.sky, w.day), super::bar::degrees(st, w.temp));
        let dw = ui.p.measure(&deg, 12.5, 600) + 8.0;
        let wr = r_hdr.cut_right(dw);
        ui.right(&deg, wr, 12.5, 600, c.dim);
    }
    let day_hdr = if st.day == today { "Today".to_owned() } else { capital(&long_date(st.day)) };
    ui.text(&day_hdr, r_hdr, 14.5, 600, c.text);
    if !list.is_empty() {
        let last_end = list.iter().map(|(s, e, ..)| *e.max(s)).max();
        let summary = if let Some(end_t) = last_end {
            format!("{} · free after {}", list.len(), clock(minutes(end_t), st.h24()))
        } else {
            format!("{} events", list.len())
        };
        ui.text(&summary, right.cut_top(18.0), 11.5, 400, c.dim);
    }
    right.cut_top(6.0);

    if list.is_empty() {
        let mut free_box = right.cut_top(68.0);
        ui.p.fill(free_box, 12.0, c.card);
        free_box = free_box.inset(10.0, 8.0);
        ui.text("Free all day", free_box.cut_top(18.0), 12.5, 500, c.dim);
        free_box.cut_top(6.0);
        let [c1, c2] = free_box.cut_top(26.0).columns(2, 6.0)[..] else { return };
        ui.button(c1, Some(g::ADD), "Lunch 13:00", Kind::Normal, Act::AddReminder("Lunch".into(), st.day.at(13 * 60)));
        ui.button(c2, Some(g::ADD), "Focus 15:00", Kind::Normal, Act::AddReminder("Focus".into(), st.day.at(15 * 60)));
    } else {
        for (i, (start, end, title, place, own)) in list.iter().take(4).enumerate() {
            let mut r = right.cut_top(42.0).inset(0.0, 2.0);
            ui.p.fill(r, 11.0, c.card);
            let all_day = end - start >= 86400 || minutes(*start) == 0 && (own.is_some() || end > start && minutes(*end) == 0);
            let past = if all_day { st.day < today } else { *end.max(start) < st.now };
            let dot_c = match i % 3 {
                0 => c.accent,
                1 => c.good,
                _ => c.warn,
            };
            ui.p.circle(r.x + 14.0, r.cy(), 4.5, if past { c.faint } else { dot_c });
            r.cut_left(26.0);
            if let Some(k) = own {
                ui.icon_button(r.cut_right(26.0).center(24.0, 24.0), g::CLOSE, tr("Delete"), Act::EventDelete(*k));
            }
            let when = if all_day { tr("All day").to_string() } else { clock(minutes(*start), st.h24()) };
            let w_when = ui.p.measure(&when, 11.5, 600) + 10.0;
            ui.right(&when, r.cut_right(w_when), 11.5, 600, c.dim);
            if !place.is_empty() {
                ui.text(title, rect(r.x, r.y + 4.0, r.w, 18.0), 12.5, 600, if past { c.dim } else { c.text });
                ui.text(place, rect(r.x, r.y + 20.0, r.w, 15.0), 11.0, 400, c.faint);
            } else {
                ui.text(title, r, 12.5, 500, if past { c.dim } else { c.text });
            }
        }
    }
    right.cut_top(8.0);
    // Stopwatch & UTC/NYC bar aligned to the exact 38px bottom baseline of the left column
    let sw_bar = right.cut_bottom(38.0);
    right.cut_bottom(8.0);
    {
        ui.p.fill(sw_bar, 11.0, c.card);
        let mut r = sw_bar.inset(10.0, 5.0);
        let utc_s = super::bar::utc(st);
        let utc_str = format!("UTC {}", clock(minutes(utc_s), st.h24()));
        let nyc_str = format!("NYC {}", clock(minutes(utc_s - 5 * 3600), st.h24()));
        ui.text(&format!("{utc_str} · {nyc_str}"), r.cut_left(145.0), 11.0, 500, c.dim);

        let elapsed = st.stopwatch_elapsed().as_secs() as i64;
        let sw_txt = countdown(elapsed);
        let running = st.stopwatch.0.is_some();
        if elapsed > 0 || running {
            ui.icon_button(r.cut_right(24.0).center(22.0, 22.0), g::RESTART, tr("Reset"), Act::StopwatchReset);
        }
        let sw_btn = r.cut_right(82.0);
        let sw_spot = ui.button(sw_btn, Some(if running { g::PAUSE } else { g::TIMER }), &sw_txt, if running { Kind::Primary } else { Kind::Normal }, Act::StopwatchToggle);
        sw_spot.tip = Some("Stopwatch".into());
    }

    // To do card expands to fill the remaining right-pane height + inline + Add task input
    if right.h >= 54.0 {
        let mut box_r = right;
        ui.p.fill(box_r, 12.0, c.card);
        box_r = box_r.inset(10.0, 8.0);
        ui.text(tr("To do"), box_r.cut_top(18.0), 11.5, 600, c.dim);
        box_r.cut_top(4.0);
        ui.field(box_r.cut_bottom(30.0), Field::Todo, "+ Add task", None, 11.5);
        box_r.cut_bottom(4.0);
        let max_todos = (box_r.h / 24.0).floor().max(0.0) as usize;
        let pending: Vec<_> = st.todos.iter().enumerate().filter(|(_, t)| !t.done).take(max_todos).collect();
        if pending.is_empty() {
            ui.text(tr("All done"), box_r.cut_top(22.0), 12.0, 400, c.faint);
        } else {
            for (idx, t) in pending {
                let mut tr_r = box_r.cut_top(24.0);
                ui.spot(tr_r, &t.text, 8.0, Act::TodoDone(idx)).role = Role::Toggle(t.done);
                let b = tr_r.cut_left(18.0).center(14.0, 14.0);
                ui.p.stroke(b, 7.0, 1.4, c.good.alpha(0.7));
                tr_r.cut_left(6.0);
                ui.text(&t.text, tr_r, 12.0, 400, c.text);
            }
        }
    }
}
