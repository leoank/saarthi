// What syntect with the syntaxes of bat costs: how long it loads, which languages it has, how long files and hostile lines take.
#[cfg(not(feature = "with"))]
fn main() {
    println!("{}", std::env::args().count());
}
#[cfg(feature = "with")]
fn main() {
    use std::time::Instant;
    use syntect::parsing::{ParseState, ScopeStack};
    let t = Instant::now();
    let set = two_face::syntax::extra_newlines();
    println!("loaded {:?}, {} syntaxes", t.elapsed(), set.syntaxes().len());
    for name in "rust rs python py typescript tsx kotlin kt nix toml json yaml go sql markdown proto protobuf sh bash fish css html diff dockerfile lua zig swift c cpp java ruby cedar".split(' ') {
        print!("{name}:{} ", set.find_syntax_by_token(name).map_or("-", |s| &s.name));
    }
    println!();
    let time = |what: &str, lang: &str, text: &str| {
        let Some(syntax) = set.find_syntax_by_token(lang) else { return println!("{what}: no {lang}") };
        let t = Instant::now();
        let (mut state, mut stack, mut ops) = (ParseState::new(syntax), ScopeStack::new(), 0);
        let mut failed = 0;
        for line in text.split_inclusive('\n') {
            match state.parse_line(line, &set) {
                Ok(all) => all.iter().for_each(|(_, op)| { ops += 1; let _ = stack.apply(op); }),
                Err(_) => failed += 1,
            }
        }
        println!("{what}: {:?} for {} lines, {} letters, {ops} scopes, {failed} failed", t.elapsed(), text.lines().count(), text.len());
    };
    for f in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&f).unwrap();
        let head: String = text.split_inclusive('\n').take(200).collect();
        let lang = f.rsplit('.').next().unwrap().to_string();
        time(&format!("{f} first"), &lang, &head);
        time(&format!("{f} again"), &lang, &head);
    }
    for n in [2_000, 20_000, 100_000] {
        for (lang, unit) in [("rs", "a"), ("rs", "a::<"), ("js", "a=(b,"), ("py", "'\\"), ("json", "[{\"a\":"), ("html", "<a b=\""), ("kt", "((")] {
            time(&format!("one line of {n} of {unit:?}"), lang, &unit.repeat(n / unit.len()));
        }
    }
}
