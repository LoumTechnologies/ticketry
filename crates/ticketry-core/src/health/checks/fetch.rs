use std::path::Path;


use super::super::HealthIssue;

/// Duration after which the last fetch/pull is considered stale.
const STALE_FETCH_HOURS: u64 = 6;

/// Check whether `git fetch` (or `git pull`) hasn't been run recently.
/// A stale FETCH_HEAD means the local view of remote branches may be out of
/// date, which can cause false STATUS_CONFLICT warnings and missed updates.
pub(crate) fn check_stale_fetch(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let fetch_head = repo_root.join(".git").join("FETCH_HEAD");
    let mtime = match std::fs::metadata(&fetch_head) {
        Ok(meta) => match meta.modified() {
            Ok(t) => t,
            Err(_) => return,
        },
        Err(_) => return, // no FETCH_HEAD yet (fresh clone, never fetched)
    };

    let elapsed = match std::time::SystemTime::now().duration_since(mtime) {
        Ok(d) => d,
        Err(_) => return, // clock skew
    };

    let hours = elapsed.as_secs() / 3600;
    if hours < STALE_FETCH_HOURS {
        return;
    }

    let detail = if hours >= 24 {
        format!(
            "The last git fetch was {} days ago. Run `git fetch --all` to update \
             your local view of remote branches. Stale branch data can cause \
             false STATUS_CONFLICT warnings and hide recent ticket changes.",
            hours / 24
        )
    } else {
        format!(
            "The last git fetch was {} hours ago (threshold: {}h). Run `git fetch --all` \
             to update your local view of remote branches.",
            hours, STALE_FETCH_HOURS
        )
    };

    issues.push(HealthIssue::warn(
        "STALE_FETCH",
        format!("Last git fetch was {} hours ago", hours),
        detail,
        false, // not auto-fixable — requires network
    ));
}
