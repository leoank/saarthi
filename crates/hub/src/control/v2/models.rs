//! Which models there are to pick from: an account's, a machine's own for one of its agents, or a session's. Where nobody can
//! say, that is said: another account's list would be a wrong one (the owner, 2026-12-28).

use saarthi_harness::named;
use saarthi_proto::control::v2::{Model, ModelsRequest, ModelsResponse};
use saarthi_proto::node::v2::{ListModels, command::Action};
use tonic::Status;

use super::{LOCAL, called, done, internal, picked};
use crate::authz::{Res, spawn_context};
use crate::control::accounts::knows_servers;
use crate::node_service::Hub;
use crate::who::Who;

/// More than this are not listed: Pi with a key at each of its providers has some hundreds.
const MOST: usize = 2000;

fn without(account: &str, why: String) -> ModelsResponse {
    ModelsResponse { account: account.into(), unlisted: why, ..Default::default() }
}

/// What a node says of its models, as far as it can be one: people pick and paste a name.
fn plain(mut said: ModelsResponse) -> ModelsResponse {
    // The signs that providers' names have, and none that a shell reads as more than itself.
    let sign = |c: char| c.is_ascii_alphanumeric() || "-_./:@+[]~".contains(c);
    let name = |s: &str| !s.is_empty() && s.len() <= 256 && !s.starts_with(['-', '~']) && s.chars().all(sign);
    said.models.retain(|m| name(&m.id));
    said.models.truncate(MOST);
    for m in &mut said.models {
        m.name = m.name.chars().filter(|c| !c.is_control()).take(200).collect();
        m.efforts.retain(|e| e.len() <= 32 && name(e));
        m.efforts.truncate(16);
    }
    if !name(&said.usual) {
        said.usual.clear();
    }
    ModelsResponse { account: LOCAL.into(), models: said.models, usual: said.usual, unlisted: String::new() }
}

impl Hub {
    pub(super) async fn models_for(&self, client: &Who, r: ModelsRequest) -> Result<ModelsResponse, Status> {
        let (node, harness, account) = if !r.session.is_empty() {
            let s = self.found(client, &r.session).await?.session;
            (s.node_id, s.harness, s.account)
        } else if r.node.is_empty() && r.harness.is_empty() {
            return self.models_under(client, r.account).await;
        } else {
            let node = self.node_called(client, &r.node).await?;
            let harness = match r.harness.is_empty() {
                true => self.live.offers(&node).await.and_then(|o| o.harnesses.into_iter().next()).unwrap_or_default(),
                false => r.harness,
            };
            let account = match picked(r.account) {
                Some(name) => {
                    if !name.is_empty() {
                        self.sees_account(client, &name)?;
                    }
                    name
                }
                None => self.db.default_account(&node, &harness).await.map_err(internal)?,
            };
            (node, harness, account)
        };
        if !account.is_empty() {
            if !self.views_account(client, &account) {
                return Ok(without("", "the account that is usual there is not one that you may see".into()));
            }
            self.goes_with(&node, &harness, &account, "").await?;
            return self.models_under(client, account).await;
        }
        // What is asked is a program of that machine's person, by whoever may start one there.
        self.authz.check(client, "Spawn", Res::Node(&node), spawn_context(&node, "", "", "", ""))?;
        if named(&harness).is_none_or(|h| h.lists().is_none()) {
            return Ok(without(
                LOCAL,
                format!("{harness} does not say which models it has under the machine's own login"),
            ));
        }
        let row = self.db.node(&node).await.map_err(internal)?;
        if row.is_none_or(|n| !knows_servers(&n.version)) {
            return Ok(without(
                LOCAL,
                "the machine is of before saarthi 0.32, and cannot say which models it has".into(),
            ));
        }
        let result = done(self.ask(&node, "", Action::ListModels(ListModels { harness })).await)?;
        Ok(plain(result.models.unwrap_or_default()))
    }

    /// Those of an account, which one it starts on, and whose they are.
    async fn models_under(&self, client: &Who, account: String) -> Result<ModelsResponse, Status> {
        if !account.is_empty() {
            self.sees_account(client, &account)?;
        }
        let (account, models) = self.models_of(client, account).await?;
        let server = self.server_of(&account);
        let model = |m: saarthi_proto::control::v1::Model| Model {
            context: server.map_or(0, |s| s.context(&m.id)),
            id: m.id,
            name: m.display_name,
            line: m.line,
            efforts: m.efforts,
            created_ms: m.created_ms,
        };
        let models = models.into_iter().map(model).collect();
        let usual = match self.db.account_model(&account).await.map_err(internal)? {
            none if none.is_empty() => server.map(|s| s.first().to_string()).unwrap_or_default(),
            set => set,
        };
        Ok(ModelsResponse { account: called(account), models, usual, unlisted: String::new() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_a_machine_gives_a_model_is_a_word() {
        let model = |id: &str| Model { id: id.into(), name: "a\u{1b}[2J b".into(), ..Default::default() };
        let all = ["openai/gpt-5.5", "x;y", "@cf/x:0", "$(x)", "--api-key", "a b", "", "ü"].map(model).to_vec();
        let said =
            plain(ModelsResponse { models: all, usual: "a\nb".into(), unlisted: "x".into(), ..Default::default() });
        assert_eq!(said.models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["openai/gpt-5.5", "@cf/x:0"]);
        assert_eq!((said.models[0].name.as_str(), said.usual.as_str(), said.unlisted.as_str()), ("a[2J b", "", ""));
    }
}
