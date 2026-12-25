//! What is typed and not sent, kept on the hub (ADR-0089).

use super::{Mode, State};

impl State {
    /// A draft to keep on the hub now (item 7): the open session's box, or the new-session
    /// form's prompt, once typing in it paused for a moment; (node, session, text).
    pub fn draft_to_save(&mut self, now_ms: i64) -> Option<(String, String, String)> {
        if let Some(sc) = self.screen.as_mut()
            && sc.draft != sc.draft_saved
            && now_ms - sc.draft_edited_ms >= 600
        {
            sc.draft_saved = sc.draft.clone();
            return Some((sc.node.clone(), sc.session.clone(), sc.draft.clone()));
        }
        if self.new_draft != self.new_draft_saved && now_ms - self.new_draft_edited_ms >= 600 {
            self.new_draft_saved = self.new_draft.clone();
            return Some((String::new(), String::new(), self.new_draft.clone()));
        }
        None
    }

    /// The open session's draft when it is not yet on the hub, taken as kept: the session
    /// is closing, so it cannot wait for typing to pause.
    pub fn draft_on_leaving(&mut self) -> Option<(String, String, String)> {
        let sc = self.screen.as_mut()?;
        if sc.draft == sc.draft_saved {
            return None;
        }
        sc.draft_saved = sc.draft.clone();
        Some((sc.node.clone(), sc.session.clone(), sc.draft.clone()))
    }

    /// A draft as the hub has it: a change made elsewhere, or the one the hub kept when a
    /// session opens (item 7). It replaces the box unless this one was typed in just now.
    pub fn apply_draft(&mut self, d: saarthi_proto::control::v1::Draft, now_ms: i64) {
        if d.node_id.is_empty() && d.session_id.is_empty() {
            if saarthi_core::draft_replaces(&d.text, &self.new_draft, self.new_draft_edited_ms, now_ms) {
                self.new_draft = d.text.clone();
                if let Some(Mode::New(f)) = self.mode.as_mut()
                    && f.fork.is_none()
                {
                    f.prompt = d.text.clone();
                }
            }
            self.new_draft_saved = d.text;
            return;
        }
        if let Some(sc) = self.screen.as_mut()
            && sc.node == d.node_id
            && sc.session == d.session_id
        {
            if saarthi_core::draft_replaces(&d.text, &sc.draft, sc.draft_edited_ms, now_ms) {
                sc.draft = d.text.clone();
            }
            sc.draft_saved = d.text;
        }
    }
}
