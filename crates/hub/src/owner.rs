//! What the hub's first person is called. Every row of theirs has the name, so another one is written into all of them, once,
//! before anything is read.

use anyhow::{Result, bail};
use sqlx::{AssertSqlSafe, SqliteConnection};

use crate::authz::OWNER;
use crate::db::Db;

/// Where a person is named by the name alone.
const NAMES: [(&str, &str); 11] = [
    ("tokens", "person"),
    ("accounts", "person"),
    ("passkeys", "person"),
    ("enrolments", "person"),
    ("admin_sessions", "person"),
    ("invites", "person"),
    ("apps", "person"),
    ("begun", "person"),
    ("shares", "person"),
    ("rules", "person"),
    ("label_sources", "person"),
];

/// Where it is said who did something: a person as `Saarthi::Person::"ana"`, and in the older ones by the name alone, as a
/// client is too.
const BY: [(&str, &str); 20] = [
    ("people", "created_by"),
    ("people", "offboarded_by"),
    ("tokens", "created_by"),
    ("tokens", "revoked_by"),
    ("accounts", "added_by"),
    ("accounts", "revoked_by"),
    ("enrolments", "created_by"),
    ("invites", "created_by"),
    ("apps", "granted_by"),
    ("shares", "by"),
    ("refusals", "principal"),
    ("policies", "updated_by"),
    ("label_rules", "set_by"),
    ("rules", "set_by"),
    ("drafts", "updated_by"),
    ("quotas", "set_by"),
    ("requests", "by"),
    ("requests", "asked_by"),
    ("activity", "principal"),
    ("calls", "principal"),
];

/// And where a person's name is in what is written: the policies and what they refused, and by a prefix.
const WITHIN: [(&str, &str); 3] = [("policies", "text"), ("refusals", "resource"), ("refusals", "reason")];
const PREFIXED: [(&str, &str, &str); 7] = [
    ("quotas", "client", "person:"),
    ("drafts", "session_id", "new:"),
    ("sessions", "launched_by", "person:"),
    ("launches", "launched_by", "person:"),
    ("spenders", "launched_by", "person:"),
    ("begun", "launcher", "person:"),
    ("label_sources", "by", "person:"),
];

fn principal(name: &str) -> String {
    format!("Saarthi::Person::\"{name}\"")
}

/// The names in it are the ones above, and nobody's to say.
async fn write(c: &mut SqliteConnection, sql: &str, was: &str, is: &str) -> Result<()> {
    sqlx::query(AssertSqlSafe(sql.to_string())).bind(was).bind(is).execute(c).await?;
    Ok(())
}

/// The owner's name on the record, once it is `asked`, or the one it has when nothing is asked; and the one before.
pub(crate) async fn named(db: &Db, asked: Option<&str>) -> Result<(String, String)> {
    let mut tx = db.pool.begin_with("BEGIN IMMEDIATE").await?;
    let known: Option<(String, String)> =
        sqlx::query_as("SELECT name, was FROM owner").fetch_optional(&mut *tx).await?;
    let (now, was) = known.unwrap_or_else(|| (OWNER.into(), OWNER.into()));
    let Some(name) = asked.filter(|name| *name != now) else { return Ok((now, was)) };
    if !crate::people::valid_name(name) {
        bail!("--owner {name:?}: a name is letters, digits, - and _ only");
    }
    if sqlx::query("SELECT 1 FROM people WHERE name = ?1").bind(name).fetch_optional(&mut *tx).await?.is_some() {
        bail!(
            "--owner {name}: there is, or was, somebody of that name on this hub, and what is theirs would be the owner's. \
             The owner is {now}: start it so, or take another name"
        );
    }
    let (was_said, is_said) = (principal(&now), principal(name));
    for (table, column) in NAMES {
        let sql = format!("UPDATE {table} SET {column} = ?2 WHERE {column} = ?1");
        write(&mut tx, &sql, &now, name).await?;
    }
    // A client may be called as the owner is: what is said by the name alone is the client's then.
    let client = "SELECT EXISTS (SELECT 1 FROM tokens WHERE kind = 'client' AND name = ?1)";
    let client: bool = sqlx::query_scalar(client).bind(&now).fetch_one(&mut *tx).await?;
    for (table, column) in BY {
        let sql = format!("UPDATE {table} SET {column} = ?2 WHERE {column} = ?1");
        write(&mut tx, &sql, &was_said, &is_said).await?;
        if !client {
            write(&mut tx, &sql, &now, name).await?;
        }
    }
    for (table, column) in WITHIN {
        let sql = format!("UPDATE {table} SET {column} = replace({column}, ?1, ?2) WHERE instr({column}, ?1) > 0");
        write(&mut tx, &sql, &was_said, &is_said).await?;
    }
    for (table, column, prefix) in PREFIXED {
        let sql = format!("UPDATE {table} SET {column} = ?2 WHERE {column} = ?1");
        let (was, is) = (format!("{prefix}{now}"), format!("{prefix}{name}"));
        write(&mut tx, &sql, &was, &is).await?;
    }
    sqlx::query("INSERT OR REPLACE INTO owner (one, name, was) VALUES (1, ?1, ?2)")
        .bind(name)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    tracing::info!(was = %now, is = %name, "the owner has another name, in all that is theirs");
    Ok((name.into(), now))
}

/// Refuses a policies file that still names the owner as they were called: what it says of them would hold nobody.
pub(crate) fn is_not_named(text: &str, source: &str, was: &str) -> Result<()> {
    let old = principal(was);
    if let Some(n) = text.lines().position(|line| !line.trim_start().starts_with("//") && line.contains(&old)) {
        bail!("{source}, line {}: the owner is not called {was} any more, and this policy names them so", n + 1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::config::Config;
    use crate::node_service::Hub;
    use crate::people::{self, Kind};
    use crate::tokens::Tokens;
    use crate::who::Who;

    /// Every column that says a person, a client or who did something is renamed, or is one of those that never have one.
    /// A migration that adds one has to say which it is.
    #[tokio::test]
    async fn every_column_that_may_name_a_person_is_looked_at() {
        const NEVER: [&str; 5] =
            ["push_endpoints.client", "asked.client", "asked_hash.client", "invites.by_token", "sessions.parent_id"];
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let there: Vec<(String, String)> = sqlx::query_as(
            "SELECT m.name, c.name FROM sqlite_master m JOIN pragma_table_info(m.name) c WHERE m.type = 'table'
             AND (c.name IN ('person', 'by', 'by_token', 'principal', 'client', 'launcher') OR c.name LIKE '%\\_by' ESCAPE '\\')",
        )
        .fetch_all(&db.pool)
        .await
        .unwrap();
        let there: BTreeSet<String> = there.into_iter().map(|(t, c)| format!("{t}.{c}")).collect();
        let prefixed = PREFIXED.map(|(table, column, _)| (table, column));
        let known = NAMES.iter().chain(&BY).chain(&prefixed);
        let known: BTreeSet<String> = known.map(|(t, c)| format!("{t}.{c}")).collect();
        assert_eq!(there.difference(&known).filter(|c| !NEVER.contains(&c.as_str())).collect::<Vec<_>>(), [""; 0]);
    }

    /// A hub in use goes on under the owner's own name: with their passkey and sign-in, what they revoked and the policies.
    #[tokio::test]
    async fn an_owner_who_gets_a_name_keeps_all_that_is_theirs() {
        let dir = tempfile::tempdir().unwrap();
        let file = || Tokens::parse("phone t-phone\nlost t-lost\n").unwrap();
        let build = async |owner: Option<&str>, policies: Option<&str>| {
            let cfg = Config::new(dir.path().join("hub.db"), Tokens::parse("mac t-mac\n").unwrap(), file());
            let policies = policies.map(|p| (format!("{}\n{p}", crate::authz::DEFAULT_POLICIES), "its.cedar".into()));
            Hub::build(Config { owner: owner.map(Into::into), policies, ..cfg }).await
        };
        let hub = build(None, None).await.unwrap();
        let owner = Who::Person(OWNER.into());
        people::onboard(&hub, "ana", "member", &owner.recorded()).await.unwrap();
        people::add_token(&hub, Kind::Client, "laptop", OWNER, "", "", &owner.recorded()).await.unwrap();
        let lost = hub.client_tokens.holders().into_iter().find(|(_, h)| h.name == "lost").unwrap().1.id;
        people::revoke_token(&hub, &lost, false, &owner.recorded()).await.unwrap();
        for sql in [
            "INSERT INTO passkeys VALUES ('k', 'owner', 'u', '{}', 1, NULL)",
            "INSERT INTO drafts VALUES ('', 'new:owner', 'half', 1, 'owner')",
        ] {
            sqlx::query(sql).execute(&hub.db.pool).await.unwrap();
        }
        let no = r#"forbid (principal == Saarthi::Person::"owner", action == Saarthi::Action::"ViewAudit", resource);"#;
        hub.store_policy("no", no, "phone").await.unwrap();

        for name in [Some("ana"), Some("a b")] {
            assert!(build(name, None).await.is_err(), "{name:?}");
        }
        let hub = build(Some("ank"), None).await.unwrap();
        let ank = Who::Person("ank".into());
        assert!(hub.authz.is_person("ank") && !hub.authz.is_person(OWNER) && hub.authz.is_admin("phone"));
        let held: Vec<_> = hub.client_tokens.holders().into_iter().map(|(_, h)| (h.name, h.person)).collect();
        assert!(held.iter().all(|(name, person)| person == "ank" && name != "lost") && held.len() == 2, "{held:?}");
        assert_eq!(hub.authz.owner_of("node:mac"), "ank");
        let may = |who: &Who| hub.authz.allows(who, "ViewAudit", crate::authz::Res::Hub, serde_json::json!({}));
        assert!(!may(&ank) && may(&Who::client("phone", "ank")));
        assert_eq!(hub.db.draft(&crate::drafts::key("", "", "ank"), "", "").await.unwrap().text, "half");
        let all = people::people(&hub).await.unwrap();
        assert!(all[0].owner && all[0].name == "ank" && all[0].passkeys == 1);
        assert_eq!(all[1].created_by, ank.recorded());
        // Nothing has the old name, in no column of any table but the one that says that it was so.
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT IN ('owner', '_sqlx_migrations')",
        )
        .fetch_all(&hub.db.pool)
        .await
        .unwrap();
        for table in tables {
            let columns: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?1)")
                .bind(&table)
                .fetch_all(&hub.db.pool)
                .await
                .unwrap();
            for c in columns {
                let sql = format!(
                    "SELECT count(*) FROM \"{table}\" WHERE \"{c}\" = 'owner' OR instr(\"{c}\", '\"owner\"') > 0 OR \"{c}\" LIKE '%:owner'"
                );
                let n: i64 = sqlx::query_scalar(AssertSqlSafe(sql)).fetch_one(&hub.db.pool).await.unwrap();
                assert_eq!(n, 0, "{table}.{c}");
            }
        }
        // It goes on so without being told again, and a file that names them as they were is refused, with its line.
        assert_eq!(build(None, None).await.unwrap().authz.owner(), "ank");
        let e = format!("{:#}", build(None, Some(no)).await.err().unwrap());
        assert!(e.contains("its.cedar, line ") && e.contains("not called owner any more"), "{e}");
        assert_eq!(build(Some(OWNER), Some(no)).await.unwrap().authz.owner(), OWNER);
    }
}
