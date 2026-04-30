//! Env-allowlist filter for [`HostExecSandbox`](crate::hostexec::HostExecSandbox).
//!
//! Implements CONTEXT D-15: drop any variable whose key matches one of the
//! secret prefixes/suffixes; always preserve the seven-var default allowlist;
//! union with `HostExecConfig::extra_allowlist`; let caller-supplied
//! `SandboxCommand.env` override parent-env values on collision.
//!
//! **No regex** — plain ASCII uppercase prefix/suffix matching is enough for
//! the fixed rule-set (AWS_\*, \*_SECRET, \*_TOKEN, \*_KEY, \*_PASSWORD).
//! Avoids a new crate dep (D-15 simplification noted in RESEARCH §4).

/// Always-preserved env var names (CONTEXT D-15).
pub(crate) const DEFAULT_ALLOWLIST: &[&str] =
    &["PATH", "HOME", "LANG", "LC_ALL", "TERM", "USER", "TMPDIR"];

/// Case-insensitive suffix matches that mark a key as secret.
pub(crate) const SECRET_SUFFIXES: &[&str] = &["_SECRET", "_TOKEN", "_KEY", "_PASSWORD"];

/// Case-insensitive prefix matches that mark a key as secret.
pub(crate) const SECRET_PREFIXES: &[&str] = &["AWS_"];

/// Return true if `key` should be filtered out regardless of allowlist status.
///
/// Matches are case-insensitive. Evaluated once per key on filter; cheap.
pub(crate) fn is_secret_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    if SECRET_PREFIXES.iter().any(|p| upper.starts_with(p)) {
        return true;
    }
    if SECRET_SUFFIXES.iter().any(|s| upper.ends_with(s)) {
        return true;
    }
    false
}

/// Filter `parent_env` against the default allowlist + `extra_allowlist`,
/// then layer `caller_env` on top so caller-supplied values win on collision.
///
/// Secret-matching keys are dropped even if they appear on an allowlist —
/// trust-conservative per CONTEXT D-15.
pub(crate) fn filter_env(
    parent_env: &[(String, String)],
    caller_env: &[(String, String)],
    extra_allowlist: &[String],
) -> Vec<(String, String)> {
    // Fast membership check: uppercase names (case-insensitive match vs the
    // var name as the OS presents it).
    let allow_contains = |k: &str| -> bool {
        let upper = k.to_ascii_uppercase();
        if DEFAULT_ALLOWLIST.iter().any(|&d| d == upper) {
            return true;
        }
        extra_allowlist
            .iter()
            .any(|a| a.to_ascii_uppercase() == upper)
    };

    let mut out: Vec<(String, String)> = Vec::new();

    // 1. Parent env — keep only explicit allowlist entries; drop secrets.
    for (k, v) in parent_env {
        if is_secret_key(k) {
            continue;
        }
        if allow_contains(k) {
            out.push((k.clone(), v.clone()));
        }
    }

    // 2. Caller env — always included, but secrets still filtered. Collision
    //    with a parent-env entry overrides the parent value.
    for (k, v) in caller_env {
        if is_secret_key(k) {
            continue;
        }
        if let Some(existing) = out.iter_mut().find(|(ek, _)| ek == k) {
            existing.1.clone_from(v);
        } else {
            out.push((k.clone(), v.clone()));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_ALLOWLIST, filter_env, is_secret_key};

    #[test]
    fn secret_keys_detected() {
        assert!(is_secret_key("AWS_SECRET_ACCESS_KEY"));
        assert!(is_secret_key("aws_access_key_id"));
        assert!(is_secret_key("GITHUB_TOKEN"));
        assert!(is_secret_key("MY_PASSWORD"));
        assert!(is_secret_key("FOO_KEY"));
        assert!(!is_secret_key("PATH"));
        assert!(!is_secret_key("HOME"));
        assert!(!is_secret_key("LANG"));
    }

    #[test]
    fn default_allowlist_preserved() {
        let parent = DEFAULT_ALLOWLIST
            .iter()
            .map(|k| ((*k).to_string(), "v".to_string()))
            .collect::<Vec<_>>();
        let out = filter_env(&parent, &[], &[]);
        // All seven preserved.
        for name in DEFAULT_ALLOWLIST {
            assert!(
                out.iter().any(|(k, _)| k == name),
                "missing {name} in filtered env"
            );
        }
    }

    #[test]
    fn caller_env_overrides_parent() {
        let parent = vec![("PATH".to_string(), "/bin".to_string())];
        let caller = vec![("PATH".to_string(), "/usr/bin".to_string())];
        let out = filter_env(&parent, &caller, &[]);
        assert_eq!(
            out.iter()
                .find(|(k, _)| k == "PATH")
                .map(|(_, v)| v.as_str()),
            Some("/usr/bin")
        );
    }
}
