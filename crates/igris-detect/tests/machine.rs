mod common;
use common::{FakeHost, fixture};
use igris_detect::{Gpu, GpuKind, detect};

fn recorded_linux() -> FakeHost {
    let mut h = FakeHost::linux()
        .file("/proc/meminfo", &fixture("linux/meminfo.txt"))
        .cmd(
            "nvidia-smi --query-gpu=name,memory.total --format=csv,noheader,nounits",
            &fixture("linux/nvidia-smi.csv"),
        )
        .cmd("df -Pk /home/user", &fixture("linux/df.txt"));
    h.cores = Some(12);
    h
}

#[test]
fn linux_machine_matches_the_recorded_commands() {
    let m = detect(&recorded_linux()).machine;
    assert_eq!(m.os, "linux");
    assert_eq!(m.cpu_cores, Some(12));
    assert_eq!(m.ram_gb, Some(7.2), "7500660 kB is 7.2 GiB");
    assert_eq!(
        m.gpus,
        Some(vec![Gpu {
            name: "NVIDIA GeForce RTX 3050 Laptop GPU".into(),
            vram_mb: 4096,
            kind: GpuKind::Discrete
        }])
    );
    assert_eq!(m.disk_free_gb, Some(384.5), "403175992 KiB free");
}

#[test]
fn a_machine_with_no_answers_is_unknown_not_guessed() {
    let m = detect(&FakeHost::linux()).machine;
    assert_eq!(
        (m.cpu_cores, m.ram_gb, m.gpus, m.disk_free_gb),
        (None, None, None, None)
    );
}

#[test]
fn garbage_output_is_unknown_not_a_crash() {
    let h = FakeHost::linux()
        .file("/proc/meminfo", "nonsense")
        .cmd(
            "nvidia-smi --query-gpu=name,memory.total --format=csv,noheader,nounits",
            "NVIDIA-SMI has failed because it couldn't communicate with the NVIDIA driver.",
        )
        .cmd("df -Pk /home/user", "Filesystem\n");
    let m = detect(&h).machine;
    assert_eq!((m.ram_gb, m.gpus, m.disk_free_gb), (None, None, None));
}

#[test]
fn several_gpus_are_all_listed() {
    let h = FakeHost::linux().cmd(
        "nvidia-smi --query-gpu=name,memory.total --format=csv,noheader,nounits",
        "NVIDIA A, 24576\nNVIDIA B, 8192\n",
    );
    let g = detect(&h).machine.gpus.unwrap();
    assert_eq!(
        g.iter().map(|g| g.vram_mb).collect::<Vec<_>>(),
        [24576, 8192]
    );
}

#[test]
fn macos_reads_memory_from_sysctl() {
    let mut h = FakeHost::linux().cmd("sysctl -n hw.memsize", "17179869184\n");
    h.os = "macos".into();
    assert_eq!(detect(&h).machine.ram_gb, Some(16.0));
}

const LLMFIT: &str = "llmfit system --json";

fn with_llmfit(file: &str) -> FakeHost {
    FakeHost::linux().cmd(LLMFIT, &fixture(&format!("llmfit/{file}")))
}

fn kinds(h: &FakeHost) -> Vec<(String, u64, GpuKind)> {
    detect(h)
        .machine
        .gpus
        .expect("a list")
        .into_iter()
        .map(|g| (g.name, g.vram_mb, g.kind))
        .collect()
}

#[test]
fn a_discrete_card_and_an_integrated_one_are_told_apart() {
    assert_eq!(
        kinds(&with_llmfit("system-laptop.json")),
        [
            (
                "NVIDIA GeForce RTX 3050 Laptop GPU".to_string(),
                4096,
                GpuKind::Discrete
            ),
            (
                "Radeon Vega Series / Radeon Vega Mobile Series".to_string(),
                512,
                GpuKind::Integrated
            ),
        ]
    );
}

#[test]
fn apple_silicon_is_unified_and_a_large_card_is_discrete() {
    assert_eq!(
        kinds(&with_llmfit("system-unified.json")),
        [("Apple M3 Pro".to_string(), 16384, GpuKind::Unified)]
    );
    assert_eq!(
        kinds(&with_llmfit("system-large-gpu.json")),
        [(
            "NVIDIA GeForce RTX 4090".to_string(),
            24576,
            GpuKind::Discrete
        )]
    );
}

#[test]
fn a_cpu_only_machine_has_an_empty_list_not_an_unknown_one() {
    assert_eq!(
        detect(&with_llmfit("system-cpu-only.json")).machine.gpus,
        Some(vec![])
    );
}

#[test]
fn a_count_of_two_is_two_cards() {
    assert_eq!(kinds(&with_llmfit("system-two-identical.json")).len(), 2);
}

#[test]
fn llmfit_wins_over_nvidia_smi_and_nvidia_smi_is_the_fallback_as_discrete() {
    let both = with_llmfit("system-laptop.json").cmd(
        "nvidia-smi --query-gpu=name,memory.total --format=csv,noheader,nounits",
        "NVIDIA Other, 1024\n",
    );
    assert_eq!(kinds(&both).len(), 2, "llmfit sees the integrated card too");
    let only_smi = FakeHost::linux().cmd(
        "nvidia-smi --query-gpu=name,memory.total --format=csv,noheader,nounits",
        "NVIDIA A, 24576\n",
    );
    assert_eq!(
        kinds(&only_smi),
        [("NVIDIA A".to_string(), 24576, GpuKind::Discrete)]
    );
}

#[test]
fn llmfit_output_that_is_not_json_falls_back_instead_of_failing() {
    let h = FakeHost::linux().cmd(LLMFIT, "error: unexpected\n").cmd(
        "nvidia-smi --query-gpu=name,memory.total --format=csv,noheader,nounits",
        "NVIDIA A, 8192\n",
    );
    assert_eq!(
        kinds(&h),
        [("NVIDIA A".to_string(), 8192, GpuKind::Discrete)]
    );
    assert_eq!(
        detect(&FakeHost::linux().cmd(LLMFIT, "{}")).machine.gpus,
        None
    );
}

#[test]
fn a_rocm_card_is_discrete_too() {
    assert_eq!(
        kinds(&with_llmfit("system-rocm.json")),
        [(
            "AMD Radeon RX 7900 XTX".to_string(),
            24576,
            GpuKind::Discrete
        )]
    );
}

#[test]
fn a_count_above_sixteen_is_not_cut_and_an_absurd_one_is_unreadable() {
    let with_count = |n: u64| {
        let mut v: serde_json::Value =
            serde_json::from_str(&fixture("llmfit/system-two-identical.json")).unwrap();
        v["system"]["gpus"][0]["count"] = n.into();
        FakeHost::linux().cmd(LLMFIT, &v.to_string())
    };
    assert_eq!(kinds(&with_count(32)).len(), 32, "not cut at 16");
    assert_eq!(
        detect(&with_count(1_000_000)).machine.gpus,
        None,
        "an answer that cannot be true is not believed"
    );
}
