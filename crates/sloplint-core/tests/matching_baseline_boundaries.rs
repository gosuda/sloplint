//! Public-API boundary tests for callee-pattern parsing and matching and for baseline fingerprints and filtering.
//!
//! One child module per mechanism, so each fix lands with its own case module and one
//! declaration here, while the crate links a single integration-test executable.

#[path = "matching_baseline_boundaries/baseline_budget.rs"]
mod baseline_budget;
#[path = "matching_baseline_boundaries/baseline_fingerprints.rs"]
mod baseline_fingerprints;
#[path = "matching_baseline_boundaries/matching_semantics.rs"]
mod matching_semantics;
#[path = "matching_baseline_boundaries/pattern_validation.rs"]
mod pattern_validation;
#[path = "matching_baseline_boundaries/php_callee_shapes.rs"]
mod php_callee_shapes;
