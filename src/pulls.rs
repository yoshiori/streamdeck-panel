//! Pull requests waiting for my review: open, not drafts, my review requested
//! directly (not through a team), and opened by a person. Bots' dependency
//! updates are left out; they are many and never urgent.
use anyhow::Context;
use serde::Deserialize;

use crate::light::Light;

/// `gh api graphql -f query=...`: every open PR, in any org, that asks me for
/// a review. 50 is far more than ever wait at once.
pub const QUERY: &str = "query { search(query: \"is:pr is:open draft:false archived:false user-review-requested:@me\", type: ISSUE, first: 50) { nodes { ... on PullRequest { url author { __typename } } } } }";

/// GitHub's GraphQL type for app accounts such as renovate and dependabot.
const BOT_TYPE: &str = "Bot";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pull {
    pub url: String,
}

#[derive(Deserialize)]
struct Response {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    search: Search,
}

#[derive(Deserialize)]
struct Search {
    nodes: Vec<Node>,
}

/// A search hit. Hits that are not pull requests come back as `{}`, so every
/// field defaults and an empty `url` marks them.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Node {
    url: String,
    /// `None` when the author's account was deleted ("ghost").
    author: Option<Author>,
}

#[derive(Deserialize)]
struct Author {
    #[serde(rename = "__typename")]
    typename: String,
}

/// The review requests from people, in GitHub's order.
pub fn parse_pulls(json: &str) -> anyhow::Result<Vec<Pull>> {
    let response: Response = serde_json::from_str(json)
        .context("GitHub's search for PRs awaiting my review returned unexpected output")?;
    Ok(response
        .data
        .search
        .nodes
        .into_iter()
        .filter(|node| !node.url.is_empty())
        .filter(|node| !node.author.as_ref().is_some_and(|a| a.typename == BOT_TYPE))
        .map(|node| Pull { url: node.url })
        .collect())
}

/// The part of the browser window's title that identifies this PR's page.
/// GitHub titles it "<title> by <author> · Pull Request #<n> · <owner>/<repo>";
/// only the end is fixed, since the PR title can change.
pub fn window_title_part(url: &str) -> Option<String> {
    let path = url.strip_prefix("https://github.com/")?;
    let mut parts = path.split('/');
    let (Some(owner), Some(repo), Some("pull"), Some(number), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return None;
    };
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("Pull Request #{number} · {owner}/{repo}"))
}

pub fn light(pulls: &[Pull]) -> Light {
    if pulls.is_empty() {
        Light::Clear
    } else {
        Light::ReviewRequested
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pull(url: &str) -> Pull {
        Pull { url: url.into() }
    }

    #[test]
    fn keeps_requests_from_people_and_skips_bots_and_non_pull_nodes() {
        let response = r#"{"data":{"search":{"nodes":[
            {"url":"https://github.com/org/app/pull/1","author":{"__typename":"User"}},
            {"url":"https://github.com/org/app/pull/2","author":{"__typename":"Bot"}},
            {"url":"https://github.com/org/app/pull/3","author":null},
            {}
        ]}}}"#;
        assert_eq!(
            parse_pulls(response).unwrap(),
            [
                pull("https://github.com/org/app/pull/1"),
                pull("https://github.com/org/app/pull/3"),
            ]
        );
    }

    #[test]
    fn the_query_asks_only_for_my_own_review_requests_on_ready_pulls() {
        assert!(QUERY.contains("user-review-requested:@me"));
        assert!(QUERY.contains("draft:false"));
        assert!(QUERY.contains("__typename"));
    }

    #[test]
    fn broken_output_is_an_error() {
        let err = parse_pulls("gh: Bad credentials").unwrap_err();
        assert!(format!("{err:#}").contains("GitHub"), "{err:#}");
    }

    #[test]
    fn lights_while_any_review_waits() {
        assert_eq!(light(&[]), Light::Clear);
        assert_eq!(
            light(&[pull("https://github.com/org/app/pull/1")]),
            Light::ReviewRequested
        );
    }

    #[test]
    fn window_title_names_the_pull_and_its_repository() {
        assert_eq!(
            window_title_part("https://github.com/org/app/pull/12").as_deref(),
            Some("Pull Request #12 · org/app")
        );
    }

    #[test]
    fn non_pull_urls_have_no_window_title() {
        assert_eq!(
            window_title_part("https://github.com/org/app/issues/12"),
            None
        );
        assert_eq!(window_title_part("https://github.com/org/app/pull/x"), None);
        assert_eq!(
            window_title_part("https://example.com/org/app/pull/12"),
            None
        );
        assert_eq!(
            window_title_part("https://github.com/org/app/pull/12/files"),
            None
        );
    }
}
