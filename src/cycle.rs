//! Repeated presses of one key walk through several targets (waiting agents,
//! PRs that need me): each press moves to the one after the last, wrapping.

/// The item after the one whose `id` is `last` (wrapping around), or the
/// first one when `last` is gone from the list.
pub fn next_after<'a, T: ?Sized>(
    items: &[&'a T],
    last: Option<&str>,
    id: impl Fn(&T) -> &str,
) -> Option<&'a T> {
    let after_last = last
        .and_then(|last| items.iter().position(|item| id(item) == last))
        .map_or(0, |i| i + 1);
    items.get(after_last % items.len().max(1)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next<'a>(items: &[&'a str], last: Option<&str>) -> Option<&'a str> {
        next_after(items, last, |s| s)
    }

    #[test]
    fn empty_has_no_next() {
        assert_eq!(next(&[], Some("a")), None);
    }

    #[test]
    fn walks_and_wraps() {
        let items = ["a", "b"];
        assert_eq!(next(&items, None), Some("a"));
        assert_eq!(next(&items, Some("a")), Some("b"));
        assert_eq!(next(&items, Some("b")), Some("a"));
        assert_eq!(next(&items, Some("gone")), Some("a"));
    }
}
