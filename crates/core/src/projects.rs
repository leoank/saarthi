//! The project a session is filed under: its `project` label (ADR-0088). Which there are, and which is
//! likely for a folder, for the clients to ask by when a session has none.

use std::collections::HashSet;

use crate::SessionInfo;
use crate::format::short_path;
use crate::lists::{repo_of, session_repo};

/// The label's key.
pub const PROJECT: &str = "project";

/// The project a session is filed under; empty for none.
#[uniffi::export]
pub fn project_of(session: &SessionInfo) -> String {
    session.labels.get(PROJECT).cloned().unwrap_or_default()
}

/// A project to pick for a folder.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProjectChoice {
    pub name: String,
    /// No session is filed under it yet: the folder's own name, proposed.
    pub new: bool,
}

/// The project a session in `cwd` on `node_id` is likely of: that of the last session in the same folder
/// there, else in the folder of that path on another machine, else in the same repository.
#[uniffi::export]
pub fn likely_project(node_id: &str, cwd: &str, git_branch: &str, sessions: &[SessionInfo]) -> Option<String> {
    let cwd = cwd.trim_end_matches('/');
    let path = short_path(cwd);
    let said = repo_there(node_id, cwd, sessions);
    let repo = said.clone().unwrap_or_else(|| session_repo(cwd, git_branch));
    // Two that are known are told by their names, and else a folder's says it.
    let same = |s: &SessionInfo| match (&said, s.remote.is_empty()) {
        (Some(_), false) => s.remote == repo,
        _ => {
            let last = |name: &str| name.rsplit('/').next().unwrap_or_default().to_string();
            !repo.is_empty() && last(&repo_of(s)) == last(&repo)
        }
    };
    let near = |s: &SessionInfo| match s.cwd.trim_end_matches('/') {
        c if c == cwd && s.node_id == node_id => 3,
        c if short_path(c) == path => 2,
        _ if same(s) => 1,
        _ => 0,
    };
    let filed = sessions.iter().filter(|s| !project_of(s).is_empty());
    let nearest = filed.map(|s| ((near(s), s.started_ms), s)).filter(|((near, _), _)| *near > 0);
    nearest.max_by_key(|(k, _)| *k).map(|(_, s)| project_of(s))
}

/// The repository that a folder is a checkout of, as a session that began there says.
fn repo_there(node_id: &str, cwd: &str, sessions: &[SessionInfo]) -> Option<String> {
    let there = |s: &&SessionInfo| s.node_id == node_id && s.cwd.trim_end_matches('/') == cwd && !s.remote.is_empty();
    sessions.iter().find(there).map(|s| s.remote.clone())
}

/// The projects to pick from for a session in `cwd` on `node_id`: the likely one first, or where none is,
/// one called as the repository; then those of `sessions`, the last used first; then the rest of `known`,
/// which are the keys of the hub's statistics by `label:project`.
#[uniffi::export]
pub fn project_choices(
    node_id: &str,
    cwd: &str,
    git_branch: &str,
    sessions: &[SessionInfo],
    known: &[String],
) -> Vec<ProjectChoice> {
    let mut used: Vec<(i64, String)> = sessions.iter().map(|s| (s.started_ms, project_of(s))).collect();
    used.sort_by(|a, b| b.cmp(a));
    let mut rest = known.to_vec();
    rest.sort();
    let there: Vec<String> = used.into_iter().map(|(_, p)| p).chain(rest).filter(|p| !p.is_empty()).collect();
    let first = likely_project(node_id, cwd, git_branch, sessions).unwrap_or_else(|| {
        let there = repo_there(node_id, cwd.trim_end_matches('/'), sessions);
        there.map_or_else(|| session_repo(cwd, git_branch), |repo| repo.rsplit('/').next().unwrap_or_default().into())
    });
    let mut seen = HashSet::new();
    std::iter::once(first)
        .filter(|p| !p.is_empty())
        .map(|name| ProjectChoice { new: !there.contains(&name), name })
        .chain(there.iter().map(|p| ProjectChoice { name: p.clone(), new: false }))
        .filter(|c| seen.insert(c.name.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(node: &str, cwd: &str, started_ms: i64, project: &str) -> SessionInfo {
        let labels = if project.is_empty() { vec![] } else { vec![(PROJECT.to_string(), project.to_string())] };
        SessionInfo {
            node_id: node.into(),
            cwd: cwd.into(),
            started_ms,
            labels: labels.into_iter().collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_likely_project_is_the_nearest_folders_last_one() {
        let all = [
            session("mac", "/Users/ank/w/app", 1, "app"),
            session("mac", "/Users/ank/w/app", 5, "app-two"),
            session("linux", "/home/ank/w/app", 9, "elsewhere"),
            session("mac", "/Users/ank/w/app", 20, ""),
        ];
        let likely = |node, cwd| likely_project(node, cwd, "", &all);
        assert_eq!(likely("mac", "/Users/ank/w/app/").as_deref(), Some("app-two"));
        assert_eq!(likely("other", "/home/ank/w/app").as_deref(), Some("elsewhere"), "the same path under a home");
        assert_eq!(likely("mac", "/srv/app").as_deref(), Some("elsewhere"), "the same repository's last");
        assert_eq!(likely("mac", "/srv/new"), None);
        // A worktree elsewhere is of what its repository is of, and a folder called alike in another is not.
        let of = |s: SessionInfo, remote: &str| SessionInfo { remote: remote.into(), ..s };
        let all = [
            of(session("mac", "/w/app", 1, "parcel"), "h/some/app"),
            of(session("mac", "/x/fix-7", 2, ""), "h/some/app"),
            of(session("mac", "/y/app", 3, ""), "h/their/app"),
        ];
        assert_eq!(likely_project("mac", "/x/fix-7", "", &all).as_deref(), Some("parcel"));
        assert_eq!(likely_project("mac", "/y/app", "", &all), None);
        assert_eq!(project_choices("mac", "/y/app", "", &all, &[])[0].name, "app");
    }

    #[test]
    fn the_choices_begin_with_the_likely_one_and_have_each_project_once() {
        let all = [session("mac", "/w/a", 1, "a"), session("mac", "/w/b", 2, "b")];
        let known = ["zeta".to_string(), "a".into(), String::new(), "beta".into()];
        let names = |cwd| -> Vec<(String, bool)> {
            project_choices("mac", cwd, "", &all, &known).into_iter().map(|c| (c.name, c.new)).collect()
        };
        let old = |names: &[&str]| names.iter().map(|n| (n.to_string(), false)).collect::<Vec<_>>();
        assert_eq!(names("/w/a"), old(&["a", "b", "beta", "zeta"]));
        assert_eq!(names("/w/zeta"), old(&["zeta", "b", "a", "beta"]), "a folder called as a project");
        assert_eq!(names("/w/fresh")[0], ("fresh".to_string(), true));
    }
}
