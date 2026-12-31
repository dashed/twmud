//! Promotion gating for the single built-once Linux release candidate.
//!
//! Ordinary smoke, the packaged rehearsal phases, the combined Linux/macOS verdict, and registry
//! promotion must all refer to the same immutable candidate archive (`image.tar.zst`) and Docker
//! image config ID (`sha256:...`). Archive digest, Docker config ID, and pushed registry manifest
//! digest are distinct identities; promotion records all three and verifies that the pushed
//! registry manifest points to the tested config ID.

use std::collections::BTreeMap;

/// Identity of the retained Linux candidate built once in CI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub commit: String,
    pub run_id: String,
    pub run_attempt: String,
    pub config_id: String,
    pub archive_sha256: String,
}

/// Signed/bound verdict emitted only after `evidence --rehearsal` succeeds across both platforms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub commit: String,
    pub run_id: String,
    pub run_attempt: String,
    pub config_id: String,
    pub archive_sha256: String,
    pub verdict: String,
}

fn parse_tsv(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let (k, v) = line
            .split_once('\t')
            .ok_or_else(|| format!("malformed key-value line: {line:?}"))?;
        if k.is_empty() || v.is_empty() || v.contains('\t') {
            return Err(format!("invalid field in line: {line:?}"));
        }
        if map.insert(k.to_owned(), v.to_owned()).is_some() {
            return Err(format!("duplicate key: {k}"));
        }
    }
    Ok(map)
}

fn sha256_prefixed(value: &str) -> bool {
    value
        .strip_prefix("sha256:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn commit_sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn require<'a>(map: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str, String> {
    map.get(key)
        .map(String::as_str)
        .ok_or_else(|| format!("missing required field {key}"))
}

impl Candidate {
    pub fn parse(text: &str) -> Result<Self, String> {
        let map = parse_tsv(text)?;
        let commit = require(&map, "commit")?.to_owned();
        let run_id = require(&map, "run_id")?.to_owned();
        let run_attempt = require(&map, "run_attempt")?.to_owned();
        let config_id = require(&map, "config_id")?.to_owned();
        let archive_sha256 = require(&map, "archive_sha256")?.to_owned();
        if !commit_sha(&commit) {
            return Err("invalid candidate commit".into());
        }
        if !sha256_prefixed(&config_id) || !sha256_prefixed(&archive_sha256) {
            return Err("invalid candidate digest".into());
        }
        Ok(Self {
            commit,
            run_id,
            run_attempt,
            config_id,
            archive_sha256,
        })
    }
}

impl Verdict {
    pub fn parse(text: &str) -> Result<Self, String> {
        let map = parse_tsv(text)?;
        let commit = require(&map, "commit")?.to_owned();
        let run_id = require(&map, "run_id")?.to_owned();
        let run_attempt = require(&map, "run_attempt")?.to_owned();
        let config_id = require(&map, "config_id")?.to_owned();
        let archive_sha256 = require(&map, "archive_sha256")?.to_owned();
        let verdict = require(&map, "verdict")?.to_owned();
        if !commit_sha(&commit) {
            return Err("invalid verdict commit".into());
        }
        if !sha256_prefixed(&config_id) || !sha256_prefixed(&archive_sha256) {
            return Err("invalid verdict digest".into());
        }
        Ok(Self {
            commit,
            run_id,
            run_attempt,
            config_id,
            archive_sha256,
            verdict,
        })
    }
}

/// Verify that promotion may push the loaded candidate image.
///
/// Rejects:
/// - a missing or failed combined verdict (`verdict != "pass"`),
/// - a candidate or verdict from another commit or workflow run,
/// - a cross-candidate mismatch between `candidate.tsv` and `promotion-verdict.tsv`,
/// - a substituted `image.tar.zst` archive (`actual_archive_sha256`),
/// - a substituted Docker image (`loaded_config_id`),
/// - a pushed registry manifest whose `.config.digest` does not match `config_id`.
///
/// Retrying promotion of the same verified candidate (same `commit`, `run_id`, `archive_sha256`,
/// `config_id`, possibly on a newer `run_attempt`) keeps the exact same image.
pub fn verify_promotion(
    expected_commit: &str,
    expected_run_id: &str,
    candidate: &Candidate,
    verdict: Option<&Verdict>,
    actual_archive_sha256: &str,
    loaded_config_id: &str,
    registry_manifest_config_digest: &str,
) -> Result<(), String> {
    let verdict = verdict.ok_or_else(|| "missing combined release verdict".to_owned())?;
    if verdict.verdict != "pass" {
        return Err(format!(
            "combined release verdict is not pass: {}",
            verdict.verdict
        ));
    }
    if candidate.commit != expected_commit || verdict.commit != expected_commit {
        return Err("commit mismatch between checkout, candidate, and verdict".into());
    }
    if candidate.run_id != expected_run_id || verdict.run_id != expected_run_id {
        return Err("workflow run_id mismatch: result is from another candidate run".into());
    }
    if candidate.archive_sha256 != verdict.archive_sha256 {
        return Err("candidate archive digest does not match verdict".into());
    }
    if candidate.config_id != verdict.config_id {
        return Err("candidate image config ID does not match verdict".into());
    }
    if actual_archive_sha256 != verdict.archive_sha256 {
        return Err("substituted image archive: sha256 does not match verdict".into());
    }
    if loaded_config_id != verdict.config_id {
        return Err("substituted Docker image: loaded config ID does not match verdict".into());
    }
    if registry_manifest_config_digest != verdict.config_id {
        return Err("registry manifest config digest does not match promoted candidate".into());
    }
    Ok(())
}
