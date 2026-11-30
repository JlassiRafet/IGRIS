mod common;
use common::fixture;
use igris_detect::plan::{PathFit, RunPath, parse_plan};

fn plan(file: &str) -> igris_detect::plan::Plan {
    parse_plan(&fixture(&format!("llmfit/{file}"))).expect("a plan")
}

#[test]
fn the_laptop_at_38k_has_three_paths_and_none_fits() {
    let p = plan("plan-laptop-38k.json");
    assert_eq!((p.context, p.quant.as_str()), (38000, "Q4_K_M"));
    let got: Vec<_> = p
        .paths
        .iter()
        .map(|x| (x.path, x.feasible, x.fit))
        .collect();
    assert_eq!(
        got,
        [
            (RunPath::Gpu, true, PathFit::TooTight),
            (RunPath::CpuOffload, true, PathFit::TooTight),
            (RunPath::CpuOnly, true, PathFit::TooTight),
        ]
    );
    let gpu = &p.paths[0];
    assert!((gpu.min_vram_gb.unwrap() - 8.05).abs() < 0.01);
    assert!((gpu.min_ram_gb.unwrap() - 8.0).abs() < 0.01);
    assert_eq!(gpu.min_cores, Some(4));
    assert!((gpu.tps.unwrap() - 62.9).abs() < 0.1);
}

#[test]
fn at_8k_the_split_path_is_good_and_cpu_only_is_marginal() {
    let p = plan("plan-laptop-8k.json");
    let fit = |r| p.paths.iter().find(|x| x.path == r).unwrap().fit;
    assert_eq!(fit(RunPath::CpuOffload), PathFit::Good);
    assert_eq!(fit(RunPath::CpuOnly), PathFit::Marginal);
    let off = p
        .paths
        .iter()
        .find(|x| x.path == RunPath::CpuOffload)
        .unwrap();
    assert!(
        (off.min_vram_gb.unwrap() - 2.0).abs() < 0.01,
        "its own minimum is read"
    );
}

#[test]
fn a_path_that_is_not_feasible_has_no_fit_and_no_minimum() {
    let p = plan("plan-unified.json");
    let off = p
        .paths
        .iter()
        .find(|x| x.path == RunPath::CpuOffload)
        .unwrap();
    assert!(!off.feasible);
    assert_eq!(
        (off.fit, off.tps, off.min_vram_gb, off.min_ram_gb),
        (PathFit::Unknown, None, None, None)
    );
    let gpu = p.paths.iter().find(|x| x.path == RunPath::Gpu).unwrap();
    assert_eq!(gpu.fit, PathFit::Perfect);
}

#[test]
fn the_large_gpu_fixture_keeps_llmfits_own_labels() {
    let p = plan("plan-large-gpu.json");
    assert_eq!(p.paths.len(), 3);
    assert!((p.paths[0].tps.unwrap() - 275.65).abs() < 0.01);
}

#[test]
fn anything_that_is_not_a_plan_is_an_error_and_an_unknown_label_is_unknown() {
    assert!(parse_plan("error: model not found").is_err());
    assert!(parse_plan("{}").is_err(), "no run_paths");
    let odd = r#"{"context":8000,"quantization":"Q4_K_M","run_paths":[
        {"path":"gpu","feasible":true,"fit_level":"Superb","estimated_tps":1.0,"minimum":{"vram_gb":1.0,"ram_gb":1.0,"cpu_cores":1}},
        {"path":"quantum","feasible":true,"fit_level":"Good","estimated_tps":1.0},
        {"path":"cpu_only","fit_level":"Good"}]}"#;
    let p = parse_plan(odd).unwrap();
    assert_eq!(
        p.paths.len(),
        2,
        "a path this code does not know is left out"
    );
    assert_eq!(p.paths[0].fit, PathFit::Unknown, "never a guess");
    assert!(!p.paths[1].feasible, "no `feasible` key is not feasible");
}
