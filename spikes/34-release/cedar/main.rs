//! EXP-20261225-cyez13: what Cedar says of the hub's first entity with this libc, with the stack it sees left: on the main
//! thread, there under a frame of 40 KB, as the hub's `main` has more than one of, and on a thread of its own. An example of the hub's crate, put there by portable.nix.
use std::error::Error;

fn try_it(when: &str) {
    println!("{when}: left {:?}", stacker::remaining_stack());
    let (schema, _) = cedar_policy::Schema::from_cedarschema_str(saarthi_hub::authz::SCHEMA).unwrap();
    let e = serde_json::json!({"uid": {"type": "Saarthi::Person", "id": "owner"}, "attrs": {"name": "owner"}, "parents": [{"type": "Saarthi::Role", "id": "admin"}]});
    let Err(e) = cedar_policy::Entity::from_json_value(e, Some(&schema)) else { return println!("  parsed") };
    println!("  {e}");
    let mut s = e.source();
    while let Some(x) = s {
        println!("  because {x}");
        s = x.source();
    }
}

#[inline(never)]
fn deeper(when: &str) {
    let frame = std::hint::black_box([0u8; 40 << 10]);
    try_it(when);
    std::hint::black_box(&frame);
}

fn main() {
    try_it("main");
    deeper("main, 40 KB deeper");
    std::thread::spawn(|| deeper("a thread")).join().unwrap();
}
