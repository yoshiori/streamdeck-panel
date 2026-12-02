//! My open pull requests (work and personal, one GitHub search) and which of
//! them need me now: CI failed, changes were requested, or it is ready to merge.
use anyhow::Context;
use serde::Deserialize;

use crate::light::Light;

/// `gh api graphql -f query=...`: every open PR I authored, in any org.
/// 50 is far more than I keep open at once.
pub const QUERY: &str = "query { search(query: \"is:pr is:open author:@me archived:false\", type: ISSUE, first: 50) { nodes { ... on PullRequest { url isDraft reviewDecision mergeable autoMergeRequest { enabledAt } commits(last: 1) { nodes { commit { statusCheckRollup { state } } } } } } } }";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pull {
    pub url: String,
    pub draft: bool,
    /// `APPROVED`, `CHANGES_REQUESTED`, `REVIEW_REQUIRED`, or `None` when the
    /// repository requires no review.
    pub review: Option<String>,
    /// `MERGEABLE`, `CONFLICTING` or `UNKNOWN` (GitHub has not computed it yet).
    pub mergeable: String,
    /// Auto-merge is on, so GitHub merges it without me.
    pub auto_merge: bool,
    /// The head commit's combined CI state (`SUCCESS`, `FAILURE`, `ERROR`,
    /// `PENDING`, `EXPECTED`), or `None` when it has no checks.
    pub checks: Option<String>,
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
#[serde(default, rename_all = "camelCase")]
struct Node {
    url: String,
    is_draft: bool,
    review_decision: Option<String>,
    mergeable: String,
    auto_merge_request: Option<serde_json::Value>,
    commits: Commits,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Commits {
    nodes: Vec<CommitNode>,
}

#[derive(Deserialize)]
struct CommitNode {
    commit: Commit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commit {
    status_check_rollup: Option<Rollup>,
}

#[derive(Deserialize)]
struct Rollup {
    state: String,
}

pub fn parse_pulls(json: &str) -> anyhow::Result<Vec<Pull>> {
    let response: Response = serde_json::from_str(json)
        .context("GitHub's search for my open PRs returned unexpected output")?;
    Ok(response
        .data
        .search
        .nodes
        .into_iter()
        .filter(|node| !node.url.is_empty())
        .map(|node| Pull {
            url: node.url,
            draft: node.is_draft,
            review: node.review_decision,
            mergeable: node.mergeable,
            auto_merge: node.auto_merge_request.is_some(),
            checks: node
                .commits
                .nodes
                .into_iter()
                .next()
                .and_then(|n| n.commit.status_check_rollup)
                .map(|r| r.state),
        })
        .collect())
}

/// Whether this PR waits on me rather than on CI or reviewers. Drafts never
/// do: they are still being worked on.
pub fn needs_me(pull: &Pull) -> bool {
    if pull.draft {
        return false;
    }
    let checks = pull.checks.as_deref();
    let ci_failed = matches!(checks, Some("FAILURE" | "ERROR"));
    let review = pull.review.as_deref();
    let changes_requested = review == Some("CHANGES_REQUESTED");
    // Only an explicit approval counts: repositories without required
    // reviews (review == None) would otherwise light for every green PR.
    let ready_to_merge = review == Some("APPROVED")
        && pull.mergeable == "MERGEABLE"
        && matches!(checks, None | Some("SUCCESS"))
        && !pull.auto_merge;
    ci_failed || changes_requested || ready_to_merge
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
    if pulls.iter().any(needs_me) {
        Light::Attention
    } else {
        Light::Clear
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape `gh api graphql` prints for QUERY.
    const RESPONSE: &str = r#"{"data":{"search":{"nodes":[
        {"url":"https://github.com/org/app/pull/1","isDraft":false,"reviewDecision":"REVIEW_REQUIRED","mergeable":"MERGEABLE","autoMergeRequest":{"enabledAt":"2026-11-30T00:00:00Z"},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS"}}}]}},
        {"url":"https://github.com/me/tool/pull/2","isDraft":true,"reviewDecision":null,"mergeable":"UNKNOWN","autoMergeRequest":null,"commits":{"nodes":[{"commit":{"statusCheckRollup":null}}]}},
        {}
    ]}}}"#;

    fn pull() -> Pull {
        Pull {
            url: "https://github.com/org/app/pull/1".into(),
            draft: false,
            review: Some("REVIEW_REQUIRED".into()),
            mergeable: "MERGEABLE".into(),
            auto_merge: false,
            checks: Some("SUCCESS".into()),
        }
    }

    #[test]
    fn parses_the_search_response_and_skips_non_pull_nodes() {
        let pulls = parse_pulls(RESPONSE).unwrap();
        assert_eq!(
            pulls,
            [
                Pull {
                    auto_merge: true,
                    ..pull()
                },
                Pull {
                    url: "https://github.com/me/tool/pull/2".into(),
                    draft: true,
                    review: None,
                    mergeable: "UNKNOWN".into(),
                    auto_merge: false,
                    checks: None,
                },
            ]
        );
    }

    #[test]
    fn broken_output_is_an_error() {
        let err = parse_pulls("gh: Bad credentials").unwrap_err();
        assert!(format!("{err:#}").contains("GitHub"), "{err:#}");
    }

    #[test]
    fn waiting_on_ci_or_reviewers_does_not_need_me() {
        assert!(!needs_me(&pull()));
        let pending = Pull {
            checks: Some("PENDING".into()),
            ..pull()
        };
        assert!(!needs_me(&pending));
    }

    #[test]
    fn failed_ci_needs_me() {
        for state in ["FAILURE", "ERROR"] {
            let failed = Pull {
                checks: Some(state.into()),
                ..pull()
            };
            assert!(needs_me(&failed), "{state}");
        }
    }

    #[test]
    fn requested_changes_need_me() {
        let changes = Pull {
            review: Some("CHANGES_REQUESTED".into()),
            ..pull()
        };
        assert!(needs_me(&changes));
    }

    #[test]
    fn approved_green_and_mergeable_needs_me_to_merge() {
        let ready = Pull {
            review: Some("APPROVED".into()),
            ..pull()
        };
        assert!(needs_me(&ready));
        let no_checks = Pull {
            checks: None,
            ..ready.clone()
        };
        assert!(needs_me(&no_checks));
    }

    #[test]
    fn approved_but_not_mergeable_yet_does_not_need_me() {
        let ready = Pull {
            review: Some("APPROVED".into()),
            ..pull()
        };
        for blocked in [
            Pull {
                auto_merge: true,
                ..ready.clone()
            },
            Pull {
                mergeable: "CONFLICTING".into(),
                ..ready.clone()
            },
            Pull {
                mergeable: "UNKNOWN".into(),
                ..ready.clone()
            },
            Pull {
                checks: Some("PENDING".into()),
                ..ready.clone()
            },
        ] {
            assert!(!needs_me(&blocked), "{blocked:?}");
        }
    }

    #[test]
    fn no_review_required_is_not_ready_to_merge_by_itself() {
        // Personal repositories require no review, so every green PR there
        // would otherwise keep the key lit.
        let unreviewed = Pull {
            review: None,
            ..pull()
        };
        assert!(!needs_me(&unreviewed));
    }

    #[test]
    fn drafts_never_need_me() {
        let draft = Pull {
            draft: true,
            checks: Some("FAILURE".into()),
            review: Some("CHANGES_REQUESTED".into()),
            ..pull()
        };
        assert!(!needs_me(&draft));
    }

    #[test]
    fn lights_when_any_pull_needs_me() {
        let failed = Pull {
            checks: Some("FAILURE".into()),
            ..pull()
        };
        assert_eq!(light(&[]), Light::Clear);
        assert_eq!(light(&[pull()]), Light::Clear);
        assert_eq!(light(&[pull(), failed]), Light::Attention);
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
