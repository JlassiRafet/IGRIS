//! What `llmfit plan <model> --context N --quant Q --json` says about one model on this machine:
//! the three ways it could run and what each asks for. This reads the answer only; whether a path
//! fits is decided elsewhere, from the path's own minimum and the machine's pools, because llmfit
//! grades a path against its own pool (it called `cpu_offload` Good with a 1 GB card although that
//! path's minimum is 2 GB).
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunPath {
    Gpu,
    CpuOffload,
    CpuOnly,
}

/// llmfit's `fit_level` for a path. A label this code does not know is `Unknown`, never a guess.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathFit {
    Perfect,
    Good,
    Marginal,
    TooTight,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PathEstimate {
    pub path: RunPath,
    pub feasible: bool,
    pub fit: PathFit,
    pub tps: Option<f32>,
    pub min_vram_gb: Option<f32>,
    pub min_ram_gb: Option<f32>,
    pub min_cores: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub context: u64,
    pub quant: String,
    pub paths: Vec<PathEstimate>,
}

fn path_of(label: &str) -> Option<RunPath> {
    match label {
        "gpu" => Some(RunPath::Gpu),
        "cpu_offload" => Some(RunPath::CpuOffload),
        "cpu_only" => Some(RunPath::CpuOnly),
        _ => None,
    }
}

fn fit_of(label: Option<&str>) -> PathFit {
    match label {
        Some("Perfect") => PathFit::Perfect,
        Some("Good") => PathFit::Good,
        Some("Marginal") => PathFit::Marginal,
        Some("TooTight") => PathFit::TooTight,
        _ => PathFit::Unknown,
    }
}

/// The plan from llmfit's JSON, or why it could not be read.
pub fn parse_plan(json: &str) -> Result<Plan, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("not JSON: {e}"))?;
    let paths = v["run_paths"]
        .as_array()
        .ok_or_else(|| "no run_paths in the answer".to_string())?;
    let gb = |m: &Value, k: &str| m[k].as_f64().map(|n| n as f32);
    let paths = paths
        .iter()
        .filter_map(|p| {
            let path = path_of(p["path"].as_str()?)?;
            let m = &p["minimum"];
            Some(PathEstimate {
                path,
                feasible: p["feasible"].as_bool().unwrap_or(false),
                fit: fit_of(p["fit_level"].as_str()),
                tps: p["estimated_tps"].as_f64().map(|n| n as f32),
                min_vram_gb: gb(m, "vram_gb"),
                min_ram_gb: gb(m, "ram_gb"),
                min_cores: m["cpu_cores"].as_u64().and_then(|n| u32::try_from(n).ok()),
            })
        })
        .collect();
    Ok(Plan {
        context: v["context"].as_u64().unwrap_or(0),
        quant: v["quantization"].as_str().unwrap_or("").to_string(),
        paths,
    })
}
