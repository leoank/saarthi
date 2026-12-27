//! What a sample of the machine's health leaves open. In a process of its own, as others that look at programs open the same files.
#![cfg(target_os = "linux")]

#[test]
fn a_sample_keeps_no_file_of_any_program_open() {
    let mut sampler = saarthi_node::health::Sampler::new("/".into(), None);
    let sample = sampler.sample();
    assert!(sample.metrics.iter().any(|m| m.name == "claude.processes"));
    let open = std::fs::read_dir("/proc/self/fd").unwrap().flatten();
    let kept: Vec<_> =
        open.filter_map(|f| std::fs::read_link(f.path()).ok()).filter(|to| to.ends_with("stat")).collect();
    assert!(kept.is_empty(), "{kept:?}");
}
