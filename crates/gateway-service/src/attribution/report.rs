//! The attribution report: commits, merged PRs and harness sessions in a window, joined to
//! gateway requests through session hashes.
//!
//! A commit gets each of its sessions' requests that occurred after that session's previous
//! commit (in any repository of the same ownership scope) and at or before this commit.
//! Requests after a session's last commit are uncommitted. A commit's time is its
//! `first_observed_at`, the client's observation time of its first stored note, while request
//! times come from the gateway clock, so client clock skew shifts the windows.
//!
//! A commit session carries its id's hash under every session namespace, and every commit of
//! that session carries the same hashes, so each hash sees the session's full commit list.
//! Requests are pooled across a session's hashes by request id, so a session whose requests
//! were recorded under two namespaces counts each request once.
//! A hook-reported session carries the same hashes, so a session with no commit yet has its
//! requests counted as uncommitted whichever namespace the gateway recorded them under. That
//! holds for a session that was open across the whole window too, if it started within
//! [`LOOKBACK`] before it.
//!
//! Two developers who both run the hooks in a repository both report its merged pull
//! requests. Storage keeps a row per owner, and the report counts each pull request once.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use gateway_core::{
    ATTRIBUTION_MAX_HASHES_PER_LOOKUP, ATTRIBUTION_MAX_REQUEST_FACTS,
    AttributionAgentSessionRecord, AttributionCommitRecord, AttributionCommitSession,
    AttributionOwner, AttributionPullRequestRecord, AttributionReportQuery, AttributionRepository,
    AttributionRequestFact, AttributionSessionCommitTime, StoreError,
};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

mod insights;
mod lifecycle;

pub use insights::{
    AttributionDayActivity, AttributionHarnessModelActivity, AttributionPeriodSummary,
    AttributionSessionOutcome, AttributionSessionOutcomeTally,
};
pub use lifecycle::{AttributionPullRequestLifecycleSummary, AttributionRevertActivity};

/// How far before the window commits and hook-reported sessions are loaded, so a merged PR
/// finds the notes of commits made before the window opened, and a session that started
/// before the window still has its requests in the window counted.
const LOOKBACK: Duration = Duration::days(30);
/// How far before the window pull requests are loaded when a revert merged in the window names
/// one the window's read doesn't hold, so it resolves an original merged up to this long
/// before it. Those older pull requests only resolve links; every window figure counts
/// activity inside the window. Most windows have no such revert, so the read is skipped.
const REVERT_LOOKBACK: Duration = Duration::days(90);
/// Commit details each pull request carries. The totals use every matched commit; this bounds
/// the response, since the report caps pull requests but not their commits.
pub const MAX_PULL_REQUEST_COMMIT_DETAILS: usize = 50;
/// Commit details one report carries across all its pull requests, newest pull requests first.
/// Past it, older pull requests keep their totals but carry no commit details.
pub const MAX_REPORT_COMMIT_DETAILS: usize = 2_000;
/// Request facts one report holds; past this the coverage reports truncation.
const MAX_REPORT_REQUEST_FACTS: usize = 200_000;
/// Label for requests whose log has no model key.
const UNKNOWN_MODEL: &str = "unknown";

/// Request counts and priced cost, split by pricing outcome as in the spend report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RequestTally {
    pub request_count: i64,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    pub usage_missing_request_count: i64,
    /// Cost of the priced requests in USD nanos, summed before display rounding.
    pub priced_cost_nanos: i64,
}

impl RequestTally {
    fn add(&mut self, fact: &AttributionRequestFact) {
        self.request_count += 1;
        match (fact.cost_nanos, fact.pricing_status.as_deref()) {
            (Some(cost), _) => {
                self.priced_request_count += 1;
                self.priced_cost_nanos += cost;
            }
            (None, Some("unpriced")) => self.unpriced_request_count += 1,
            (None, _) => self.usage_missing_request_count += 1,
        }
    }

    fn of<'a>(facts: impl IntoIterator<Item = &'a AttributionRequestFact>) -> Self {
        let mut tally = Self::default();
        facts.into_iter().for_each(|fact| tally.add(fact));
        tally
    }

    fn merged(self, other: Self) -> Self {
        Self {
            request_count: self.request_count + other.request_count,
            priced_request_count: self.priced_request_count + other.priced_request_count,
            unpriced_request_count: self.unpriced_request_count + other.unpriced_request_count,
            usage_missing_request_count: self.usage_missing_request_count
                + other.usage_missing_request_count,
            priced_cost_nanos: self.priced_cost_nanos + other.priced_cost_nanos,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttributionReportTotals {
    pub commit_count: i64,
    pub pull_request_count: i64,
    pub ai_lines: i64,
    pub human_lines: i64,
    /// Distinct AI sessions named by the window's commit notes.
    pub ai_session_count: i64,
    /// Those sessions that matched gateway requests.
    pub joined_session_count: i64,
    /// Harness sessions reported by hook events in the window.
    pub agent_session_count: i64,
    /// Requests allocated to the window's commits.
    pub requests: RequestTally,
    /// Requests in the window after their session's last commit.
    pub uncommitted: RequestTally,
    /// Window commits whose author is not an Oceans user.
    pub unmatched_author_commit_count: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttributionReportCoverage {
    /// Every request the report counts, allocated or uncommitted.
    pub requests: RequestTally,
    /// The row cap cut commits inside the window, or, when the window has merged pull requests,
    /// lookback commits their totals may read.
    pub commits_truncated: bool,
    pub pull_requests_truncated: bool,
    /// A session had more requests than one lookup returns, or the report's fact cap was hit.
    pub request_facts_truncated: bool,
    /// The row cap cut hook-reported sessions last observed in the window.
    pub agent_sessions_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributionUserActivity {
    pub user_id: Uuid,
    pub commit_count: i64,
    pub merged_pull_request_count: i64,
    pub ai_lines: i64,
    pub human_lines: i64,
    pub ai_session_count: i64,
    pub agent_session_count: i64,
    pub requests: RequestTally,
    /// Gateway model keys, most requests first.
    pub models: Vec<String>,
    pub last_activity_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributionModelActivity {
    pub model_key: String,
    pub requests: RequestTally,
    /// Window commits with at least one request on this model.
    pub commit_count: i64,
    pub uncommitted: RequestTally,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributionPullRequestActivity {
    pub pull_request: AttributionPullRequestRecord,
    /// The earliest of the PR's commit author times and its matched notes' observation times.
    pub first_commit_at: Option<OffsetDateTime>,
    /// Reverts another pull request, by evidence stronger than its title.
    pub is_revert: bool,
    /// What this pull request reverts, including a title-only possible revert.
    pub revert: Option<AttributionRevertActivity>,
    /// The merged pull request in the window that reverted this one.
    pub reverted_by: Option<i64>,
    /// git-ai agent tools the matched notes name.
    pub agent_tools: Vec<String>,
    /// The first [`MAX_PULL_REQUEST_COMMIT_DETAILS`] matched commits, oldest first, with their
    /// attribution and requests, within the report's [`MAX_REPORT_COMMIT_DETAILS`] budget.
    /// `attributed_commit_count` counts them all.
    pub commits: Vec<AttributionPullRequestCommitActivity>,
    /// Listed commits with a stored note; the merge commit when none of them has one.
    pub attributed_commit_count: i64,
    pub ai_lines: i64,
    pub human_lines: i64,
    pub requests: RequestTally,
    pub models: Vec<String>,
}

/// One commit of a merged pull request that has a stored note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributionPullRequestCommitActivity {
    pub commit_sha: String,
    pub committed_at: OffsetDateTime,
    pub ai_lines: i64,
    pub human_lines: i64,
    pub agent_tools: Vec<String>,
    pub models: Vec<String>,
    pub requests: RequestTally,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributionChangeActivity {
    pub commit: AttributionCommitRecord,
    /// The most recently merged window PR listing this commit.
    pub pull_request_number: Option<i64>,
    pub joined_session_count: i64,
    pub requests: RequestTally,
    pub models: Vec<String>,
    /// Distinct git-ai agent models named by the note.
    pub note_models: Vec<String>,
    /// Distinct git-ai agent tools named by the note.
    pub agent_tools: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttributionReport {
    pub totals: AttributionReportTotals,
    pub coverage: AttributionReportCoverage,
    /// Most cost first, then most AI lines.
    pub users: Vec<AttributionUserActivity>,
    /// Most requests first.
    pub models: Vec<AttributionModelActivity>,
    /// Most recently merged first.
    pub pull_requests: Vec<AttributionPullRequestActivity>,
    /// Newest first.
    pub changes: Vec<AttributionChangeActivity>,
    /// Every UTC day of the window, oldest first.
    pub daily: Vec<AttributionDayActivity>,
    /// Agent sessions by the furthest stage their work reached, in stage order.
    pub session_outcomes: Vec<AttributionSessionOutcomeTally>,
    /// Most sessions first.
    pub harness_models: Vec<AttributionHarnessModelActivity>,
    /// Opened, closed, open and reviewed pull requests, and revert figures.
    pub pull_request_lifecycle: AttributionPullRequestLifecycleSummary,
}

/// Builds the report for `query`. `query.limit` caps commits and PRs separately.
pub async fn build_attribution_report<S>(
    store: &S,
    query: &AttributionReportQuery,
) -> Result<AttributionReport, StoreError>
where
    S: AttributionRepository + Sync,
{
    build_report(store, query, Shape::Full).await
}

/// Only what the Agent Harnesses page reads for `query`: totals, coverage, session outcomes and
/// harness × model rows. It reads what the full report reads, but builds no changes, users,
/// models, daily buckets or pull request rows.
pub async fn build_attribution_harness_report<S>(
    store: &S,
    query: &AttributionReportQuery,
) -> Result<AttributionReport, StoreError>
where
    S: AttributionRepository + Sync,
{
    build_report(store, query, Shape::Harness).await
}

/// The headline summary and read coverage for `query`, for comparing one window with another.
/// It reads what the full report reads, since the summary depends on the request allocation,
/// but aggregates only what the summary needs: no changes, users, models, daily buckets,
/// harness rows or per-commit pull request details.
pub async fn build_attribution_summary<S>(
    store: &S,
    query: &AttributionReportQuery,
) -> Result<(AttributionPeriodSummary, AttributionReportCoverage), StoreError>
where
    S: AttributionRepository + Sync,
{
    let report = build_report(store, query, Shape::Summary).await?;
    Ok((report.summary(), report.coverage))
}

/// Builds the current full report alongside the previous-window comparison summary, sharing
/// `Q-AT4` commit-time and `Q-AT5` request-fact lookups for hashes common to both windows.
pub async fn build_attribution_report_with_previous<S>(
    store: &S,
    current: &AttributionReportQuery,
    previous: &AttributionReportQuery,
) -> Result<
    (
        AttributionReport,
        AttributionPeriodSummary,
        AttributionReportCoverage,
    ),
    StoreError,
>
where
    S: AttributionRepository + Sync,
{
    let current_lookback = AttributionReportQuery {
        from: current.from - LOOKBACK,
        ..current.clone()
    };
    let previous_lookback = AttributionReportQuery {
        from: previous.from - LOOKBACK,
        ..previous.clone()
    };
    let (
        current_commits,
        current_prs,
        current_loaded_sessions,
        previous_commits,
        previous_prs,
        previous_loaded_sessions,
    ) = tokio::try_join!(
        store.list_attribution_commits(&current_lookback),
        store.list_attribution_pull_requests(current),
        store.list_attribution_agent_sessions(&current_lookback),
        store.list_attribution_commits(&previous_lookback),
        store.list_attribution_pull_requests(previous),
        store.list_attribution_agent_sessions(&previous_lookback),
    )?;

    let (current_sessions, current_sessions_truncated) =
        filter_loaded_sessions(current_loaded_sessions, current);
    let (previous_sessions, previous_sessions_truncated) =
        filter_loaded_sessions(previous_loaded_sessions, previous);

    let current_hashes = session_hashes(&current_commits, &current_sessions);
    let previous_hashes = session_hashes(&previous_commits, &previous_sessions);
    let current_hash_set: HashSet<&str> = current_hashes.iter().map(String::as_str).collect();
    let previous_hash_set: HashSet<&str> = previous_hashes.iter().map(String::as_str).collect();
    let previous_only_hashes: Vec<String> = previous_hashes
        .iter()
        .filter(|hash| !current_hash_set.contains(hash.as_str()))
        .cloned()
        .collect();

    let (
        current_times,
        (current_facts, current_facts_truncated),
        previous_only_times,
        (previous_only_facts, previous_only_truncated),
    ) = tokio::try_join!(
        load_commit_times(store, &current_hashes, current.to),
        load_request_facts(store, &current_hashes, current.to),
        load_commit_times(store, &previous_only_hashes, previous.to),
        load_request_facts(store, &previous_only_hashes, previous.to),
    )?;

    // Reuse commit times and request facts for hashes present in both windows unless the
    // current-window read was truncated (in which case re-query common hashes up to `previous.to`
    // so previous-window truncation stays identical to a standalone summary).
    let mut previous_times: Vec<AttributionSessionCommitTime> = current_times
        .iter()
        .filter(|time| {
            time.committed_at <= previous.to
                && previous_hash_set.contains(time.session_hash.as_str())
        })
        .cloned()
        .collect();
    previous_times.extend(previous_only_times);

    let (previous_facts, previous_facts_truncated) = if current_facts_truncated {
        let common_hashes: Vec<String> = previous_hashes
            .iter()
            .filter(|hash| current_hash_set.contains(hash.as_str()))
            .cloned()
            .collect();
        let (mut common_facts, common_truncated) =
            load_request_facts(store, &common_hashes, previous.to).await?;
        common_facts.extend(previous_only_facts);
        common_facts.sort_by(|a, b| {
            a.occurred_at
                .cmp(&b.occurred_at)
                .then(a.request_id.cmp(&b.request_id))
        });
        let overflow = common_facts.len() > MAX_REPORT_REQUEST_FACTS;
        common_facts.truncate(MAX_REPORT_REQUEST_FACTS);
        (
            common_facts,
            common_truncated || previous_only_truncated || overflow,
        )
    } else {
        let mut combined: Vec<AttributionRequestFact> = current_facts
            .iter()
            .filter(|fact| {
                fact.occurred_at <= previous.to
                    && previous_hash_set.contains(fact.session_hash.as_str())
            })
            .cloned()
            .collect();
        combined.extend(previous_only_facts);
        combined.sort_by(|a, b| {
            a.occurred_at
                .cmp(&b.occurred_at)
                .then(a.request_id.cmp(&b.request_id))
        });
        let overflow = combined.len() > MAX_REPORT_REQUEST_FACTS;
        combined.truncate(MAX_REPORT_REQUEST_FACTS);
        (combined, previous_only_truncated || overflow)
    };

    let (current_report, previous_report) = tokio::try_join!(
        finish_report(
            store,
            current,
            Shape::Full,
            current_commits,
            current_prs,
            current_sessions,
            current_sessions_truncated,
            current_times,
            current_facts,
            current_facts_truncated,
        ),
        finish_report(
            store,
            previous,
            Shape::Summary,
            previous_commits,
            previous_prs,
            previous_sessions,
            previous_sessions_truncated,
            previous_times,
            previous_facts,
            previous_facts_truncated,
        ),
    )?;
    Ok((
        current_report,
        previous_report.summary(),
        previous_report.coverage,
    ))
}

/// How much of the report to aggregate. Every shape reads the same rows, since each depends on
/// the request allocation; the smaller ones skip the rollups their caller never reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Everything the Attribution tabs read.
    Full,
    /// What [`AttributionReport::summary`] reads: totals, coverage, pull request activity
    /// without per-commit details, and session outcomes.
    Summary,
    /// What the Agent Harnesses page reads: totals, coverage, session outcomes and harness rows.
    Harness,
}

fn filter_loaded_sessions(
    loaded_sessions: Vec<AttributionAgentSessionRecord>,
    query: &AttributionReportQuery,
) -> (Vec<AttributionAgentSessionRecord>, bool) {
    let limit = usize::try_from(query.limit).unwrap_or(usize::MAX);
    // Sessions come most recently observed first, so a cap reached only by sessions last
    // observed before the window left out no session the window reports.
    let agent_sessions_truncated = loaded_sessions.len() >= limit
        && loaded_sessions
            .last()
            .is_some_and(|session| session.last_observed_at >= query.from);
    let agent_sessions = loaded_sessions
        .into_iter()
        .filter(|session| overlaps(query, session))
        .collect::<Vec<_>>();
    (agent_sessions, agent_sessions_truncated)
}

async fn build_report<S>(
    store: &S,
    query: &AttributionReportQuery,
    shape: Shape,
) -> Result<AttributionReport, StoreError>
where
    S: AttributionRepository + Sync,
{
    let lookback_query = AttributionReportQuery {
        from: query.from - LOOKBACK,
        ..query.clone()
    };
    let (commits, pull_requests, loaded_sessions) = tokio::try_join!(
        store.list_attribution_commits(&lookback_query),
        store.list_attribution_pull_requests(query),
        store.list_attribution_agent_sessions(&lookback_query),
    )?;
    let (agent_sessions, agent_sessions_truncated) = filter_loaded_sessions(loaded_sessions, query);
    let hashes = session_hashes(&commits, &agent_sessions);
    let (commit_times, (facts, request_facts_truncated)) = tokio::try_join!(
        load_commit_times(store, &hashes, query.to),
        load_request_facts(store, &hashes, query.to),
    )?;
    finish_report(
        store,
        query,
        shape,
        commits,
        pull_requests,
        agent_sessions,
        agent_sessions_truncated,
        commit_times,
        facts,
        request_facts_truncated,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn finish_report<S>(
    store: &S,
    query: &AttributionReportQuery,
    shape: Shape,
    commits: Vec<AttributionCommitRecord>,
    mut pull_requests: Vec<AttributionPullRequestRecord>,
    agent_sessions: Vec<AttributionAgentSessionRecord>,
    agent_sessions_truncated: bool,
    commit_times: Vec<AttributionSessionCommitTime>,
    facts: Vec<AttributionRequestFact>,
    request_facts_truncated: bool,
) -> Result<AttributionReport, StoreError>
where
    S: AttributionRepository + Sync,
{
    let limit = usize::try_from(query.limit).unwrap_or(usize::MAX);
    let windows = commit_windows(commit_times);
    // The cap counts every owner's copy, so saturation is judged before copies are merged.
    let pull_requests_truncated = pull_requests.len() >= limit;
    if shape != Shape::Harness && lifecycle::needs_revert_lookback(&pull_requests, query) {
        // Only to resolve links: a capped read here leaves a revert's target unknown, not a
        // window figure short.
        let before = AttributionReportQuery {
            from: query.from - REVERT_LOOKBACK,
            to: query.from,
            ..query.clone()
        };
        pull_requests.extend(store.list_attribution_pull_requests(&before).await?);
    }
    let loaded = distinct_pull_requests(pull_requests);
    let mut lifecycle_summary = lifecycle::summary(&loaded, query);
    let mut merged = loaded
        .iter()
        .filter(|pull_request| lifecycle::merged_in(query, pull_request))
        .cloned()
        .collect::<Vec<_>>();
    // The store reads by latest activity; the report's builders expect most recently merged
    // first, so a commit in two pull requests links the later merge, not the one last
    // commented on.
    merged.sort_by(|a, b| {
        lifecycle::merged_time(b)
            .cmp(&lifecycle::merged_time(a))
            .then(b.number.cmp(&a.number))
    });
    let mut inputs = ReportInputs::new(query, &commits, &facts, &windows);
    inputs.shape = shape;
    // Lookback commits only feed pull request totals, so a cap reached by them matters only
    // when the window has a pull request.
    let commits_capped = commits.len() >= limit
        && (!merged.is_empty()
            || commits
                .last()
                .is_some_and(|commit| commit.first_observed_at >= query.from));
    let coverage = AttributionReportCoverage {
        requests: RequestTally::default(),
        commits_truncated: commits_capped,
        pull_requests_truncated,
        request_facts_truncated,
        agent_sessions_truncated,
    };
    let mut report = inputs.report(merged, &agent_sessions, coverage);
    lifecycle::apply_reverts(&mut report.pull_requests, &loaded, &mut lifecycle_summary);
    report.pull_request_lifecycle = lifecycle_summary;
    Ok(report)
}

/// Whether a hook-reported session was open at some point in the window. A missing start or
/// end leaves that side open.
fn overlaps(query: &AttributionReportQuery, session: &AttributionAgentSessionRecord) -> bool {
    session.started_at.is_none_or(|started| started <= query.to)
        && session.ended_at.is_none_or(|ended| ended >= query.from)
}

/// Whether a hook-reported session started or ended in the window, which is what the session
/// counts report.
fn reported_in_window(
    query: &AttributionReportQuery,
    session: &AttributionAgentSessionRecord,
) -> bool {
    let window = query.from..=query.to;
    session.started_at.is_some_and(|at| window.contains(&at))
        || session.ended_at.is_some_and(|at| window.contains(&at))
}

/// One row per `(repository, number)`, in the stored order. Of the copies that several owners
/// reported, the one its author reported is kept for attribution, else the first. Its state,
/// merge, commits and lifecycle come from the most recently observed copy, so a teammate who
/// synced after the merge isn't overridden by the author's copy from while it was open.
fn distinct_pull_requests(
    pull_requests: Vec<AttributionPullRequestRecord>,
) -> Vec<AttributionPullRequestRecord> {
    let mut groups: Vec<Vec<AttributionPullRequestRecord>> = Vec::new();
    let mut index: HashMap<(String, i64), usize> = HashMap::new();
    for pull_request in pull_requests {
        let key = (pull_request.repository.clone(), pull_request.number);
        match index.get(&key) {
            Some(&position) => groups[position].push(pull_request),
            None => {
                index.insert(key, groups.len());
                groups.push(vec![pull_request]);
            }
        }
    }
    groups
        .into_iter()
        .map(|mut copies| {
            let freshest = copies
                .iter()
                .enumerate()
                .max_by_key(|(position, row)| (row.observed_at, std::cmp::Reverse(*position)))
                .map_or(0, |(position, _)| position);
            let attributed = copies
                .iter()
                .position(|row| {
                    row.author_user_id.is_some() && row.owner.owner_user_id == row.author_user_id
                })
                .unwrap_or(0);
            if freshest == attributed {
                return copies.swap_remove(attributed);
            }
            let fresher = copies[freshest].clone();
            let mut row = copies.swap_remove(attributed);
            row.title = fresher.title;
            row.url = fresher.url;
            row.base_ref = fresher.base_ref;
            row.head_ref = fresher.head_ref;
            row.merge_commit_sha = fresher.merge_commit_sha;
            row.merged_at = fresher.merged_at;
            row.commits = fresher.commits;
            row.lifecycle = fresher.lifecycle;
            row.observed_at = fresher.observed_at;
            row
        })
        .collect()
}

fn session_hashes(
    commits: &[AttributionCommitRecord],
    agent_sessions: &[AttributionAgentSessionRecord],
) -> Vec<String> {
    let mut hashes = BTreeSet::new();
    for session in commits.iter().flat_map(|commit| &commit.sessions) {
        hashes.extend(session.session_hashes.iter().map(String::as_str));
    }
    // The row's own key too, as the session join uses it: it is usually one of the namespace
    // hashes already, but a row stored without them still finds its requests under it.
    hashes.extend(
        agent_sessions
            .iter()
            .flat_map(|session| session.session_hashes.iter().chain([&session.session_hash]))
            .map(String::as_str),
    );
    hashes.into_iter().map(str::to_string).collect()
}

async fn load_commit_times<S>(
    store: &S,
    hashes: &[String],
    until: OffsetDateTime,
) -> Result<Vec<AttributionSessionCommitTime>, StoreError>
where
    S: AttributionRepository + Sync,
{
    let mut times = Vec::new();
    for chunk in hashes.chunks(ATTRIBUTION_MAX_HASHES_PER_LOOKUP) {
        times.extend(
            store
                .list_attribution_session_commit_times(chunk, until)
                .await?,
        );
    }
    Ok(times)
}

/// Loads request facts for every hash. A lookup that reaches the per-call cap is split in half
/// and retried; a single hash at the cap, or the report-wide cap, marks the result truncated.
async fn load_request_facts<S>(
    store: &S,
    hashes: &[String],
    until: OffsetDateTime,
) -> Result<(Vec<AttributionRequestFact>, bool), StoreError>
where
    S: AttributionRepository + Sync,
{
    let per_call_cap = usize::try_from(ATTRIBUTION_MAX_REQUEST_FACTS).unwrap_or(usize::MAX);
    let mut facts = Vec::new();
    let mut truncated = false;
    let mut pending = hashes
        .chunks(ATTRIBUTION_MAX_HASHES_PER_LOOKUP)
        .rev()
        .collect::<Vec<_>>();
    while let Some(chunk) = pending.pop() {
        let found = store.list_attribution_request_facts(chunk, until).await?;
        if found.len() >= per_call_cap && chunk.len() > 1 {
            let (first, second) = chunk.split_at(chunk.len() / 2);
            pending.extend([second, first]);
            continue;
        }
        truncated |= found.len() >= per_call_cap;
        let room = MAX_REPORT_REQUEST_FACTS - facts.len();
        if found.len() >= room {
            truncated |= found.len() > room || !pending.is_empty();
            facts.extend(found.into_iter().take(room));
            break;
        }
        facts.extend(found);
    }
    Ok((facts, truncated))
}

/// Commit times per scope and hash, ascending; equal times order by commit id.
type CommitWindows = HashMap<String, HashMap<String, Vec<(OffsetDateTime, Uuid)>>>;

fn commit_windows(times: Vec<AttributionSessionCommitTime>) -> CommitWindows {
    let mut windows = CommitWindows::new();
    for time in times {
        windows
            .entry(time.ownership_scope_key)
            .or_default()
            .entry(time.session_hash)
            .or_default()
            .push((time.committed_at, time.attribution_commit_id));
    }
    for times in windows.values_mut().flat_map(HashMap::values_mut) {
        times.sort_unstable();
        times.dedup();
    }
    windows
}

/// The commit whose window holds a request: the first commit of the session at or after it.
fn holding_commit(
    windows: &CommitWindows,
    fact: &AttributionRequestFact,
) -> Option<(OffsetDateTime, Uuid)> {
    let times = windows
        .get(&fact.ownership_scope_key)?
        .get(&fact.session_hash)?;
    let index = times.partition_point(|(committed_at, _)| *committed_at < fact.occurred_at);
    times.get(index).copied()
}

/// Loaded rows and the request allocation, borrowed for one report.
struct ReportInputs<'a> {
    query: &'a AttributionReportQuery,
    /// Every loaded commit, including the PR lookback before the window.
    commits: &'a [AttributionCommitRecord],
    by_commit: HashMap<Uuid, Vec<&'a AttributionRequestFact>>,
    uncommitted: Vec<&'a AttributionRequestFact>,
    /// `(scope, hash)` pairs that matched at least one request.
    joined: HashSet<(&'a str, &'a str)>,
    /// Which rollups to build; see [`Shape`].
    shape: Shape,
}

impl<'a> ReportInputs<'a> {
    /// Allocates each distinct request (per scope and request id) once. A request reached
    /// through two hashes, such as two namespaces of one session, keeps the earliest commit
    /// that holds it.
    fn new(
        query: &'a AttributionReportQuery,
        commits: &'a [AttributionCommitRecord],
        facts: &'a [AttributionRequestFact],
        windows: &CommitWindows,
    ) -> Self {
        let mut joined = HashSet::new();
        let mut requests = HashMap::new();
        for fact in facts {
            let scope = fact.ownership_scope_key.as_str();
            joined.insert((scope, fact.session_hash.as_str()));
            let commit = holding_commit(windows, fact);
            requests
                .entry((scope, fact.request_id.as_str()))
                .and_modify(|held: &mut (Option<(OffsetDateTime, Uuid)>, _)| {
                    if earlier(commit, held.0) {
                        *held = (commit, fact);
                    }
                })
                .or_insert((commit, fact));
        }
        let mut by_commit: HashMap<Uuid, Vec<_>> = HashMap::new();
        let mut uncommitted = Vec::new();
        // A user's report reaches other owners' sessions through commits the user authored.
        // Those sessions' requests count toward the commits; requests after the session's last
        // commit are the other owner's own usage, so only the user's own scope counts them.
        let own_scope = query.user_id.map(|user_id| format!("user:{user_id}"));
        for (commit, fact) in requests.into_values() {
            match commit {
                Some((_, commit_id)) => by_commit.entry(commit_id).or_default().push(fact),
                None if (query.from..=query.to).contains(&fact.occurred_at)
                    && own_scope
                        .as_ref()
                        .is_none_or(|scope| fact.ownership_scope_key == *scope) =>
                {
                    uncommitted.push(fact);
                }
                None => {}
            }
        }
        Self {
            query,
            commits,
            by_commit,
            uncommitted,
            joined,
            shape: Shape::Full,
        }
    }

    fn window_commits(&self) -> impl Iterator<Item = &'a AttributionCommitRecord> + '_ {
        self.commits
            .iter()
            .filter(|commit| commit.first_observed_at >= self.query.from)
    }

    fn facts_for(&self, commit_id: Uuid) -> &[&'a AttributionRequestFact] {
        self.by_commit.get(&commit_id).map_or(&[], Vec::as_slice)
    }

    fn is_joined(&self, scope: &'a str, session: &'a AttributionCommitSession) -> bool {
        session
            .session_hashes
            .iter()
            .any(|hash| self.joined.contains(&(scope, hash.as_str())))
    }

    fn report(
        &self,
        pull_requests: Vec<AttributionPullRequestRecord>,
        agent_sessions: &[AttributionAgentSessionRecord],
        coverage: AttributionReportCoverage,
    ) -> AttributionReport {
        // Sessions open across the window only feed request facts; the counts cover sessions
        // that started or ended in it.
        let reported = agent_sessions
            .iter()
            .filter(|session| reported_in_window(self.query, session))
            .collect::<Vec<_>>();
        let totals = self.totals(pull_requests.len(), reported.len());
        let coverage = AttributionReportCoverage {
            requests: totals.requests.merged(totals.uncommitted),
            ..coverage
        };
        let numbers = pull_request_numbers(&pull_requests);
        let changes = if self.shape == Shape::Full {
            self.changes(&numbers)
        } else {
            Vec::new()
        };
        let merged_commits = numbers.keys().copied().collect::<HashSet<_>>();
        // Spend insights take every loaded session open in the window, not only those that
        // started or ended in it: a session open across the whole window still spends inside it.
        // The store loads sessions that started or ended within `LOOKBACK` of the window, so a
        // hook-only session open longer than that is left out here and, with none of its hashes
        // loaded, out of the request totals too; one a commit names still joins through it.
        let overlapping = agent_sessions.iter().collect::<Vec<_>>();
        let (session_outcomes, harness_models) =
            self.session_insights(&overlapping, &reported, &merged_commits);
        match self.shape {
            Shape::Summary => {
                return AttributionReport {
                    totals,
                    coverage,
                    pull_requests: self.pull_requests(pull_requests),
                    session_outcomes,
                    ..AttributionReport::default()
                };
            }
            Shape::Harness => {
                return AttributionReport {
                    totals,
                    coverage,
                    session_outcomes,
                    harness_models,
                    ..AttributionReport::default()
                };
            }
            Shape::Full => {}
        }
        let users = self.users(&pull_requests, &reported);
        let pull_requests = self.pull_requests(pull_requests);
        AttributionReport {
            totals,
            coverage,
            users,
            models: self.models(),
            daily: self.daily(&pull_requests),
            pull_requests,
            changes,
            session_outcomes,
            harness_models,
            pull_request_lifecycle: AttributionPullRequestLifecycleSummary::default(),
        }
    }

    fn totals(
        &self,
        pull_request_count: usize,
        agent_session_count: usize,
    ) -> AttributionReportTotals {
        let mut totals = AttributionReportTotals {
            pull_request_count: count(pull_request_count),
            agent_session_count: count(agent_session_count),
            uncommitted: RequestTally::of(self.uncommitted.iter().copied()),
            ..AttributionReportTotals::default()
        };
        let (mut sessions, mut joined) = (HashSet::new(), HashSet::new());
        for commit in self.window_commits() {
            totals.commit_count += 1;
            totals.ai_lines += commit.ai_lines;
            totals.human_lines += commit.human_lines;
            totals.unmatched_author_commit_count += i64::from(commit.author_user_id.is_none());
            let scope = commit.owner.ownership_scope_key.as_str();
            for session in &commit.sessions {
                let key = (scope, session.note_session_key.as_str());
                sessions.insert(key);
                if self.is_joined(scope, session) {
                    joined.insert(key);
                }
            }
            for fact in self.facts_for(commit.attribution_commit_id) {
                totals.requests.add(fact);
            }
        }
        totals.ai_session_count = count(sessions.len());
        totals.joined_session_count = count(joined.len());
        totals
    }

    fn changes(
        &self,
        pull_request_numbers: &HashMap<(&str, &str), i64>,
    ) -> Vec<AttributionChangeActivity> {
        self.window_commits()
            .map(|commit| {
                let facts = self.facts_for(commit.attribution_commit_id);
                let scope = commit.owner.ownership_scope_key.as_str();
                let joined = commit
                    .sessions
                    .iter()
                    .filter(|session| self.is_joined(scope, session))
                    .count();
                AttributionChangeActivity {
                    pull_request_number: pull_request_numbers
                        .get(&(commit.repository.as_str(), commit.commit_sha.as_str()))
                        .copied(),
                    joined_session_count: count(joined),
                    requests: RequestTally::of(facts.iter().copied()),
                    models: ranked_models(facts),
                    note_models: distinct(
                        commit
                            .sessions
                            .iter()
                            .filter_map(|session| session.agent_model.as_deref()),
                    ),
                    agent_tools: distinct(
                        commit
                            .sessions
                            .iter()
                            .map(|session| session.agent_tool.as_str()),
                    ),
                    commit: commit.clone(),
                }
            })
            .collect()
    }

    /// One row per Oceans user: commits and PRs by their matched author, hook-reported sessions
    /// by owner. See [`credited_user`] for commits and PRs without a matched author.
    fn users(
        &self,
        pull_requests: &[AttributionPullRequestRecord],
        agent_sessions: &[&AttributionAgentSessionRecord],
    ) -> Vec<AttributionUserActivity> {
        let mut users: HashMap<Uuid, UserRollup<'a>> = HashMap::new();
        for commit in self.window_commits() {
            let Some(user_id) = credited_user(
                commit.author_user_id,
                commit.author_email_hash.as_deref(),
                &commit.owner,
            ) else {
                continue;
            };
            users
                .entry(user_id)
                .or_default()
                .add_commit(commit, self.facts_for(commit.attribution_commit_id));
        }
        for pull_request in pull_requests {
            if let Some(user_id) = credited_user(
                pull_request.author_user_id,
                pull_request.author_email_hash.as_deref(),
                &pull_request.owner,
            ) {
                let rollup = users.entry(user_id).or_default();
                rollup.merged_pull_request_count += 1;
                rollup.touch(lifecycle::merged_time(pull_request));
            }
        }
        for session in agent_sessions {
            if let Some(user_id) = session.owner.owner_user_id {
                let rollup = users.entry(user_id).or_default();
                rollup.agent_session_count += 1;
                rollup.touch(session.last_observed_at);
            }
        }
        let mut rows = users
            .into_iter()
            .map(|(user_id, rollup)| rollup.into_activity(user_id))
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| {
            right
                .requests
                .priced_cost_nanos
                .cmp(&left.requests.priced_cost_nanos)
                .then(right.ai_lines.cmp(&left.ai_lines))
                .then(left.user_id.cmp(&right.user_id))
        });
        rows
    }

    fn models(&self) -> Vec<AttributionModelActivity> {
        let mut models: BTreeMap<&str, (RequestTally, HashSet<Uuid>, RequestTally)> =
            BTreeMap::new();
        for commit in self.window_commits() {
            for fact in self.facts_for(commit.attribution_commit_id) {
                let (requests, commits, _) = models.entry(model_label(fact)).or_default();
                requests.add(fact);
                commits.insert(commit.attribution_commit_id);
            }
        }
        for fact in &self.uncommitted {
            models.entry(model_label(fact)).or_default().2.add(fact);
        }
        let mut rows = models
            .into_iter()
            .map(
                |(model_key, (requests, commits, uncommitted))| AttributionModelActivity {
                    model_key: model_key.to_string(),
                    requests,
                    commit_count: count(commits.len()),
                    uncommitted,
                },
            )
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| {
            right
                .requests
                .request_count
                .cmp(&left.requests.request_count)
                .then(
                    right
                        .uncommitted
                        .request_count
                        .cmp(&left.uncommitted.request_count),
                )
                .then_with(|| left.model_key.cmp(&right.model_key))
        });
        rows
    }

    /// Matches each PR's commits to stored notes by repository and SHA, preferring the PR
    /// owner's note when several scopes stored one.
    fn pull_requests(
        &self,
        pull_requests: Vec<AttributionPullRequestRecord>,
    ) -> Vec<AttributionPullRequestActivity> {
        let mut notes: HashMap<(&str, &str), Vec<&AttributionCommitRecord>> = HashMap::new();
        for commit in self.commits {
            notes
                .entry((commit.repository.as_str(), commit.commit_sha.as_str()))
                .or_default()
                .push(commit);
        }
        // Pull requests come newest first, so the detail budget goes to the most recent ones.
        let mut budget = if self.shape == Shape::Full {
            MAX_REPORT_COMMIT_DETAILS
        } else {
            0
        };
        pull_requests
            .into_iter()
            .map(|pull_request| {
                let matched = matched_commits(&notes, &pull_request);
                let facts = matched
                    .iter()
                    .flat_map(|commit| self.facts_for(commit.attribution_commit_id))
                    .copied()
                    .collect::<Vec<_>>();
                let authored = pull_request
                    .commits
                    .iter()
                    .filter_map(|commit| commit.authored_at);
                let observed = matched.iter().map(|commit| commit.first_observed_at);
                let mut ordered = matched.clone();
                ordered.sort_by_key(|commit| commit.first_observed_at);
                AttributionPullRequestActivity {
                    first_commit_at: authored.chain(observed).min(),
                    // Set from the revert links once every pull request is known.
                    is_revert: false,
                    revert: None,
                    reverted_by: None,
                    agent_tools: distinct(
                        matched
                            .iter()
                            .flat_map(|commit| &commit.sessions)
                            .map(|session| session.agent_tool.as_str()),
                    ),
                    commits: {
                        let take = ordered
                            .len()
                            .min(MAX_PULL_REQUEST_COMMIT_DETAILS)
                            .min(budget);
                        budget -= take;
                        ordered
                            .iter()
                            .take(take)
                            .map(|commit| self.pull_request_commit(commit))
                            .collect()
                    },
                    attributed_commit_count: count(matched.len()),
                    ai_lines: matched.iter().map(|commit| commit.ai_lines).sum(),
                    human_lines: matched.iter().map(|commit| commit.human_lines).sum(),
                    requests: RequestTally::of(facts.iter().copied()),
                    models: ranked_models(&facts),
                    pull_request,
                }
            })
            .collect()
    }
}

impl ReportInputs<'_> {
    fn pull_request_commit(
        &self,
        commit: &AttributionCommitRecord,
    ) -> AttributionPullRequestCommitActivity {
        let facts = self.facts_for(commit.attribution_commit_id);
        AttributionPullRequestCommitActivity {
            commit_sha: commit.commit_sha.clone(),
            committed_at: commit.first_observed_at,
            ai_lines: commit.ai_lines,
            human_lines: commit.human_lines,
            agent_tools: distinct(
                commit
                    .sessions
                    .iter()
                    .map(|session| session.agent_tool.as_str()),
            ),
            models: ranked_models(facts),
            requests: RequestTally::of(facts.iter().copied()),
        }
    }
}

#[derive(Default)]
struct UserRollup<'a> {
    commit_count: i64,
    merged_pull_request_count: i64,
    ai_lines: i64,
    human_lines: i64,
    agent_session_count: i64,
    sessions: HashSet<(&'a str, &'a str)>,
    facts: Vec<&'a AttributionRequestFact>,
    last_activity_at: Option<OffsetDateTime>,
}

impl<'a> UserRollup<'a> {
    fn add_commit(
        &mut self,
        commit: &'a AttributionCommitRecord,
        facts: &[&'a AttributionRequestFact],
    ) {
        self.commit_count += 1;
        self.ai_lines += commit.ai_lines;
        self.human_lines += commit.human_lines;
        let scope = commit.owner.ownership_scope_key.as_str();
        self.sessions.extend(
            commit
                .sessions
                .iter()
                .map(|session| (scope, session.note_session_key.as_str())),
        );
        self.facts.extend_from_slice(facts);
        self.touch(commit.first_observed_at);
    }

    fn touch(&mut self, at: OffsetDateTime) {
        self.last_activity_at = self.last_activity_at.max(Some(at));
    }

    fn into_activity(self, user_id: Uuid) -> AttributionUserActivity {
        AttributionUserActivity {
            user_id,
            commit_count: self.commit_count,
            merged_pull_request_count: self.merged_pull_request_count,
            ai_lines: self.ai_lines,
            human_lines: self.human_lines,
            ai_session_count: count(self.sessions.len()),
            agent_session_count: self.agent_session_count,
            requests: RequestTally::of(self.facts.iter().copied()),
            models: ranked_models(&self.facts),
            last_activity_at: self.last_activity_at,
        }
    }
}

fn matched_commits<'a>(
    notes: &HashMap<(&str, &str), Vec<&'a AttributionCommitRecord>>,
    pull_request: &AttributionPullRequestRecord,
) -> Vec<&'a AttributionCommitRecord> {
    let scope = pull_request.owner.ownership_scope_key.as_str();
    let find = |sha: &str| {
        let found = notes.get(&(pull_request.repository.as_str(), sha))?;
        found
            .iter()
            .find(|commit| commit.owner.ownership_scope_key == scope)
            .or(found.first())
            .copied()
    };
    let mut matched = pull_request
        .commits
        .iter()
        .filter_map(|commit| find(&commit.commit_sha))
        .collect::<Vec<_>>();
    if matched.is_empty() {
        matched.extend(pull_request.merge_commit_sha.as_deref().and_then(find));
    }
    matched.sort_by_key(|commit| commit.attribution_commit_id);
    matched.dedup_by_key(|commit| commit.attribution_commit_id);
    matched
}

/// The Oceans user a commit or PR counts for: its matched author, else the key's owner when it
/// names no author email at all. An email that matched no user belongs to an unnamed
/// contributor, counted in the totals but credited to nobody.
fn credited_user(
    author_user_id: Option<Uuid>,
    author_email_hash: Option<&str>,
    owner: &AttributionOwner,
) -> Option<Uuid> {
    match (author_user_id, author_email_hash) {
        (Some(user_id), _) => Some(user_id),
        (None, None) => owner.owner_user_id,
        (None, Some(_)) => None,
    }
}

/// `(repository, sha)` → PR number for every window PR's commits and merge commit; the most
/// recently merged PR wins.
fn pull_request_numbers(
    pull_requests: &[AttributionPullRequestRecord],
) -> HashMap<(&str, &str), i64> {
    let mut numbers = HashMap::new();
    for pull_request in pull_requests {
        let shas = pull_request
            .commits
            .iter()
            .map(|commit| commit.commit_sha.as_str())
            .chain(pull_request.merge_commit_sha.as_deref());
        for sha in shas {
            numbers
                .entry((pull_request.repository.as_str(), sha))
                .or_insert(pull_request.number);
        }
    }
    numbers
}

fn earlier(
    candidate: Option<(OffsetDateTime, Uuid)>,
    held: Option<(OffsetDateTime, Uuid)>,
) -> bool {
    match (candidate, held) {
        (Some(candidate), Some(held)) => candidate < held,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

fn model_label(fact: &AttributionRequestFact) -> &str {
    fact.model_key.as_deref().unwrap_or(UNKNOWN_MODEL)
}

/// Model keys by request count, most first; ties by name.
fn ranked_models(facts: &[&AttributionRequestFact]) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for fact in facts {
        *counts.entry(model_label(fact)).or_default() += 1;
    }
    let mut ranked = counts.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(right.0)));
    ranked
        .into_iter()
        .map(|(model, _)| model.to_string())
        .collect()
}

fn distinct<'a>(values: impl Iterator<Item = &'a str>) -> Vec<String> {
    values
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_string)
        .collect()
}

fn count(len: usize) -> i64 {
    i64::try_from(len).unwrap_or(i64::MAX)
}
