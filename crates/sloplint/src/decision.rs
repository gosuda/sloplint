use serde::{Deserialize, Serialize};
use sloplint_core::baseline::SkippedEntry;
use sloplint_core::finding::Confidence;
use sloplint_core::{FailOn, Finding, Mode};

/// Which skipped entries, if any, count towards the skipped-files gate.
///
/// This records why `Report::skipped_gate` holds the entries it does, so
/// callers can distinguish "the gate is off" from "the gate is on but no
/// relevant file was skipped" without re-deriving it from the configuration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkippedGate {
    /// The gate is off: a baseline is being written, or `fail_on_skipped`
    /// is set in neither the configuration nor the run options.
    #[default]
    Off,
    /// The gate is on in threshold mode: every currently skipped entry
    /// counts towards the failure.
    All,
    /// The gate is on in either ratchet mode: only entries skipped since the
    /// baseline was recorded count towards the failure.
    NewlySkipped,
}

impl SkippedGate {
    /// Whether this policy can fail a run.
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }
}

/// Thresholds and mode that govern one run's failure verdict.
#[derive(Debug, Clone, Copy)]
pub struct GatePolicy {
    pub mode: Mode,
    pub fail_on: FailOn,
    pub min_confidence: Confidence,
    pub skip_policy: SkippedGate,
}

/// The versioned record of the run's failure verdict.
///
/// This captures every input to the run's failure gates — the mode, the
/// severity threshold (`fail_on` together with `min_confidence`), and the
/// skipped-files policy (`skip_policy`) — alongside the counts derived
/// from those inputs and the resulting `failed` flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    /// The mode in effect for the run.
    pub mode: Mode,
    /// The severity threshold a finding must reach to count as qualifying.
    pub fail_on: FailOn,
    /// The minimum confidence a qualifying finding must reach.
    pub min_confidence: Confidence,
    /// Which skipped entries, if any, count towards the failure.
    pub skip_policy: SkippedGate,
    /// How many findings reach `fail_on` at or above `min_confidence`.
    pub qualifying_findings: u32,
    /// How many skipped entries count towards the failure under
    /// `skip_policy` (always zero when the skipped-files gate is off).
    pub gating_skips: u32,
    /// Whether the run failed: any qualifying finding, or any gating skip.
    pub failed: bool,
}

impl Decision {
    /// Evaluates a check run where qualifying counts determine the failure flag.
    pub fn gated(
        policy: GatePolicy,
        findings: &[Finding],
        gating_skips: &[SkippedEntry],
    ) -> Self {
        Self::build(policy, findings, gating_skips, true)
    }

    /// Evaluates a baseline write where counts are tallied without failing the run.
    pub fn recorded(
        policy: GatePolicy,
        findings: &[Finding],
        gating_skips: &[SkippedEntry],
    ) -> Self {
        Self::build(policy, findings, gating_skips, false)
    }

    fn build(
        policy: GatePolicy,
        findings: &[Finding],
        gating_skips: &[SkippedEntry],
        enforce: bool,
    ) -> Self {
        let qualifying_findings = crate::count(
            findings
                .iter()
                .filter(|finding| {
                    policy.fail_on.fails(finding.severity)
                        && finding.confidence >= policy.min_confidence
                })
                .count(),
        );
        let gating_skips = if policy.skip_policy.is_active() {
            crate::count(gating_skips.len())
        } else {
            0
        };
        let failed = enforce && (qualifying_findings > 0 || gating_skips > 0);
        Self {
            mode: policy.mode,
            fail_on: policy.fail_on,
            min_confidence: policy.min_confidence,
            skip_policy: policy.skip_policy,
            qualifying_findings,
            gating_skips,
            failed,
        }
    }

    /// Whether every active gate succeeded.
    pub fn passed(&self) -> bool {
        !self.failed
    }
}
