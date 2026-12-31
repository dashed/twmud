//! Performance budget evaluation for the Linux rehearsal timing report (`timing.json`, issue #24).
//!
//! Compares the candidate (Rust) against the patched C++ reference from the same rehearsal run
//! under committed reviewable budgets in `conformance/timing-budgets.tsv`, and verifies that the
//! timing report belongs to the exact rehearsed `linux/tw` and `linux/server` binaries.

use serde_json::Value;

pub const REPORT: &str = "timing.json";
pub const BUDGET_COLUMNS: &str = "phase\tmetric\tunit\tmax_abs\tmax_ratio\tratio_floor\trationale";

#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    pub phase: String,
    pub metric: String,
    pub unit: String,
    pub max_abs: i64,
    pub max_ratio: f64,
    pub ratio_floor: i64,
    pub rationale: String,
}

/// Parse `conformance/timing-budgets.tsv`.
pub fn parse_budgets(text: &str) -> Result<Vec<Budget>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(BUDGET_COLUMNS) {
        return Err(format!("first line must be {BUDGET_COLUMNS:?}"));
    }
    let mut budgets = Vec::new();
    for (idx, line) in lines.enumerate() {
        if line.is_empty() {
            continue;
        }
        let cells: Vec<&str> = line.split('\t').collect();
        let [
            phase,
            metric,
            unit,
            max_abs,
            max_ratio,
            ratio_floor,
            rationale,
        ] = &cells[..]
        else {
            return Err(format!(
                "line {}: expected 7 columns, got {}",
                idx + 2,
                cells.len()
            ));
        };
        if !matches!(*phase, "clean" | "recovery") {
            return Err(format!("line {}: unknown phase {phase:?}", idx + 2));
        }
        let max_abs: i64 = max_abs
            .parse()
            .map_err(|e| format!("line {}: invalid max_abs: {e}", idx + 2))?;
        let max_ratio: f64 = max_ratio
            .parse()
            .map_err(|e| format!("line {}: invalid max_ratio: {e}", idx + 2))?;
        let ratio_floor: i64 = ratio_floor
            .parse()
            .map_err(|e| format!("line {}: invalid ratio_floor: {e}", idx + 2))?;
        if max_abs <= 0 || !(max_ratio.is_finite() && max_ratio >= 1.0) || ratio_floor < 0 {
            return Err(format!(
                "line {}: non-positive or invalid budget limit",
                idx + 2
            ));
        }
        budgets.push(Budget {
            phase: (*phase).to_owned(),
            metric: (*metric).to_owned(),
            unit: (*unit).to_owned(),
            max_abs,
            max_ratio,
            ratio_floor,
            rationale: (*rationale).to_owned(),
        });
    }
    if budgets.is_empty() {
        return Err("timing-budgets.tsv defines no budgets".into());
    }
    Ok(budgets)
}

pub fn default_budgets() -> Result<Vec<Budget>, String> {
    let path = crate::repo().join("conformance/timing-budgets.tsv");
    let text =
        std::fs::read_to_string(&path).map_err(|why| format!("{}: {why}", path.display()))?;
    parse_budgets(&text)
}

/// Extract a named numeric metric from one side (`reference` or `candidate`) of a phase.
fn extract_metric(side: &Value, metric: &str) -> Result<i64, String> {
    let int = |v: &Value| {
        v.as_i64()
            .ok_or_else(|| format!("missing or non-integer metric {metric}"))
    };
    let max_watcher = |extract: fn(&Value) -> Option<i64>| -> Result<i64, String> {
        let watchers = side["replies"]
            .as_array()
            .ok_or_else(|| format!("missing replies array for {metric}"))?;
        if watchers.is_empty() {
            return Err(format!("empty replies array for {metric}"));
        }
        watchers
            .iter()
            .map(|w| extract(w).ok_or_else(|| format!("missing watcher field for {metric}")))
            .collect::<Result<Vec<_>, _>>()
            .map(|vals| vals.into_iter().max().unwrap())
    };

    match metric {
        "boot_ms" => int(&side["boot_ms"]),
        "ready_ms" => int(&side["ready_ms"]),
        "preparation_ms" => int(&side["preparation_ms"]),
        "preparation_minus_clean_ms" => int(&side["preparation_minus_clean_ms"]),
        "shutdown_ms" => int(&side["shutdown_ms"]),
        "memory_playing_rss_kib" => int(&side["memory_kib"]["playing"]["RSS"]),
        "memory_playing_hwm_kib" => int(&side["memory_kib"]["playing"]["HWM"]),
        "reply_gap_p95_us" => max_watcher(|w| w["gaps_us"]["p95"].as_i64()),
        "reply_gap_max_us" => max_watcher(|w| w["gaps_us"]["max"].as_i64()),
        "reply_slip_p95_us" => max_watcher(|w| w["slip_us"]["p95"].as_i64()),
        "reply_final_slip_us" => max_watcher(|w| w["final_slip_us"].as_i64()),
        "overdue_replies_max" => max_watcher(|w| w["overdue_replies"]["max"].as_i64()),
        "save_reply_p95_us" => int(&side["save_reply_us"]["p95"]),
        "save_reply_max_us" => int(&side["save_reply_us"]["max"]),
        "save_checked_p95_us" => int(&side["save_checked_us"]["p95"]),
        _ => Err(format!("unknown timing metric {metric:?}")),
    }
}

/// Evaluate the timing report against `budgets` and bind candidate executable digests to the
/// rehearsed Linux package (`linux/tw` and `linux/server`).
///
/// A missing report earns no performance credit and returns a blocking problem.
pub fn judge(
    report_json: Option<&str>,
    budgets: &[Budget],
    expected_tw_digest: &str,
    expected_server_digest: &str,
) -> (Vec<String>, String) {
    let Some(text) = report_json else {
        return (
            vec!["timing: missing timing.json report (earns no performance credit)".into()],
            "Timing report: missing.\n".into(),
        );
    };
    let parsed: Value = match crate::reported::value(text) {
        Ok(val) => val,
        Err(why) => {
            return (
                vec![format!("timing: invalid timing.json: {why}")],
                "Timing report: invalid JSON.\n".into(),
            );
        }
    };

    let mut problems = Vec::new();
    let expected_tw = expected_tw_digest
        .strip_prefix("sha256:")
        .unwrap_or(expected_tw_digest);
    let expected_server = expected_server_digest
        .strip_prefix("sha256:")
        .unwrap_or(expected_server_digest);

    // Require workload metadata (units, pulse_us, observation_boundary) for repeatability.
    let workload = &parsed["workload"];
    if workload["pulse_us"].as_i64() != Some(250_000)
        || !workload["units"].is_object()
        || workload["observation_boundary"]
            .as_str()
            .is_none_or(str::is_empty)
    {
        problems.push(
            "timing: missing workload metadata (pulse_us, units, observation_boundary)".into(),
        );
    }

    let clean_seed = parsed["clean"]["seed"].as_i64();
    let rec_seed = parsed["recovery"]["seed"].as_i64();
    match (clean_seed, rec_seed) {
        (Some(c), Some(r)) if r > c => {}
        _ => problems.push("timing: recovery.seed must exceed clean.seed".into()),
    }

    for phase in ["clean", "recovery"] {
        let reference = &parsed[phase]["reference"];
        let candidate = &parsed[phase]["candidate"];
        let ref_img = reference["image"].as_str().unwrap_or_default();
        let cand_img = candidate["image"].as_str().unwrap_or_default();
        if ref_img.is_empty() || cand_img.is_empty() || ref_img == cand_img {
            problems.push(format!(
                "timing: {phase} must record distinct non-empty reference and candidate image IDs"
            ));
        }
        let cand_tw = candidate["tw"].as_str().unwrap_or_default();
        let cand_game = candidate["game"].as_str().unwrap_or_default();
        if cand_tw != expected_tw {
            problems.push(format!(
                "timing: {phase} candidate.tw ({cand_tw}) does not match rehearsed linux/tw ({expected_tw})"
            ));
        }
        if cand_game != expected_server {
            problems.push(format!(
                "timing: {phase} candidate.game ({cand_game}) does not match rehearsed linux/server ({expected_server})"
            ));
        }
    }

    let mut summary = String::from("Timing budgets (candidate vs patched C++ reference):\n");
    for budget in budgets {
        let ref_side = &parsed[&budget.phase]["reference"];
        let cand_side = &parsed[&budget.phase]["candidate"];
        let ref_val = match extract_metric(ref_side, &budget.metric) {
            Ok(v) => v,
            Err(why) => {
                problems.push(format!(
                    "timing: {}.{}: reference {why}",
                    budget.phase, budget.metric
                ));
                continue;
            }
        };
        let cand_val = match extract_metric(cand_side, &budget.metric) {
            Ok(v) => v,
            Err(why) => {
                problems.push(format!(
                    "timing: {}.{}: candidate {why}",
                    budget.phase, budget.metric
                ));
                continue;
            }
        };
        let scaled = if ref_val > 0 {
            ((ref_val as f64) * budget.max_ratio).ceil() as i64
        } else {
            0
        };
        let relative_limit = scaled.max(budget.ratio_floor);
        let effective_limit = budget.max_abs.min(relative_limit);
        let ok = cand_val <= effective_limit;
        let status = if ok { "ok" } else { "FAIL" };
        summary += &format!(
            "- {}.{}: candidate={} {}, reference={} {}, limit={} {} [{}]\n",
            budget.phase,
            budget.metric,
            cand_val,
            budget.unit,
            ref_val,
            budget.unit,
            effective_limit,
            budget.unit,
            status
        );
        if !ok {
            problems.push(format!(
                "timing: {}.{}={} {} exceeds budget {} {} (reference={} {}, max_abs={}, max_ratio={}, floor={})",
                budget.phase,
                budget.metric,
                cand_val,
                budget.unit,
                effective_limit,
                budget.unit,
                ref_val,
                budget.unit,
                budget.max_abs,
                budget.max_ratio,
                budget.ratio_floor
            ));
        }
    }

    (problems, summary)
}
