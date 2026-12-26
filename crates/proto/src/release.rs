//! Which of a node and its hub is the older. Two of one minor version apart talk to each other: what the newer one
//! says that the older does not know is passed over, or refused, and never ends the link.

/// Who is to be upgraded, when `hub` and `node` are of two releases of which one brought something new.
pub fn behind(hub: &str, node: &str) -> Option<&'static str> {
    let of = |version: &str| {
        let mut parts = version.split(['.', '-']).map(|p| p.parse::<u32>().ok());
        Some((parts.next()??, parts.next()??))
    };
    let (of_hub, of_node) = (of(hub)?, of(node)?);
    match of_hub.cmp(&of_node) {
        std::cmp::Ordering::Less => Some("the hub"),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some("saarthi-node on this machine"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_older_of_two_minor_versions_is_the_one_to_upgrade() {
        assert_eq!(behind("0.30.2", "0.31.0"), Some("the hub"));
        assert_eq!(behind("0.31.0-dev", "0.30.9"), Some("saarthi-node on this machine"));
        assert_eq!(behind("0.30.0-dev", "0.30.1"), None);
        assert_eq!(behind("", "0.30.1"), None);
    }
}
