//! Which models Pi has, by what its RPC says ([[EXP-20261228-23xen5]]): 0.2 s, no session, and nobody is asked.

use serde_json::Value;

use super::{EFFORTS, Pi};
use crate::{Invocation, Listed, ListedModel, Lists};

/// As Pi has it: a level is there unless the model's map has none for it, and the two highest only where the map has them.
fn efforts(m: &Value) -> Vec<String> {
    if m["reasoning"] != true {
        return Vec::new();
    }
    let there = |e: &str| match m["thinkingLevelMap"].get(e) {
        Some(is) => !is.is_null(),
        None => !["xhigh", "max"].contains(&e),
    };
    EFFORTS.into_iter().filter(|e| there(e)).map(String::from).collect()
}

fn id(m: &Value) -> Option<String> {
    let (provider, id) = (m["provider"].as_str()?, m["id"].as_str()?);
    // What it calls none.
    (provider != "unknown").then(|| format!("{provider}/{id}"))
}

impl Lists for Pi {
    fn invocation(&self) -> Invocation {
        let args = ["--mode", "rpc", "--no-session", "--no-extensions", "--no-approve", "--no-tools"];
        Invocation {
            args: args.map(String::from).into(),
            env: vec![("PI_OFFLINE".into(), "1".into())],
            ..Default::default()
        }
    }

    fn asks(&self) -> Vec<String> {
        ["get_available_models", "get_state"].map(|t| format!(r#"{{"id":"{t}","type":"{t}"}}"#)).into()
    }

    /// Of each model what a person picks by, and not its provider's address.
    fn reads(&self, line: &str, all: &mut Listed) -> bool {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return false };
        match v["id"].as_str() {
            Some("get_available_models") => {
                let model = |m: &Value| {
                    Some(ListedModel {
                        id: id(m)?,
                        name: m["name"].as_str().unwrap_or_default().into(),
                        context: m["contextWindow"].as_u64().unwrap_or_default(),
                        efforts: efforts(m),
                    })
                };
                all.models = v["data"]["models"].as_array().into_iter().flatten().filter_map(model).collect();
                false
            }
            Some("get_state") => {
                all.usual = id(&v["data"]["model"]).unwrap_or_default();
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_answers_are_read_and_no_address_goes_on() {
        let mut all = Listed::default();
        let own = r#"{"id":"qwen4","name":"Qwen","provider":"qwen","baseUrl":"http://127.0.0.1:1/v1","reasoning":true,"contextWindow":9,
            "thinkingLevelMap":{"off":"none","minimal":null,"medium":null,"xhigh":"xhigh"}}"#;
        let plain = r#"{"id":"google/gemma","name":"gemma","provider":"lmstudio","reasoning":false,"contextWindow":0}"#;
        let bare = r#"{"id":"o","name":"o","provider":"openai","reasoning":true}"#;
        let line = format!(
            r#"{{"id":"get_available_models","type":"response","success":true,"data":{{"models":[{own},{plain},{bare}]}}}}"#
        );
        assert!(!Pi.reads("not json", &mut all) && !Pi.reads(&line.replace('\n', ""), &mut all));
        let state = |m: &str| format!(r#"{{"id":"get_state","type":"response","data":{{"model":{m}}}}}"#);
        assert!(Pi.reads(&state(plain), &mut all));
        assert_eq!(all.usual, "lmstudio/google/gemma");
        let of = |i: usize| (all.models[i].id.as_str(), all.models[i].efforts.join(" "));
        assert_eq!(of(0), ("qwen/qwen4", "off low high xhigh".into()));
        assert_eq!(of(1), ("lmstudio/google/gemma", String::new()));
        assert_eq!(of(2), ("openai/o", "off minimal low medium high".into()));
        assert!(!format!("{all:?}").contains("127.0.0.1"));
        assert!(Pi.reads(&state(r#"{"id":"unknown","provider":"unknown"}"#), &mut all) && all.usual.is_empty());
    }
}
