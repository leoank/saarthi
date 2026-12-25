//! EXP-20261225-fwr6fy. Run from this folder: `cargo run --release`.

use std::str::FromStr;
use std::time::Instant;

use cedar_policy::*;
use serde_json::{Value, json};

const OLD: (&str, &str) = (
    include_str!("../../../../crates/hub/src/authz/saarthi.cedarschema"),
    include_str!("../../../../crates/hub/src/authz/default.cedar"),
);
const NEW: (&str, &str) = (include_str!("../new.cedarschema"), include_str!("../new.cedar"));

struct Hub {
    schema: Schema,
    policies: PolicySet,
    entities: Entities,
    auth: Authorizer,
}

fn r(kind: &str, id: &str) -> Value {
    json!({"__entity": {"type": format!("Saarthi::{kind}"), "id": id}})
}

fn e(kind: &str, id: &str, attrs: Value, parents: &[(&str, &str)]) -> Value {
    let parents: Vec<_> = parents.iter().map(|(k, i)| json!({"type": format!("Saarthi::{k}"), "id": i})).collect();
    json!({"uid": {"type": format!("Saarthi::{kind}"), "id": id}, "attrs": attrs, "parents": parents})
}

impl Hub {
    fn new((schema, policies): (&str, &str), entities: Vec<Value>) -> Self {
        let schema = Schema::from_str(schema).unwrap_or_else(|e| panic!("the schema: {e:?}"));
        let policies = PolicySet::from_str(policies).unwrap();
        let v = Validator::new(schema.clone()).validate(&policies, ValidationMode::Strict);
        assert!(v.validation_passed(), "{}", v.validation_errors().map(|e| e.to_string()).collect::<Vec<_>>().join("\n"));
        v.validation_warnings().for_each(|w| println!("warned: {w}"));
        let actions = Entities::from_entities(std::iter::empty(), Some(&schema)).unwrap();
        let entities = entities.iter().map(|e| Entity::from_json_value(e.clone(), Some(&schema)).unwrap());
        let entities = actions.upsert_entities(entities, Some(&schema)).unwrap();
        Self { schema, policies, entities, auth: Authorizer::new() }
    }

    fn one(&self, (pk, p): (&str, &str), action: &str, (rk, res): (&str, &str), context: &Value) -> bool {
        let id = |k: &str, i: &str| EntityUid::from_type_name_and_id(format!("Saarthi::{k}").parse().unwrap(), i.parse().unwrap());
        let action = id("Action", action);
        let Ok(context) = Context::from_json_value(context.clone(), Some((&self.schema, &action))) else { return false };
        let Ok(q) = Request::new(id(pk, p), action, id(rk, res), context, Some(&self.schema)) else { return false };
        self.auth.is_authorized(&q, &self.policies, &self.entities).decision() == Decision::Allow
    }

    /// Everybody it acts for has to be allowed: a session, the app that started it, and the person.
    fn chain(&self, who: &[(&str, &str)], action: &str, res: (&str, &str), context: &Value) -> bool {
        who.iter().all(|w| self.one(*w, action, res, context))
    }
}

/// The owner (an admin) with a phone; ana, a member, with a node of her own, one shared with her, an account and an app;
/// eve, a monitor. `new`: as the changed schema has them.
fn world(new: bool) -> Vec<Value> {
    let person = |n: &str, role: &str| e("Person", n, json!({"name": n}), &[("Role", role)]);
    let client = |n: &str, p: &str| e("Client", n, json!({"kind": "device"}), &[("Person", p)]);
    let node = |n: &str, p: &str, with: Value, app: Option<&str>| {
        let mut a = json!({"owner": r("Person", p), "shared_with": with});
        if let Some(app) = app {
            a["app"] = r("App", app);
        }
        e("Node", n, a, &[])
    };
    let mut grant = json!({"nodes": [r("Node", "n-ana")], "profiles": [r("Profile", "n-ana/")], "accounts": [r("Account", "ana's")], "terminal": false});
    if new {
        grant["bounds"] = json!(true);
        grant["extras"] = json!(false);
    }
    let mut all = vec![
        e("Role", "admin", json!({}), &[]), e("Role", "member", json!({}), &[]), e("Role", "monitor", json!({}), &[]),
        e("Hub", "hub", json!({}), &[]),
        person("ank", "admin"), person("ana", "member"), person("eve", "monitor"),
        client("phone", "ank"), client("ana-phone", "ana"), client("eve-tui", "eve"),
        node("n-ank", "ank", json!([]), None), node("n-shared", "ank", json!([r("Person", "ana")]), None), node("n-ana", "ana", json!([]), None),
        node("n-app", "ana", json!([]), Some("lessons")),
        e("Account", "ank's", json!({"owner": r("Person", "ank"), "shared_with": []}), &[]),
        e("Account", "ana's", json!({"owner": r("Person", "ana"), "shared_with": []}), &[]),
        e("Shell", "n-ank/1", json!({"node": r("Node", "n-ank")}), &[]), e("Shell", "n-ana/1", json!({"node": r("Node", "n-ana")}), &[]),
        e("App", "lessons", json!({"owner": r("Person", "ana"), "grant": grant}), &[]),
    ];
    for n in ["n-ank", "n-shared", "n-ana", "n-app"] {
        for (p, boxed) in [("", false), ("box", true)] {
            all.push(e("Profile", &format!("{n}/{p}"), json!({"node": r("Node", n), "sandboxed": boxed}), &[]));
        }
    }
    let mut session = |id: &str, node: &str, owner: &str, by: &str, app: Option<&str>, profile: &str, mode: &str, account: Option<&str>| {
        let mut a = json!({"node": r("Node", node), "owner": r("Person", owner), "launched_by": by});
        if let Some(app) = app {
            a["app"] = r("App", app);
        }
        let up = by.strip_prefix("session:");
        if new {
            a["profile"] = r("Profile", &format!("{node}/{profile}"));
            a["mode"] = json!(mode);
            if let Some(acc) = account {
                a["account"] = r("Account", acc);
            }
        }
        let mut s = e("Session", id, a, &up.filter(|_| new).map(|u| vec![("Session", u)]).unwrap_or_default());
        s["tags"] = json!({"project": "x"});
        all.push(s);
    };
    session("top", "n-ana", "ana", "client:ana-phone", None, "box", "manual", Some("ana's"));
    session("child", "n-ana", "ana", "session:top", None, "box", "manual", Some("ana's"));
    session("grandchild", "n-ana", "ana", "session:child", None, "box", "manual", Some("ana's"));
    session("beside", "n-ana", "ana", "client:ana-phone", None, "box", "manual", Some("ana's"));
    session("ank-top", "n-ank", "ank", "client:phone", None, "", "auto", None);
    session("app-top", "n-ana", "ana", "app:lessons", Some("lessons"), "", "auto", Some("ana's"));
    session("app-child", "n-ana", "ana", "session:app-top", Some("lessons"), "", "auto", Some("ana's"));
    all
}

fn start(node: &str, profile: &str, account: Option<&str>, mode: &str, depth: i64, live: i64) -> Value {
    let mut c = json!({"profile": r("Profile", &format!("{node}/{profile}")), "model": "", "mode": mode, "depth": depth, "live": live});
    if let Some(a) = account {
        c["account"] = r("Account", a);
    }
    c
}

fn main() {
    let (old, new) = (Hub::new(OLD, world(false)), Hub::new(NEW, world(true)));
    println!("P1 both sets fit their schemas in strict mode");

    // P4: whoever there is today is told what they are told today.
    let who = [("Client", "phone"), ("Client", "ana-phone"), ("Client", "eve-tui"), ("Person", "ana"), ("Person", "ank"), ("Person", "eve"), ("Node", "n-ana"), ("Node", "n-app"), ("App", "lessons")];
    let things = [("Hub", "hub"), ("Person", "ana"), ("Person", "ank"), ("Node", "n-ank"), ("Node", "n-shared"), ("Node", "n-ana"), ("Account", "ank's"), ("Account", "ana's"),
        ("Shell", "n-ank/1"), ("Shell", "n-ana/1"), ("Session", "top"), ("Session", "ank-top"), ("Session", "app-top")];
    let actions: Vec<String> = old.schema.actions().map(|a| a.id().unescaped().to_string()).collect();
    let (mut asked, mut yes, mut apps, mut other) = (0, 0, Vec::new(), 0);
    for w in who {
        for t in things {
            for a in &actions {
                let contexts: Vec<(Value, Value)> = match a.as_str() {
                    "Spawn" => [None, Some("ank's"), Some("ana's")].into_iter().flat_map(|acc| ["", "box"].map(|p| {
                        let (n, mut o) = (start(t.1, p, acc, "auto", 0, 0), start(t.1, p, acc, "auto", 0, 0));
                        ["mode", "depth", "live"].iter().for_each(|k| drop(o.as_object_mut().unwrap().remove(*k)));
                        (o, n)
                    })).collect(),
                    "Resume" | "SwitchAccount" | "SetDefaultAccount" => [json!({}), json!({"account": r("Account", "ank's")}), json!({"account": r("Account", "ana's")})].map(|c| (c.clone(), c)).into(),
                    _ => vec![(json!({}), json!({}))],
                };
                for (o, n) in contexts {
                    let (was, is) = (old.one(w, a, t, &o), new.one(w, a, t, &n));
                    asked += 1;
                    yes += was as u32;
                    if was != is && w.0 == "App" {
                        apps.push(format!("{a} on {}", t.1));
                    } else {
                        other += (was != is) as u32;
                    }
                }
            }
        }
    }
    println!("P4 {asked} requests of today's principals, {yes} allowed: {other} are decided otherwise; an app gains {apps:?}");

    // P1 to P3, as a table: the caller with whom it acts for, the act, the thing, what is right.
    let top: &[_] = &[("Session", "top"), ("Person", "ana")];
    let child: &[_] = &[("Session", "child"), ("Person", "ana")];
    let in_app: &[_] = &[("Session", "app-top"), ("App", "lessons"), ("Person", "ana")];
    let ank: &[_] = &[("Session", "ank-top"), ("Person", "ank")];
    let app: &[_] = &[("App", "lessons"), ("Person", "ana")];
    let (none, acc) = (json!({}), json!({"account": r("Account", "ana's")}));
    let same = |live, depth| start("n-ana", "box", Some("ana's"), "manual", depth, live);
    let cases: Vec<(&str, &[(&str, &str)], &str, (&str, &str), Value, bool)> = vec![
        ("itself, to read", top, "StreamSession", ("Session", "top"), none.clone(), true),
        ("its child", top, "StreamSession", ("Session", "child"), none.clone(), true),
        ("its child's child", top, "Prompt", ("Session", "grandchild"), none.clone(), true),
        ("the one above it", child, "StreamSession", ("Session", "top"), none.clone(), false),
        ("one beside it", top, "ViewSession", ("Session", "beside"), none.clone(), false),
        ("an admin's session, one of ana's", ank, "ViewSession", ("Session", "top"), none.clone(), false),
        ("to prompt itself", top, "Prompt", ("Session", "top"), none.clone(), false),
        ("to answer its own request", top, "Resolve", ("Session", "top"), none.clone(), false),
        ("to answer its child's", top, "Resolve", ("Session", "child"), none.clone(), false),
        ("to loosen its child's mode", top, "SetPermissionMode", ("Session", "child"), none.clone(), false),
        ("its child's account", top, "SwitchAccount", ("Session", "child"), acc.clone(), false),
        ("to kill its child", top, "Kill", ("Session", "child"), none.clone(), true),
        ("to delete it", top, "DeleteSession", ("Session", "child"), none.clone(), false),
        ("to label itself", top, "SetLabels", ("Session", "top"), none.clone(), true),
        ("to resume its child as it is", top, "Resume", ("Session", "child"), acc.clone(), true),
        ("to fork itself", top, "Resume", ("Session", "top"), acc.clone(), true),
        ("to resume it on another login", top, "Resume", ("Session", "child"), none.clone(), false),
        ("to start one like itself", top, "Spawn", ("Node", "n-ana"), same(0, 1), true),
        ("outside its box", top, "Spawn", ("Node", "n-ana"), start("n-ana", "", Some("ana's"), "manual", 1, 0), false),
        ("in a looser mode", top, "Spawn", ("Node", "n-ana"), start("n-ana", "box", Some("ana's"), "bypassPermissions", 1, 0), false),
        ("on the machine's login", top, "Spawn", ("Node", "n-ana"), start("n-ana", "box", None, "manual", 1, 0), false),
        ("on another machine", top, "Spawn", ("Node", "n-shared"), start("n-shared", "box", Some("ana's"), "manual", 1, 0), false),
        ("the ninth", top, "Spawn", ("Node", "n-ana"), same(8, 1), false),
        ("the fourth below", top, "Spawn", ("Node", "n-ana"), same(3, 4), false),
        ("a prompt after the harness's", top, "AddSystemPrompt", ("Node", "n-ana"), none.clone(), true),
        ("tools that run unasked", top, "AllowTools", ("Node", "n-ana"), none.clone(), false),
        ("servers lent", top, "LendServers", ("Node", "n-ana"), none.clone(), false),
        ("a terminal", ank, "Terminal", ("Node", "n-ank"), none.clone(), false),
        ("the hub's policies", ank, "ManagePolicies", ("Hub", "hub"), none.clone(), false),
        ("an invite", ank, "ManageClients", ("Person", "ank"), none.clone(), false),
        ("an app's session, its child", in_app, "Prompt", ("Session", "app-child"), none.clone(), true),
        ("and one like itself", in_app, "Spawn", ("Node", "n-ana"), start("n-ana", "", Some("ana's"), "auto", 1, 0), true),
        ("and a prompt after", in_app, "AddSystemPrompt", ("Node", "n-ana"), none.clone(), true),
        ("the app, its session's child", app, "Kill", ("Session", "app-child"), none.clone(), true),
        ("the app, ana's own session", app, "ViewSession", ("Session", "top"), none.clone(), false),
        ("the app, a node not granted", app, "Spawn", ("Node", "n-shared"), start("n-shared", "", Some("ana's"), "auto", 0, 0), false),
        ("the app, on its own node", app, "Spawn", ("Node", "n-app"), start("n-app", "box", None, "auto", 0, 0), true),
        ("the app, bounds", app, "AllowTools", ("Node", "n-ana"), none.clone(), true),
        ("the app, extras not granted", app, "LendServers", ("Node", "n-ana"), none.clone(), false),
        ("the app, a terminal", app, "Terminal", ("Node", "n-ana"), none.clone(), false),
        ("the app, the hub's audit", app, "ViewAudit", ("Hub", "hub"), none.clone(), false),
    ];
    let wrong: Vec<_> = cases.iter().filter(|(_, who, a, t, c, right)| new.chain(who, a, *t, c) != *right).map(|c| c.0).collect();
    println!("P1, P3 {} cases of sessions and apps, wrong: {wrong:?}", cases.len());

    // P2: a rule made for ana alone, later; and ana offboarded.
    let later = format!("{}\nforbid (principal in Saarthi::Person::\"ana\", action == Saarthi::Action::\"Spawn\", resource == Saarthi::Node::\"n-ana\");", NEW.1);
    let held = Hub::new((NEW.0, &later), world(true));
    let s = same(0, 1);
    let a = start("n-ana", "", Some("ana's"), "auto", 0, 0);
    println!("P2 ana may start nothing there: her session alone {}, with her asked {}; her app alone {}, with her asked {}",
        held.one(top[0], "Spawn", ("Node", "n-ana"), &s), held.chain(top, "Spawn", ("Node", "n-ana"), &s),
        held.one(app[0], "Spawn", ("Node", "n-ana"), &a), held.chain(app, "Spawn", ("Node", "n-ana"), &a));
    let given: Vec<Value> = world(true).into_iter().map(|mut e| {
        // The account that the app was granted goes to somebody else.
        if e["uid"]["id"] == "ana's" { e["attrs"]["owner"] = r("Person", "ank"); }
        e
    }).collect();
    let taken = Hub::new(NEW, given);
    println!("P2 ana loses the account she granted: her app alone {}, with her asked {}", taken.one(app[0], "Spawn", ("Node", "n-ana"), &a), taken.chain(app, "Spawn", ("Node", "n-ana"), &a));

    // P5.
    let mut many = world(true);
    let of = |id: String, up: Option<String>| {
        let up: Vec<(&str, &str)> = up.iter().map(|u| ("Session", u.as_str())).collect();
        e("Session", &id, json!({"node": r("Node", "n-ana"), "owner": r("Person", "ana"), "launched_by": "x", "app": r("App", "lessons"),
            "profile": r("Profile", "n-ana/"), "mode": "auto", "account": r("Account", "ana's")}), &up)
    };
    (0..9900).for_each(|i| many.push(of(format!("m{i}"), None)));
    (0..100).for_each(|i| many.push(of(format!("t{i}"), (i > 0).then(|| if i < 20 { format!("t{}", i - 1) } else { format!("t{}", i % 20) }))));
    let many = Hub::new(NEW, many);
    let acts = ["ViewSession", "Prompt", "Interrupt", "Kill", "Resume", "SessionAbout", "SetModel", "SetPermissionMode", "SwitchAccount", "StopTask", "SetLabels", "DeleteSession", "Ask"];
    for (name, who) in [("a client", &[("Client", "ana-phone")][..]), ("an app", app), ("a session of an app's", &[("Session", "t0"), ("App", "lessons"), ("Person", "ana")][..])] {
        let mut pages = Vec::new();
        for _ in 0..40 {
            let t = Instant::now();
            for i in 0..50 {
                for a in acts {
                    // Not cut short at the first refusal, for the worst there is.
                    let c = if matches!(a, "Resume" | "SwitchAccount") { &acc } else { &none };
                    who.iter().for_each(|w| {
                        std::hint::black_box(many.one(*w, a, ("Session", &format!("t{i}")), c));
                    });
                }
            }
            pages.push(t.elapsed().as_secs_f64() * 1e3);
        }
        pages.sort_by(f64::total_cmp);
        println!("P5 `can` of 50 sessions with 13 acts for {name}: {:.1} ms, {:.0} us a decision of {} requests", pages[20], pages[20] * 1e3 / 650.0, who.len());
    }
}
