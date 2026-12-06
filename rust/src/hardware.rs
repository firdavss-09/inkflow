//! Mobile Anti-Crash Hardware Profiler.
//!
//! Detects device RAM and CPU cores (via `sysinfo`) and decides which local
//! models the device can safely run without an OOM crash. The llama.cpp
//! golden standard is used everywhere: GGUF Q4_K_M + KV-Cache q8_0
//! (`-ctk q8_0 -ctv q8_0`) + mmap.

use serde::Serialize;
use sysinfo::System;

/// RAM tier of the device. Local models are only allowed on Tier::Light
/// and Tier::Pro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Tier {
    /// < 6 GB RAM: local models blocked, Cloud API only.
    CloudOnly,
    /// 6-8 GB RAM: only the 1.5B model.
    Light,
    /// 12+ GB RAM: 1.5B and 3B models.
    Pro,
}

impl Tier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Tier::CloudOnly => "CloudOnly",
            Tier::Light => "Light",
            Tier::Pro => "Pro",
        }
    }
}

/// One local model that may run on a device.
#[derive(Debug, Clone, Serialize)]
pub struct Model {
    pub name: String,
    pub size_gb: f64,
    pub context: u32,
    /// llama.cpp server flags for this model (golden standard).
    pub llama_flags: String,
}

pub const MODEL_1_5B: &str = "Qwen2.5-1.5B-Instruct-Q4_K_M.gguf";
pub const MODEL_3B: &str = "Qwen2.5-3B-Instruct-Q4_K_M.gguf";

pub fn model_1_5b() -> Model {
    Model {
        name: MODEL_1_5B.to_string(),
        size_gb: 1.0,
        context: 2048,
        llama_flags: "-c 2048 -ctk q8_0 -ctv q8_0 --mmap".to_string(),
    }
}

pub fn model_3b() -> Model {
    Model {
        name: MODEL_3B.to_string(),
        size_gb: 1.9,
        context: 4096,
        llama_flags: "-c 4096 -ctk q8_0 -ctv q8_0 --mmap".to_string(),
    }
}

/// Full hardware profile of the current device.
#[derive(Debug, Clone, Serialize)]
pub struct HardwareProfile {
    pub tier: Tier,
    pub total_ram_gb: f64,
    pub total_ram_bytes: u64,
    pub cpu_cores: usize,
    pub allowed_models: Vec<Model>,
    pub blocked_models: Vec<String>,
    /// llama.cpp flags for the largest allowed local model (empty when none).
    pub llama_flags: Vec<String>,
    /// Human-readable note (e.g. CloudOnly message, Pro unlock hint).
    pub note: String,
}

/// Decide the tier from total RAM in bytes. Pure function, unit-tested.
pub fn tier_for_ram(total_ram_bytes: u64) -> Tier {
    const GB: u64 = 1024 * 1024 * 1024;
    if total_ram_bytes < 6 * GB {
        Tier::CloudOnly
    } else if total_ram_bytes < 12 * GB {
        Tier::Light
    } else {
        Tier::Pro
    }
}

pub fn profile_for_ram(total_ram_bytes: u64, cpu_cores: usize) -> HardwareProfile {
    let tier = tier_for_ram(total_ram_bytes);
    let total_ram_gb = ((total_ram_bytes as f64) / (1024.0 * 1024.0 * 1024.0) * 100.0).round() / 100.0;
    let (allowed, blocked, note) = match tier {
        Tier::CloudOnly => (
            vec![],
            vec![MODEL_1_5B.to_string(), MODEL_3B.to_string()],
            "Qurilmangiz lokal modellarni ko\u{2018}tara olmaydi. Iltimos, Cloud API kaliti kiriting."
                .to_string(),
        ),
        Tier::Light => {
            let mut note = String::new();
            if total_ram_bytes >= 8 * 1024 * 1024 * 1024 {
                note = "Pro tier (3B model) 12 GB RAM dan boshlab ochiladi.".to_string();
            }
            (
                vec![model_1_5b()],
                vec![MODEL_3B.to_string()],
                note,
            )
        }
        Tier::Pro => (
            vec![model_1_5b(), model_3b()],
            vec![],
            String::new(),
        ),
    };
    let llama_flags = allowed.iter().map(|m| m.llama_flags.clone()).collect();
    HardwareProfile {
        tier,
        total_ram_gb,
        total_ram_bytes,
        cpu_cores,
        allowed_models: allowed,
        blocked_models: blocked,
        llama_flags,
        note,
    }
}

/// Detect the real device profile with sysinfo.
pub fn detect() -> HardwareProfile {
    let mut sys = System::new_all();
    sys.refresh_all();
    let total_ram_bytes = sys.total_memory();
    let cpu_cores = sys.cpus().len();
    let cpu_cores = if cpu_cores == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    } else {
        cpu_cores
    };
    profile_for_ram(total_ram_bytes, cpu_cores)
}

/// Is this model allowed on this profile?
pub fn model_allowed(profile: &HardwareProfile, model_name: &str) -> bool {
    profile
        .allowed_models
        .iter()
        .any(|m| m.name == model_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn tier_boundaries() {
        assert_eq!(tier_for_ram(4 * GB), Tier::CloudOnly);
        assert_eq!(tier_for_ram(6 * GB - 1), Tier::CloudOnly);
        assert_eq!(tier_for_ram(6 * GB), Tier::Light);
        assert_eq!(tier_for_ram(8 * GB), Tier::Light);
        assert_eq!(tier_for_ram(11 * GB), Tier::Light);
        assert_eq!(tier_for_ram(12 * GB), Tier::Pro);
        assert_eq!(tier_for_ram(16 * GB), Tier::Pro);
    }

    #[test]
    fn cloud_only_blocks_everything() {
        let p = profile_for_ram(4 * GB, 8);
        assert!(p.allowed_models.is_empty());
        assert_eq!(p.blocked_models.len(), 2);
        assert!(p.note.contains("Cloud API"));
    }

    #[test]
    fn light_allows_only_1_5b() {
        let p = profile_for_ram(7 * GB, 8);
        assert_eq!(p.allowed_models.len(), 1);
        assert_eq!(p.allowed_models[0].name, MODEL_1_5B);
        assert!(p.llama_flags[0].contains("-ctk q8_0"));
        assert!(p.llama_flags[0].contains("-ctv q8_0"));
        assert!(p.llama_flags[0].contains("--mmap"));
    }

    #[test]
    fn pro_allows_both() {
        let p = profile_for_ram(16 * GB, 8);
        assert_eq!(p.allowed_models.len(), 2);
        assert!(model_allowed(&p, MODEL_3B));
    }

    #[test]
    fn eight_to_twelve_gb_is_light_with_note() {
        let p = profile_for_ram(10 * GB, 8);
        assert_eq!(p.tier, Tier::Light);
        assert!(p.note.contains("12 GB"));
    }
}
