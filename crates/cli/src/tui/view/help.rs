//! Every key, the screen's first.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{keys_of, sheet};
use crate::tui::state::{State, Tab};
use crate::tui::theme as t;

/// Every key the terminal app takes, by where it takes it (phase PHS-20261214-rk9bm8 item 6).
const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "Anywhere",
        &[
            ("1-5, tab", "Agents, History, Machines, Accounts, Stats; shift+tab back"),
            ("n", "start a session: machine, folder (made if missing), prompt, model, permissions, account"),
            ("r", "reload (on Stats: ask for the numbers again)"),
            ("?", "these keys; in an open session, with its box empty"),
            ("q, ctrl-c, ctrl-q", "quit"),
        ],
    ),
    (
        "Agents",
        &[
            ("↑↓, j k", "move between requests and sessions"),
            ("⏎", "open the session (a request: its session, where the box asks it)"),
            (
                "a / d",
                "allow or answer, or deny, the request (or the session's first); one that is longer than its row is opened",
            ),
            (
                "p",
                "send the session a prompt; tab there: whether its state stands beside your words in it, under them, or by the window's size",
            ),
            ("i / x", "interrupt it / end it (asks first)"),
            ("L", "label it: key=value sets one, -key takes it off"),
            ("P", "the project it is of: one there is, or a new one typed"),
            (
                "T",
                "its folder's own settings: what they would run, and to trust them (as ctrl-s in it, and in the form of a new session)",
            ),
            ("f", "filter: machine, launcher, repository, label; ⏎ on one lists its values, typing narrows them"),
            ("v", "hide or show the preview of the session under the cursor"),
            (
                "→, l",
                "the preview has the keys: ↑↓ PgUp PgDn Home End scroll its conversation, y copies the latest reply, V opens it in $EDITOR, ← h esc back",
            ),
            ("t", "move the session to another of the hub's accounts, from its next request (as ctrl-t in it)"),
        ],
    ),
    (
        "History",
        &[
            ("↑↓, PgUp PgDn", "move; past the last loads older sessions"),
            ("⏎", "read the session in full (a prompt in an ended one resumes it)"),
            ("/", "search every session; esc back to the list"),
            ("f", "filter: machine, launcher, repository, label; ⏎ on one lists its values, typing narrows them"),
            ("m", "one machine, the next, then all"),
            ("R", "resume an ended session: ←→ its account, a prompt or none, ⏎"),
            ("F", "fork the session onto a machine, this or another"),
            ("L", "label the session"),
            ("P", "the project it is of; space marks several to file together, esc unmarks them"),
            ("D", "delete an ended session from the hub, after a y"),
        ],
    ),
    (
        "Machines",
        &[
            ("↑↓, j k", "a machine"),
            ("⏎", "fetch its health again"),
            ("w", "keep-awake on or off"),
            ("a", "the account its sessions start under"),
        ],
    ),
    (
        "Accounts",
        &[
            ("↑↓, j k", "an account"),
            ("e", "the day its token expires (YYYY-MM-DD, or clear)"),
            ("m", "the model its sessions start on"),
        ],
    ),
    (
        "Stats",
        &[
            ("↑↓, j k", "a group, shown in full under the table"),
            ("g", "group by project, account, model, machine, folder, launcher"),
            ("t", "the period: 7, 30, 90 days, all time"),
        ],
    ),
    (
        "An open session",
        &[
            (
                "typing",
                "goes into the prompt box; ⏎ sends it, ctrl-j a new line, a paste goes in whole, ctrl-w deletes a word",
            ),
            (
                "/",
                "to begin a prompt: the commands that this session's agent takes; letters narrow them, ↑↓ PgUp PgDn pick, tab or ⏎ puts one in, ⏎ on a whole name sends it, esc without them",
            ),
            ("esc", "back to the dashboard, what is typed kept as the draft"),
            ("ctrl-l", "clear what is typed"),
            ("tab", "with the box empty, take the prompt that it suggests"),
            ("⏎", "with the box empty, fold or open the row under the cursor"),
            ("↑↓", "a row; through a row taller than the window, a line"),
            ("PgUp PgDn", "ten rows · Home the top (older lines come in) · End the end"),
            ("ctrl-p / ctrl-n", "your previous or next prompt"),
            ("ctrl-c", "interrupt its turn (a terminal session needs saarthi run)"),
            ("ctrl-x", "end the session, after a y"),
            ("ctrl-e", "edit the prompt in $VISUAL or $EDITOR; the box is kept on the hub as the session's draft"),
            (
                "ctrl-y",
                "copy the row under the cursor: a prompt, a reply as written, a tool call with what it returned",
            ),
            (
                "ctrl-v",
                "open the row under the cursor in $VISUAL or $EDITOR, to read it or copy a part; what is changed there goes nowhere",
            ),
            (
                "ctrl-o",
                "the model it replies with, ↑↓, and its thinking effort, ←→; under them every mode, with bypass where it can",
            ),
            ("shift+tab", "the next permission mode: accept edits, plan, auto, ask"),
            ("ctrl-t", "the hub's account it runs under, from its next request"),
            (
                "ctrl-r",
                "after a turn refused at a quota: raise it, ←→ to how much, and send the prompt again, or go on under another account",
            ),
            ("ctrl-f", "fork it onto a machine, this or another"),
            ("ctrl-g", "the project it is of"),
            (
                "ctrl-a",
                "its agents: ↑↓ pick, ⏎ one's conversation, which is read and not written to: [ ] the agent before or after, esc back",
            ),
            (
                "ctrl-b",
                "its background shells, each with how it goes on and its last line: ↑↓ pick, ⏎ the page of one, s stop, after a y",
            ),
            ("ctrl-u / ctrl-k", "send the first queued prompt now / drop it"),
        ],
    ),
    (
        "A request or a question",
        &[
            ("↑↓, 1 2, y n", "choose; ⏎ decides (No asks what to do instead)"),
            ("a number", "pick an answer; space ticks one of a multi-select"),
            ("typing", "on Type your own answer: the answer; ⏎ moves on and sends after the last"),
        ],
    ),
    (
        "What a background shell wrote",
        &[
            ("(followed)", "the page moves on with it until you scroll up; end follows it again"),
            ("↑↓ PgUp PgDn", "scroll · Home the first line that is kept · End the last"),
            ("/", "only the lines with what you type; esc shows all of them again"),
            ("!", "the first line that begins as an error"),
            ("[ ]", "the shell before or after"),
            ("e", "its command whole, or folded"),
            ("s", "stop it, after a y; the session goes on"),
            ("r", "ask for it again, where it could not be read"),
        ],
    ),
    (
        "Copying",
        &[
            ("y", "in the preview: the latest reply; on a shell's page: all that it wrote (Y: its command)"),
            ("V", "the same text in $VISUAL or $EDITOR (ctrl-v in an open session, for the row under the cursor)"),
            ("", "copied by the terminal's clipboard (OSC 52), through ssh and tmux; tmux needs set-clipboard on"),
        ],
    ),
    (
        "Forms and filters",
        &[
            ("tab, ↑↓", "the next or previous field"),
            ("←→", "change a choice in a form"),
            ("⏎", "on a filter's field: its values; typing narrows them, ↑↓ picks, ⏎ sets"),
            ("backspace", "a filter's field back to any; in text, delete"),
            ("c", "in a filter: clear it all"),
            ("⏎ / esc", "start or send / cancel"),
        ],
    ),
];

/// The keys, the section for where the person is first, the rest after, scrolled.
pub(super) fn help(f: &mut Frame, s: &State, scroll: u16) {
    let here = if s.screen.is_some() {
        "An open session"
    } else {
        match s.tab {
            Tab::Agents => "Agents",
            Tab::History => "History",
            Tab::Machines => "Machines",
            Tab::Accounts => "Accounts",
            Tab::Stats => "Stats",
        }
    };
    let mut order: Vec<&(&str, &[(&str, &str)])> = HELP.iter().filter(|(name, _)| *name == here).collect();
    order.extend(HELP.iter().filter(|(name, _)| *name != here));
    let width = HELP.iter().flat_map(|(_, keys)| keys.iter().map(|(k, _)| k.chars().count())).max().unwrap_or(10);
    let area = f.area();
    let area = Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(3),
    };
    sheet(f, area, None, "keys", &keys_of(s));
    let inner = Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(2),
    };
    let mut lines = Vec::new();
    for (name, keys) in order {
        let mut head = vec![Span::styled((*name).to_string(), t::strong())];
        if *name == here {
            head.push(Span::styled("  (here)", t::works()));
        }
        lines.push(Line::from(head));
        for (key, what) in keys.iter() {
            let said = [(format!("  {key:<width$}  "), t::strong()), ((*what).to_string(), t::soft())];
            lines.extend(crate::tui::session::wrap(
                &said,
                inner.width as usize,
                if inner.width > 60 { width + 4 } else { 4 },
            ));
        }
        lines.push(Line::from(""));
    }
    let max = (lines.len() as u16).saturating_sub(inner.height);
    s.help_max.set(max);
    let scroll = scroll.min(max);
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
}

/// How many rows `text` takes wrapped at words in `width` columns, a word longer than a
/// row broken across rows.
pub(super) fn wrapped_rows(text: &str, width: usize) -> usize {
    use unicode_width::UnicodeWidthStr;
    let (mut rows, mut used) = (1, 0);
    for word in text.split_inclusive(' ') {
        let w = word.width();
        if used + w.min(width) > width && used > 0 {
            rows += 1;
            used = 0;
        }
        if w > width {
            rows += (used + w) / width;
            used = (used + w) % width;
        } else {
            used += w;
        }
    }
    rows
}
