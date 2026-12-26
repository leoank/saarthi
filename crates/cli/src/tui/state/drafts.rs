//! What is typed and not sent: one text a session, whichever box shows it, and one for the new-session form. The hub keeps
//! them too (ADR-0089).

use saarthi_core::draft::Draft;

use super::{Action, Mode, Purpose, State, now_ms};

/// Whose draft: node and session, both empty for the new-session form's.
pub type DraftKey = (String, String);

impl State {
    /// The open session's draft.
    pub fn boxed(&self) -> Draft {
        let key = self.screen.as_ref().map(|sc| (sc.node.clone(), sc.session.clone()));
        key.and_then(|k| self.drafts.get(&k)).cloned().unwrap_or_default()
    }

    pub fn draft(&mut self, key: &DraftKey) -> &mut Draft {
        self.drafts.entry(key.clone()).or_default()
    }

    /// The next draft to keep on the hub now, once typing in it paused for a moment.
    pub fn draft_to_save(&mut self, now_ms: i64) -> Option<(DraftKey, String)> {
        self.drafts.iter_mut().find_map(|(key, d)| Some((key.clone(), d.save(now_ms)?)))
    }

    /// Whether a prompt or a draft is on its way to the hub, or about to be.
    pub fn unfinished(&self) -> bool {
        self.live.linked && self.drafts.values().any(|d| d.unfinished(now_ms()))
    }

    /// A draft as the hub has it: changed elsewhere, or as it was `asked` for (see [`Draft::heard`]).
    pub fn apply_draft(&mut self, d: saarthi_core::DraftInfo, asked: Option<i64>) {
        let key = (d.node_id, d.session_id);
        // One that went while nothing was heard has no time: it is as if it was asked for now.
        let asked = asked.or_else(|| (d.updated_ms == 0).then(|| self.draft(&key).at()));
        self.draft(&key).heard(d.text, d.updated_ms, asked);
        self.form_follows();
    }

    /// The open new-session form shows its draft as that is now.
    fn form_follows(&mut self) {
        let (text, why) = self.drafts.get(&DraftKey::default()).cloned().map(|d| (d.text, d.why)).unwrap_or_default();
        if let Some(Mode::New(f)) = self.mode.as_mut()
            && f.fork.is_none()
        {
            (f.prompt, f.why) = (text, why);
        }
    }

    /// The text of the sheet that prompts the session `key` over the list, while it is open.
    fn sheet_text(&mut self, key: &DraftKey) -> Option<&mut String> {
        match self.mode.as_mut()? {
            Mode::Input { purpose: Purpose::Prompt { node, session }, text }
                if (&*node, &*session) == (&key.0, &key.1) =>
            {
                Some(text)
            }
            Mode::Resume { node, session, prompt, .. } if (&*node, &*session) == (&key.0, &key.1) => Some(prompt),
            _ => None,
        }
    }

    /// What `action` sends leaves its box, and `from` is where it was typed. Nothing goes while the last is on its way.
    pub(super) fn sends(&mut self, action: Action, from: Mode) -> Option<Action> {
        let Some((key, prompt)) = action.prompt() else { return Some(action) };
        if let (Action::Fork { .. }, Mode::New(f)) = (&action, &from) {
            self.forks.insert(key.clone(), f.clone());
        } else if !self.draft(&key).goes(prompt, now_ms()) {
            self.mode = Some(from);
            self.say("the last one is still on its way", true);
            return None;
        }
        self.sheet = (from != Mode::Normal).then_some((key, from));
        Some(action)
    }

    /// How a prompt, a start or a fork went: what to tell the person, or why it was not taken. Then its text stands
    /// where it was typed again.
    pub fn went(&mut self, action: &Action, got: Result<String, String>) {
        let Some((key, _)) = action.prompt() else { return };
        // The sheet it was sent from, if no key was pressed since: it opens again.
        let sheet = self.sheet.take_if(|(k, _)| *k == key).map(|(_, m)| m);
        let fork = matches!(action, Action::Fork { .. });
        let why = match got {
            Ok(done) => {
                if fork {
                    self.forks.remove(&key);
                } else {
                    self.draft(&key).taken();
                }
                return self.say(done, false);
            }
            Err(why) => why,
        };
        if fork {
            if let Some(f) = self.forks.get_mut(&key) {
                f.why = Some(why.clone());
            }
        } else {
            // What was typed since in a sheet over the list stands after it there too.
            if let Some(since) = self.sheet_text(&key).cloned() {
                self.draft(&key).text = since;
            }
            self.draft(&key).back(why.clone());
        }
        // Where it stands again the reason is, too.
        self.status = None;
        let text = self.drafts.get(&key).map(|d| d.text.clone()).unwrap_or_default();
        let boxed =
            self.screen.as_ref().is_some_and(|sc| sc.agent.is_none() && (&sc.node, &sc.session) == (&key.0, &key.1));
        match sheet {
            Some(_) if fork && *self.mode() == Mode::Normal => self.mode = self.forks.remove(&key).map(Mode::New),
            Some(mode) if *self.mode() == Mode::Normal => {
                self.mode = Some(mode);
                if let Some(t) = self.sheet_text(&key) {
                    *t = text;
                }
            }
            _ if self.sheet_text(&key).map(|t| *t = text).is_some() => {}
            // The box says it.
            _ if boxed && !fork => {}
            _ => {
                let again = match action {
                    Action::Prompt { .. } => "p",
                    Action::Resume { .. } => "R",
                    Action::Spawn { .. } => "n",
                    _ => "the fork's form",
                };
                self.say(format!("{why} ({again} has its text again)"), true)
            }
        }
        self.form_follows();
    }
}
