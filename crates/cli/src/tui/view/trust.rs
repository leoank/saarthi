//! What a folder would have a session run, before it is trusted.

use ratatui::Frame;
use ratatui::text::{Line, Span};
use saarthi_core::FolderLineKind as Kind;
use saarthi_core::folders::{folder_can_be_trusted, folder_gives, folder_lines, program_ends, program_lines};
use saarthi_core::format::short_path;
use saarthi_core::{AskedKind, FolderInfo, FolderTrust};

use super::popup;
use crate::plain::name;
use crate::tui::session::{number, read_to_allow, wrap};
use crate::tui::state::{State, TrustView};
use crate::tui::theme as t;

pub(super) fn trust_overlay(f: &mut Frame, s: &State, now_ms: i64) {
    let Some(v) = &s.trust else { return };
    let machine = s.live.nodes.get(&v.at.node).map(|n| name(&n.name)).unwrap_or_default();
    let outer = f.area().width.saturating_sub(4).min(92);
    let width = outer.saturating_sub(4) as usize;
    // As many as the sheet takes, with its edges.
    let room = f.area().height.saturating_sub(5).max(8) as usize;
    let say = |text: &str| wrap(&[(text.to_string(), t::soft())], width, 0);
    let Some(folder) = v.folder() else {
        let lines = match &v.looked {
            None => say("One moment."),
            Some(Err(why)) => say(why),
            Some(Ok(_)) => say("It brings no settings of its own."),
        };
        let height = lines.len() as u16 + 1;
        return popup(f, s, None, &format!("{} on {machine}", name(&short_path(&v.at.cwd))), lines, outer, height);
    };
    if let Some(p) = v.program.and_then(|n| folder.programs.get(n)) {
        let lines = program_lines(p);
        let digits = lines.iter().map(|l| l.number).max().unwrap_or(0).to_string().len();
        let ends = Line::from(Span::styled(program_ends(p), t::dim()));
        let lines: Vec<Line> = lines
            .into_iter()
            .flat_map(|l| match l.kind {
                AskedKind::What => {
                    let mut out = wrap(&[(l.text, t::text())], width.saturating_sub(digits + 1), 0);
                    for (n, line) in out.iter_mut().enumerate() {
                        // One that is only wrapped has none, and so is not taken for a line of its own.
                        let lead = if n == 0 { format!("{:>digits$} ", l.number) } else { " ".repeat(digits + 1) };
                        line.spans.insert(0, Span::styled(lead, t::dim()));
                    }
                    out
                }
                _ => wrap(&[(l.text, t::asks())], width, 0),
            })
            .chain([ends])
            .collect();
        v.scroll.set(v.scroll.get().min(lines.len().saturating_sub(room)));
        let shown: Vec<Line> = lines.into_iter().skip(v.scroll.get()).take(room).collect();
        let height = shown.len() as u16 + 1;
        return popup(
            f,
            s,
            None,
            &format!("{} in {}", name(&p.path), name(&short_path(&folder.folder))),
            shown,
            outer,
            height,
        );
    }
    let can = folder_can_be_trusted(folder);
    let title = match folder.trust {
        _ if !can => format!("{} on {machine}", name(&short_path(&folder.folder))),
        FolderTrust::Given => format!("{} on {machine}, trusted", name(&short_path(&folder.folder))),
        FolderTrust::Changed => format!("{} on {machine} has changed. Trust it?", name(&short_path(&folder.folder))),
        _ => format!("trust {} on {machine}?", name(&short_path(&folder.folder))),
    };
    let lines = all_of(s, v, folder, &machine, now_ms, width);
    let id = format!("{} {}", folder.seen, v.all);
    let mut lines = read_to_allow(&v.read, &id, lines, width, room.saturating_sub(3));
    let seen = v.read.borrow().seen.is_some();
    lines.push(Line::from(""));
    let (no, yes, may) = match folder.trust {
        FolderTrust::Given if v.sure => ("Keep it", "Trust it no more: ⏎ once more does it", true),
        FolderTrust::Given => ("Keep it", "Trust it no more", true),
        _ if seen => ("Leave it out", "Trust it, from the next start", true),
        _ => ("Leave it out", "Trust it, once the rest was seen", false),
    };
    for (k, (text, may)) in [(no, true), (yes, may)].into_iter().take(if can { 2 } else { 1 }).enumerate() {
        let on = v.choice == k;
        let ink = if !may {
            t::dim()
        } else if on {
            t::strong()
        } else {
            t::text()
        };
        lines.push(t::pick(on, Line::from(vec![number(k, on), Span::styled(text, ink)]), width));
    }
    let height = lines.len() as u16 + 1;
    popup(f, s, None, &title, lines, outer, height);
}

fn all_of(
    s: &State,
    v: &TrustView,
    folder: &FolderInfo,
    machine: &str,
    now_ms: i64,
    width: usize,
) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    if v.moved {
        let text = "It changed while you looked. This is how it is now: look once more.";
        out.extend(wrap(&[(text.into(), t::asks())], width, 0));
    }
    let gives = folder_gives(folder, machine, &v.sandbox, now_ms, s.offset_s, &s.you);
    let pieces: Vec<_> = gives.into_iter().map(|g| (g.text, if g.strong { t::strong() } else { t::soft() })).collect();
    out.extend(wrap(&pieces, width, 0));
    for l in folder_lines(folder, v.all) {
        let ink = if l.changed { t::asks() } else { t::dim() };
        match l.kind {
            Kind::File => {
                out.push(Line::from(""));
                let mark = if l.changed { "  changed" } else { "" };
                out.extend(wrap(&[(l.text, t::dim()), (mark.into(), t::asks())], width, 0));
            }
            Kind::Head => out.extend(wrap(&[(l.text, t::strong()), (format!("  {}", l.note), t::soft())], width, 2)),
            Kind::What => out.extend(wrap(&[(format!("  {}", l.text), t::text())], width, 4)),
            Kind::Says => out.extend(wrap(&[(format!("  {}", l.text), t::soft())], width, 4)),
            Kind::Program => {
                let mark = if l.changed { "changed, " } else { "" };
                out.extend(wrap(
                    &[(
                        format!("    {}{}: {mark}{}", if l.path.is_empty() { "" } else { "r reads " }, l.text, l.note),
                        ink,
                    )],
                    width,
                    6,
                ));
            }
            Kind::Rest => {
                out.push(Line::from(""));
                out.extend(wrap(&[(format!("{}: {}, o shows them", l.text, l.note), t::soft())], width, 2));
            }
            Kind::Lacks => {
                out.push(Line::from(""));
                out.extend(wrap(&[(l.text, t::dim())], width, 0));
            }
        }
    }
    out
}
