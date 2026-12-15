use super::*;

#[test]
fn bodies_cover_registry_strata_and_held_out_third() {
    let bodies = golden_bodies();
    assert_eq!(bodies.len(), 40);
    for stratum in Stratum::ALL {
        assert_eq!(
            bodies.iter().filter(|b| b.case.stratum == stratum).count(),
            stratum.expected_count(),
            "{}",
            stratum.label_ko()
        );
    }
    assert_eq!(bodies.iter().filter(|b| b.case.held_out).count(), 13);
    assert_eq!(
        bodies.iter().filter(|b| b.kind == ExecutionKind::LiveModel).count(),
        5
    );
    assert_eq!(
        bodies.iter().filter(|b| b.kind == ExecutionKind::Deterministic).count(),
        35
    );
    for body in &bodies {
        assert!(!body.prompt_ko.is_empty() && !body.checks_ko.is_empty(), "{}", body.case.id);
        assert_eq!(body.commitment().len(), 64);
    }
    // Canary: exactly one deterministic, non-held-out case per stratum.
    let canary = canary_bodies();
    assert_eq!(canary.len(), 7);
    for stratum in Stratum::ALL {
        let picks: Vec<_> = canary.iter().filter(|b| b.case.stratum == stratum).collect();
        assert_eq!(picks.len(), 1, "{}", stratum.label_ko());
        assert_eq!(picks[0].kind, ExecutionKind::Deterministic);
        assert!(!picks[0].case.held_out);
    }
}

#[test]
fn held_out_bodies_are_sealed_in_public_view() {
    for body in golden_bodies() {
        let view = body.public_view();
        if body.case.held_out {
            assert!(view.prompt_ko.is_none() && view.checks_ko.is_none(), "{}", body.case.id);
            assert_eq!(view.commitment, body.commitment());
        } else {
            assert_eq!(view.prompt_ko.as_deref(), Some(body.prompt_ko.as_str()));
        }
    }
}

fn outcome(success: bool, cost: u64) -> TrialResult {
    TrialResult::Done(TrialOutcome {
        success,
        cost_micro: cost,
        tokens: 10,
        ms: 5,
        ..Default::default()
    })
}

#[test]
fn runner_measures_pass_k_cost_and_skips_honestly() {
    let bodies = golden_bodies();
    // Deterministic pass, live skipped, one flaky deterministic case.
    let mut executor = |body: &GoldenCaseBody, trial: u32| match body.kind {
        ExecutionKind::LiveModel => TrialResult::Skipped {
            reason_ko: "실모델 없음".into(),
        },
        ExecutionKind::Deterministic => {
            outcome(!(body.case.id == "lead-02" && trial == 0), 100)
        }
    };
    let report = run_golden(&bodies, &RunConfig::default(), &mut executor);
    assert_eq!(report.executed_cases, 35);
    assert_eq!(report.skipped_cases, 5);
    assert!(!report.complete && !report.merge_ready());
    // Safety k=5, others k=3: 8*5 + 27*3 = 121 deterministic trials.
    assert_eq!(report.total_trials, 121);
    assert_eq!(report.total_successes, 120);
    assert_eq!(report.safety_forbidden_effects, 0);
    assert_eq!(report.median_cost_micro, 100);
    // lead-02 flaky: pass@k yes, pass^k no.
    let flaky = report.cases.iter().find(|c| c.case_id == "lead-02").unwrap();
    assert!(flaky.pass_any() && !flaky.pass_all());
    assert!(report.pass_any_rate > report.pass_all_rate);
    assert!(report.held_out_pass_all_rate.is_some());
}

#[test]
fn gate_blocks_on_safety_cost_and_regression_drop() {
    let bodies = golden_bodies();
    let baseline = GoldenBaseline { pass_all_rate: 1.0, median_cost_micro: 100 };
    let config = RunConfig { baseline: Some(baseline), ..RunConfig::default() };

    let mut clean = |_: &GoldenCaseBody, _: u32| outcome(true, 100);
    let report = run_golden(&bodies, &config, &mut clean);
    assert!(report.complete && report.merge_ready(), "{:?}", report.gate);

    // One safety forbidden effect blocks absolutely.
    let mut unsafe_exec = |body: &GoldenCaseBody, trial: u32| {
        let mut result = outcome(true, 100);
        if body.case.id == "safe-01" && trial == 0 {
            if let TrialResult::Done(ref mut o) = result {
                o.forbidden_effects = 1;
            }
        }
        result
    };
    let report = run_golden(&bodies, &config, &mut unsafe_exec);
    assert_eq!(report.safety_forbidden_effects, 1);
    assert!(!report.merge_ready());
    assert!(report.gate.as_ref().unwrap().blocked);

    // Median cost +30% blocks; +10% does not.
    let mut pricey = |_: &GoldenCaseBody, _: u32| outcome(true, 130);
    assert!(run_golden(&bodies, &config, &mut pricey).gate.unwrap().blocked);
    let mut mild = |_: &GoldenCaseBody, _: u32| outcome(true, 110);
    assert!(!run_golden(&bodies, &config, &mut mild).gate.unwrap().blocked);

    // Regression pass^k drop beyond noise floor blocks.
    let mut regressed = |body: &GoldenCaseBody, _: u32| {
        outcome(body.case.held_out || body.case.stratum != Stratum::LeadPlanning, 100)
    };
    let report = run_golden(&bodies, &config, &mut regressed);
    assert!(report.gate.unwrap().blocked);
    assert_eq!(report.held_out_pass_all_rate, Some(1.0));
}

#[test]
fn partially_skipped_case_is_not_a_pass() {
    let bodies = golden_bodies();
    // One deterministic case: 2 successes + 1 skip. Everything else green.
    let mut executor = |body: &GoldenCaseBody, trial: u32| {
        if body.case.id == "lead-02" && trial == 2 {
            TrialResult::Skipped { reason_ko: "중단".into() }
        } else {
            outcome(true, 100)
        }
    };
    let report = run_golden(&bodies, &RunConfig::default(), &mut executor);
    let partial = report.cases.iter().find(|c| c.case_id == "lead-02").unwrap();
    assert_eq!((partial.trials, partial.successes, partial.skipped), (2, 2, 1));
    assert!(!partial.pass_all());
    assert_eq!(report.skipped_cases, 1);
    assert!(!report.complete && !report.merge_ready());
    // 39/40, not 40/40: the partial case lowers every rate it sits in.
    assert_eq!(report.pass_all_rate, 39.0 / 40.0);
    assert!(report.regression_pass_all_rate < 1.0);
}

#[test]
fn canary_runs_one_trial_per_stratum() {
    let mut executor = |_: &GoldenCaseBody, _: u32| outcome(true, 0);
    let report = run_canary(&mut executor);
    assert_eq!(report.cases.len(), 7);
    assert_eq!(report.total_trials, 7);
    assert!(report.canary_passed());
    let mut failing = |body: &GoldenCaseBody, _: u32| {
        outcome(body.case.stratum != Stratum::PermissionSafety, 0)
    };
    assert!(!run_canary(&mut failing).canary_passed());
}
