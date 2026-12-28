//! How many sessions a list has for a filter, and how many it would have with another choice in one part of it.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use saarthi_proto::control::v2::{Count, CountRequest, CountResponse, LabelCount};
use tonic::Status;

use crate::control::{check_labels, internal};
use crate::db::Filter;
use crate::node_service::Hub;
use crate::who::Who;

const PROJECT: &str = "project";

/// The parts of a filter that are counted by; each label that is asked for is one more, after these.
const NODE: usize = 0;
const LAUNCHER: usize = 1;
const PERSON: usize = 2;
const REMOTE: usize = 3;
const LIFE: usize = 4;
const LABELS: usize = 5;

fn told(counts: BTreeMap<String, u32>) -> Vec<Count> {
    let there = counts.into_iter().filter(|(value, _)| !value.is_empty());
    listed(there)
}

fn listed(counts: impl Iterator<Item = (String, u32)>) -> Vec<Count> {
    let mut all: Vec<Count> = counts.map(|(value, sessions)| Count { value, sessions }).collect();
    all.sort_by_key(|c| Reverse(c.sessions));
    all
}

impl Hub {
    pub(super) async fn counted(&self, client: &Who, r: CountRequest) -> Result<CountResponse, Status> {
        let mut keys: Vec<String> = Vec::new();
        for key in if r.labels.is_empty() { vec![PROJECT.to_string()] } else { r.labels } {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        check_labels(&keys.iter().map(|k| (k.clone(), String::new())).collect())?;
        let (mut base, text) = self.listed_by(client, r.filter).await?;

        // Each part that is counted by is taken out of what the record is asked for, and is a filter of its own.
        let (person, remote) = (std::mem::take(&mut base.person), std::mem::take(&mut base.remote));
        let mut parts = vec![Filter::default(); LABELS + keys.len()];
        parts[NODE].node = std::mem::take(&mut base.node);
        parts[LAUNCHER].launched_by = std::mem::take(&mut base.launched_by);
        parts[LIFE].ended = base.ended.take();
        for (key, part) in keys.iter().zip(&mut parts[LABELS..]) {
            part.labels.extend(base.labels.remove_entry(key));
            part.without.extend(base.without.iter().filter(|k| *k == key).cloned());
            base.without.retain(|k| k != key);
        }

        let mut total = 0;
        let mut lives = [0, 0];
        let mut by: [BTreeMap<String, u32>; LIFE] = Default::default();
        let mut labels: Vec<BTreeMap<Option<String>, u32>> = vec![BTreeMap::new(); keys.len()];
        for (s, of) in self.known_to_count(&base, &text).await? {
            let whose = self.authz.whose(&s);
            let fits = |at: usize| match at {
                PERSON => person.is_empty() || person == whose,
                REMOTE => remote.is_empty() || remote == of,
                _ => parts[at].matches(&s),
            };
            let mut not = (0..parts.len()).filter(|at| !fits(*at));
            // With two parts against it no other choice in one of them brings it back.
            let (but, none_more) = (not.next(), not.next().is_none());
            if !none_more || !self.sees(client, &s) {
                continue;
            }
            let counts = |at: usize| but.is_none_or(|but| but == at);
            total += u32::from(but.is_none());
            for (at, value) in [(NODE, &s.node_id), (LAUNCHER, &s.launched_by), (PERSON, &whose), (REMOTE, &of)] {
                if counts(at) {
                    *by[at].entry(value.clone()).or_default() += 1;
                }
            }
            if counts(LIFE) {
                lives[usize::from(s.ended_ms.is_some())] += 1;
            }
            for (i, key) in keys.iter().enumerate().filter(|(i, _)| counts(LABELS + i)) {
                *labels[i].entry(s.labels.get(key).cloned()).or_default() += 1;
            }
        }
        // A session of one's own may be on a machine that one may not see, and so not choose.
        let seen = self.nodes_for(client).await?;
        by[NODE].retain(|id, _| seen.iter().any(|n| n.id == *id));
        let [nodes, launchers, persons, remotes] = by.map(told);
        let labels = keys.into_iter().zip(labels).map(|(key, mut values)| {
            let without = values.remove(&None).unwrap_or_default();
            LabelCount { key, values: listed(values.into_iter().filter_map(|(v, n)| Some((v?, n)))), without }
        });
        let [live, ended] = lives;
        Ok(CountResponse { total, nodes, launchers, persons, remotes, live, ended, labels: labels.collect() })
    }

    /// What is counted, each session known to those who judge what a client may see: they go by more of it than is
    /// read here.
    async fn known_to_count(
        &self,
        filter: &Filter,
        text: &str,
    ) -> Result<Vec<(saarthi_proto::event::v1::Session, String)>, Status> {
        let all = self.db.to_count(filter, text).await.map_err(internal)?;
        let new = all.iter().map(|(s, _)| s).filter(|s| !self.authz.knows_session(&s.node_id, &s.id));
        let new: Vec<String> = new.map(|s| s.id.clone()).collect();
        if !new.is_empty() {
            for k in self.db.sessions_of(&new).await.map_err(internal)? {
                let _ = self.authz.set_session(&k.session.node_id, &k.session);
            }
        }
        Ok(all)
    }
}
