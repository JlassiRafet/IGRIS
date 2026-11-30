use crate::Host;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Gpu {
    pub name: String,
    pub vram_mb: u64,
    pub kind: GpuKind,
}

/// How a graphics processor reaches memory. Only a discrete card's own VRAM is a pool a local
/// model can use on its own; an integrated one shares system RAM and a unified one is the system
/// memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuKind {
    Discrete,
    Integrated,
    Unified,
}

/// llmfit's `unified_memory` and `backend` for one card. Unified wins; CUDA, ROCm and SYCL cards
/// are discrete; anything else (Vulkan on an integrated part, for one) is integrated.
fn classify(backend: &str, unified_memory: bool) -> GpuKind {
    if unified_memory {
        GpuKind::Unified
    } else if ["cuda", "rocm", "sycl"]
        .iter()
        .any(|b| backend.eq_ignore_ascii_case(b))
    {
        GpuKind::Discrete
    } else {
        GpuKind::Integrated
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Machine {
    pub os: String,
    pub cpu_cores: Option<u32>,
    pub ram_gb: Option<f64>,
    /// `None` means unknown (no tool to ask), `Some(vec![])` means none found.
    pub gpus: Option<Vec<Gpu>>,
    pub disk_free_gb: Option<f64>,
}

pub fn probe(host: &dyn Host) -> Machine {
    Machine {
        os: host.os().to_string(),
        cpu_cores: host.cpu_cores(),
        ram_gb: ram_gb(host),
        gpus: gpus(host),
        disk_free_gb: disk_free_gb(host),
    }
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn ram_gb(host: &dyn Host) -> Option<f64> {
    if host.os() == "macos" {
        let bytes: f64 = host
            .run("sysctl", &["-n", "hw.memsize"])?
            .trim()
            .parse()
            .ok()?;
        return Some(round1(bytes / (1u64 << 30) as f64));
    }
    let meminfo = host.read("/proc/meminfo")?;
    let line = meminfo.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(round1(kb / (1u64 << 20) as f64))
}

/// The cards, from `llmfit system --json` when it answers (it also lists integrated and unified
/// ones), else from `nvidia-smi`, whose cards are discrete. Neither answering is "unknown", not
/// "none".
fn gpus(host: &dyn Host) -> Option<Vec<Gpu>> {
    llmfit_gpus(host).or_else(|| nvidia_smi_gpus(host))
}

/// The most cards of one kind a single answer may claim.
const MAX_CARDS: u64 = 1024;

fn llmfit_gpus(host: &dyn Host) -> Option<Vec<Gpu>> {
    let out = host.run("llmfit", &["system", "--json"])?;
    let v: serde_json::Value = serde_json::from_str(&out).ok()?;
    let cards = v["system"]["gpus"].as_array()?;
    let mut list = vec![];
    for c in cards {
        let name = c["name"].as_str()?.to_string();
        let vram_mb = (c["vram_gb"].as_f64()? * 1024.0).round() as u64;
        let kind = classify(
            c["backend"].as_str().unwrap_or(""),
            c["unified_memory"].as_bool().unwrap_or(false),
        );
        let count = c["count"].as_u64().unwrap_or(1).max(1);
        // A node with more cards than this is not a machine IGRIS scans: believe nothing rather
        // than a made-up inventory (and never allocate for a count that cannot be true).
        if count > MAX_CARDS {
            return None;
        }
        for _ in 0..count {
            list.push(Gpu {
                name: name.clone(),
                vram_mb,
                kind,
            });
        }
    }
    Some(list)
}

fn nvidia_smi_gpus(host: &dyn Host) -> Option<Vec<Gpu>> {
    let out = host.run(
        "nvidia-smi",
        &[
            "--query-gpu=name,memory.total",
            "--format=csv,noheader,nounits",
        ],
    )?;
    out.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (name, mb) = l.rsplit_once(',')?;
            Some(Gpu {
                name: name.trim().to_string(),
                vram_mb: mb.trim().parse().ok()?,
                kind: GpuKind::Discrete,
            })
        })
        .collect()
}

fn disk_free_gb(host: &dyn Host) -> Option<f64> {
    let out = host.run("df", &["-Pk", &host.home()?])?;
    let kb: f64 = out
        .lines()
        .nth(1)?
        .split_whitespace()
        .nth(3)?
        .parse()
        .ok()?;
    Some(round1(kb / (1u64 << 20) as f64))
}
