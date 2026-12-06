use crate::*;

/// The GitHub API endpoint the launch-time update check reads: the
/// repository's latest published release.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/SeanShaffer88/TrayClick/releases/latest";

/// The only prefix a release page offered by the update check may
/// have. The prompt hands this URL to `ShellExecuteW`, so it must be
/// a plain HTTPS page on this project's releases — never another
/// host and never another protocol (a spoofed or compromised reply
/// could otherwise ask Windows to open anything).
pub const RELEASE_URL_PREFIX: &str = "https://github.com/SeanShaffer88/TrayClick/releases/";

/// Whether `url` is a release page this project may open: the
/// [`RELEASE_URL_PREFIX`], then a tag path of plain characters
/// (letters, digits, `.`, `-`, `_`, `/`).
pub fn is_release_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(RELEASE_URL_PREFIX) else {
        return false;
    };
    !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/'))
}

/// Pull the release tag and page URL out of a GitHub
/// `releases/latest` response body: `Some((tag_name, html_url))`, or
/// `None` when either field is missing or empty (an error body, a
/// rate-limit page, or plain garbage — the check treats them all as
/// "no news" and stays silent). A tag that is not a plain version
/// (`v1.2.3`) or a URL outside [`RELEASE_URL_PREFIX`] is treated the
/// same way: there is nothing safe to offer.
pub fn parse_latest_release(text: &str) -> Option<(String, String)> {
    let tag = json_str(text, "\"tag_name\"")?;
    let url = json_str(text, "\"html_url\"")?;
    if tag.is_empty()
        || url.is_empty()
        || !is_release_url(&url)
        || !tag
            .strip_prefix('v')
            .unwrap_or(&tag)
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some((tag, url))
}

/// Split a dotted version into its numeric components, tolerating one
/// leading `v` ("v1.0.0" → [1, 0, 0]). `None` when the string is empty
/// or any component is not a plain non-negative number.
fn version_parts(version: &str) -> Option<Vec<u64>> {
    let v = version.strip_prefix('v').unwrap_or(version);
    if v.is_empty() {
        return None;
    }
    v.split('.').map(|part| part.parse::<u64>().ok()).collect()
}

/// Whether `latest` names a strictly newer version than `current`.
/// Components compare numerically, a missing component counts as 0
/// ("1.0" equals "1.0.0"), a leading `v` on either side is ignored,
/// and an unparseable version on either side is never "newer".
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some(cur), Some(lat)) = (version_parts(current), version_parts(latest)) else {
        return false;
    };
    for i in 0..cur.len().max(lat.len()) {
        let c = cur.get(i).copied().unwrap_or(0);
        let l = lat.get(i).copied().unwrap_or(0);
        if l != c {
            return l > c;
        }
    }
    false
}
