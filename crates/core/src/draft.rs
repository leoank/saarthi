//! What stands in a prompt box and what the hub was last heard to have of it (ADR-0089). The app has the same rules in its
//! `Draft.kt`, with what a phone's keyboard asks for besides.

/// A box's text. `agreed` is what the hub and the box last both had, and `at` the hub's time of it. While the text is
/// another, it is still to be saved and no word of the hub's takes its place; an older word than the last is none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub text: String,
    /// Why the prompt that stands here again was not taken.
    pub why: Option<String>,
    agreed: String,
    at: i64,
    /// From when on the text may be saved: once typing pauses.
    save_from_ms: i64,
    /// On its way to be saved, and one of which no answer came: it may reach the hub at any time.
    saving: Option<String>,
    lost: Option<String>,
    /// On its way as a prompt, and what the hub said meanwhile.
    going: Option<String>,
    meanwhile: Option<String>,
    /// Came back, and nobody knows whether it arrived all the same.
    unsure: Option<String>,
    sent_ms: i64,
    /// What the prompt went by. One that came back unsure and is sent again as it was goes by the same, and out once.
    request_id: String,
}

/// Typing pauses after this long without a key.
const PAUSE_MS: i64 = 600;
/// How long a save that failed waits for the next.
const AGAIN_MS: i64 = 60_000;

impl Draft {
    /// It was typed in.
    pub fn typed(&mut self, now_ms: i64) {
        self.save_from_ms = now_ms + PAUSE_MS;
        if self.text.is_empty() {
            self.why = None;
        }
    }

    /// The hub's time of what both last had, for [`Self::heard`] of an answer asked for now.
    pub fn at(&self) -> i64 {
        self.at
    }

    /// The hub has `said`, since `ms` of its time. An empty one that was asked for has no time, 0: then `asked` is what
    /// [`Self::at`] was when it was asked for, and with a newer word since the answer is old.
    pub fn heard(&mut self, said: String, ms: i64, asked: Option<i64>) {
        let old = if ms > 0 { ms <= self.at } else { asked != Some(self.at) || self.saving.is_some() };
        if old {
            return;
        }
        self.at = self.at.max(ms);
        // Our own, back again.
        if self.saving.as_ref() == Some(&said) || self.lost.as_ref() == Some(&said) {
            self.lost = None;
            self.agreed = said;
        } else if self.going.is_some() {
            self.meanwhile = Some(said);
        } else {
            self.settle(said);
        }
    }

    fn settle(&mut self, said: String) {
        if self.text == self.agreed && self.text != said {
            self.text = said.clone();
            self.why = None;
        }
        self.agreed = said;
    }

    fn unsaved(&self) -> bool {
        self.going.is_none() && self.saving.is_none() && self.text != self.agreed
    }

    /// Whether something of it is on its way to the hub, or will be within the pause.
    pub fn unfinished(&self, now_ms: i64) -> bool {
        self.going.is_some() || self.saving.is_some() || self.unsaved() && self.save_from_ms <= now_ms + PAUSE_MS
    }

    /// What to save now, if anything is; [`Self::saved`] has to follow.
    pub fn save(&mut self, now_ms: i64) -> Option<String> {
        if !self.unsaved() || now_ms < self.save_from_ms {
            return None;
        }
        self.saving = Some(self.text.clone());
        self.saving.clone()
    }

    /// The hub has it, at `ms` of its time; `None`: it did not say.
    pub fn saved(&mut self, ms: Option<i64>, now_ms: i64) {
        let was = self.saving.take();
        match ms {
            Some(ms) if ms > self.at => {
                self.at = ms;
                self.agreed = was.unwrap_or_default();
            }
            Some(_) => {}
            None => {
                self.lost = was;
                self.save_from_ms = now_ms + AGAIN_MS;
            }
        }
    }

    /// The hub is there again: what it was not told goes to it now.
    pub fn linked(&mut self) {
        self.save_from_ms = 0;
    }

    /// Sends what stands here as `prompt`: the box is free for the next. False while one is still on its way.
    pub fn goes(&mut self, prompt: &str, now_ms: i64) -> bool {
        if self.going.is_some() {
            return false;
        }
        if self.unsure.as_deref() != Some(prompt) || prompt.is_empty() {
            self.request_id = saarthi_client::new_id();
        }
        self.going = Some(prompt.to_string());
        self.sent_ms = now_ms;
        self.text.clear();
        (self.why, self.unsure) = (None, None);
        true
    }

    /// The prompt on its way.
    pub fn going(&self) -> Option<&str> {
        self.going.as_deref()
    }

    /// The id that the prompt on its way goes by.
    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// When the last prompt was sent.
    pub fn sent_ms(&self) -> i64 {
        self.sent_ms
    }

    /// The prompt was taken. What was typed since stays.
    pub fn taken(&mut self) {
        self.going = None;
        if let Some(said) = self.meanwhile.take() {
            self.agreed = said;
        }
    }

    /// The prompt was not taken, as far as is known, and `why`: it stands here again, before what was typed since.
    pub fn back(&mut self, why: String) {
        let Some(said) = self.going.take() else { return };
        self.text = match self.text.as_str() {
            "" => said.clone(),
            since if said.is_empty() => since.to_string(),
            since => format!("{said}\n{since}"),
        };
        (self.why, self.unsure) = (Some(why), Some(said).filter(|s| !s.is_empty()));
        if let Some(said) = self.meanwhile.take() {
            self.settle(said);
        }
    }

    /// The prompt that came back though nobody knows whether it arrived, and when it was sent.
    pub fn unsure(&self) -> Option<(&str, i64)> {
        self.unsure.as_deref().map(|said| (said, self.sent_ms))
    }

    /// The session has that prompt: it leaves the box, unless it was changed since.
    pub fn arrived(&mut self) {
        let Some(said) = self.unsure.take() else { return };
        let rest = match self.text.trim_end() {
            all if all == said => Some(String::new()),
            all => all.strip_prefix(&format!("{said}\n")).map(str::to_string),
        };
        if let Some(rest) = rest {
            (self.text, self.why) = (rest, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box with `text`, which the hub has since `ms`.
    fn kept(text: &str, ms: i64) -> Draft {
        let mut d = Draft { text: text.into(), ..Default::default() };
        assert_eq!(d.save(0).as_deref(), Some(text));
        d.saved(Some(ms), 0);
        d
    }

    #[test]
    fn the_hub_s_word_goes_by_its_time_and_never_over_what_is_not_saved() {
        let mut d = kept("one", 10);
        d.heard("old".into(), 9, None);
        assert_eq!(d.text, "one", "an older word");
        d.heard("two".into(), 11, None);
        assert_eq!(d.text, "two", "changed elsewhere");
        d.text.push('!');
        d.heard("three".into(), 12, None);
        assert_eq!(d.text, "two!", "not saved yet");
        assert_eq!(d.save(0).as_deref(), Some("two!"), "and saved over it");
        // Its own save comes back before the answer to it does, while typing goes on.
        d.text.push('?');
        d.heard("two!".into(), 13, None);
        d.saved(Some(13), 0);
        assert_eq!(d.text, "two!?");
    }

    #[test]
    fn an_empty_draft_that_was_asked_for_is_old_once_something_newer_was_heard() {
        let mut d = Draft::default();
        let asked = d.at();
        d.heard("from the phone".into(), 5, None);
        d.heard(String::new(), 0, Some(asked));
        assert_eq!(d.text, "from the phone");
        let asked = d.at();
        d.heard(String::new(), 0, Some(asked));
        assert_eq!(d.text, "");
    }

    #[test]
    fn a_save_whose_answer_was_lost_is_known_when_it_comes_back_and_is_tried_again() {
        let mut d = Draft { text: "one".into(), ..Default::default() };
        d.save(0);
        d.saved(None, 0);
        assert_eq!(d.save(1_000), None, "not at once");
        d.text = "one two".into();
        d.heard("one".into(), 3, None);
        assert_eq!(d.text, "one two");
        d.linked();
        assert_eq!(d.save(1_000).as_deref(), Some("one two"));
    }

    #[test]
    fn a_prompt_that_was_taken_leaves_what_was_typed_since() {
        let mut d = kept("fix it", 10);
        assert!(d.goes("fix it", 0));
        assert_eq!(d.text, "");
        assert_eq!(d.save(9_999), None, "nothing is saved while it goes");
        d.text = "then test".into();
        assert!(!d.goes("then test", 0), "one at a time");
        d.heard(String::new(), 11, None);
        d.taken();
        assert_eq!(d.text, "then test");
        // An echo of a save from before comes late.
        d.heard("fix it".into(), 10, None);
        assert_eq!(d.text, "then test");
    }

    #[test]
    fn a_prompt_that_was_not_taken_stands_before_what_was_typed_since() {
        let mut d = Draft::default();
        assert!(d.goes("fix it", 0));
        d.text = "then test".into();
        d.back("refused".into());
        assert_eq!((d.text.as_str(), d.why.as_deref()), ("fix it\nthen test", Some("refused")));
        // It had arrived after all.
        d.arrived();
        assert_eq!((d.text.as_str(), d.why.as_deref()), ("then test", None));
    }

    #[test]
    fn a_prompt_whose_answer_was_lost_is_gone_when_the_hub_has_emptied_the_draft() {
        let mut d = kept("fix it", 10);
        assert!(d.goes("fix it", 0));
        d.heard(String::new(), 11, None);
        d.back("no answer".into());
        assert_eq!((d.text.as_str(), d.why.as_deref()), ("", None));
    }

    #[test]
    fn a_prompt_that_nobody_knows_of_goes_again_as_the_same() {
        let mut d = Draft::default();
        let mut goes = |prompt: &str| {
            assert!(d.goes(prompt, 0));
            let id = d.request_id().to_string();
            d.back("no answer".into());
            id
        };
        let first = goes("fix it");
        assert_eq!(goes("fix it"), first);
        assert_ne!(goes("fix it all"), first);
    }

    #[test]
    fn a_prompt_that_came_back_and_was_changed_stays_when_the_first_is_seen() {
        let mut d = Draft::default();
        assert!(d.goes("fix it", 0));
        d.back("no answer".into());
        d.text = "fix it all".into();
        d.arrived();
        assert_eq!(d.text, "fix it all");
    }
}
