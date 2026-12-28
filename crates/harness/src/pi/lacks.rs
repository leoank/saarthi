//! What Pi says when it has no login or does not know a model ([[EXP-20261228-0230a4]], H7), for whoever is not at a terminal where
//! `/login` could be typed. In a sandbox the reason is mostly the sandbox: it has nothing of the person's own but what the profile
//! names.

use crate::Boxed;

/// The sandbox, for as long as the session runs.
#[derive(Debug, Clone)]
pub(super) struct Held {
    profile: String,
    files: Vec<String>,
    reach: &'static str,
}

impl From<Boxed<'_>> for Held {
    fn from(b: Boxed) -> Self {
        Self { profile: b.profile.into(), files: b.files.to_vec(), reach: b.reach }
    }
}

/// What is so where Pi says `said`, or nothing when its own words are the best there are.
pub(super) fn told(said: &str, held: Option<&Held>) -> Option<String> {
    let keyless = said.contains("No API key found");
    let unknown = said.contains("Model \"")
        && ["is ambiguous across providers", "not found"].iter().any(|words| said.contains(words));
    let Some(held) = held else {
        let first = said.lines().next().unwrap_or_default();
        return keyless
            .then(|| format!("{first} Log in on that machine: run `pi` in a terminal there, and type /login."));
    };
    if said.starts_with("Connection error") {
        let said = said.trim_end_matches('.');
        return Some(format!(
            "{said}. The sandbox `{}` {}, and never the machine that it is on.",
            held.profile, held.reach
        ));
    }
    let has = |file: &str| held.files.iter().any(|f| f == file);
    if !(keyless && !has("auth.json") || unknown && !has("models.json")) {
        return None;
    }
    let what = match held.files.as_slice() {
        [] => "nothing of it: neither its logins and keys nor the models of its models.json".to_string(),
        some => format!("no more of it than {}", some.join(", ")),
    };
    Some(format!(
        "Pi {} here. That is in the machine's own Pi, and the sandbox `{}` has {what}. Start the session without a sandbox, or \
         name what it may have in `pi_files` of the profile. A model that the machine itself serves is out of reach of every \
         sandbox, but as an account of the hub's: start it under that one, if there is one.",
        if keyless { "has no login for this model" } else { "does not know this model" },
        held.profile,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNKNOWN: &str = "Error: Model \"own/x\" not found. Use --list-models to see available models.\nWarning: No models \
                           available. Use /login to";
    const AMBIGUOUS: &str =
        "Error: Model \"q/x\" is ambiguous across providers: a/q/x, b/q/x. No matching provider is authenticated.";
    const KEYLESS: &str =
        "No API key found for openai.\n\nUse /login to log into a provider via OAuth or API key. See:\n  /x.md";

    fn held(files: &[&str]) -> Held {
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        Boxed { profile: "box", files: &files, reach: "reaches no host at all" }.into()
    }

    #[test]
    fn what_a_sandbox_lacks_is_said_of_the_sandbox_and_not_of_a_login() {
        for said in [UNKNOWN, AMBIGUOUS, KEYLESS] {
            let now = told(said, Some(&held(&[]))).unwrap();
            assert!(now.contains("the sandbox `box` has nothing of it") && !now.contains("/login"), "{now}");
            assert!(now.contains("without a sandbox") && now.contains("`pi_files`"), "{now}");
        }
        // It has the one and lacks the other.
        let some = held(&["models.json"]);
        assert!(told(KEYLESS, Some(&some)).unwrap().contains("no more of it than models.json"));
        assert_eq!(told(UNKNOWN, Some(&some)), None, "then the name is wrong, and Pi says so best");
        assert_eq!(told(KEYLESS, Some(&held(&["auth.json"]))), None);
        let gone = told("Connection error.: getaddrinfo ENOTFOUND api.openai.com", Some(&some)).unwrap();
        assert!(
            gone.contains("ENOTFOUND api.openai.com. The sandbox `box` reaches no host at all, and never"),
            "{gone}"
        );
        assert_eq!(told("429 stand-in says 429", Some(&some)), None);
    }

    #[test]
    fn on_the_host_it_is_said_where_to_log_in() {
        let now = told(KEYLESS, None).unwrap();
        assert_eq!(
            now,
            "No API key found for openai. Log in on that machine: run `pi` in a terminal there, and type /login."
        );
        assert_eq!((told(UNKNOWN, None), told("Connection error.", None)), (None, None));
    }
}
