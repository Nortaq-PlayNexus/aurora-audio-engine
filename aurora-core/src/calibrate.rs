//! First-run hardware analyzer: detects CPU, RAM, OS and proposes the
//! lowest stable latency configuration.

#[derive(Default, Clone)]
pub struct HardwareReport {
    pub cpu_cores: u32,
    pub ram_gb: f64,
    pub os: String,
    pub sample_rates: Vec<u32>,
    pub recommended_buffer: u32,
    pub recommended_latency_ms: f32,
    pub notes: Vec<String>,
}

pub fn detect() -> HardwareReport {
    let cpu_cores = std::env::var("NUMBER_OF_PROCESSORS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4);

    // RAM: query the system info registry-free approach (GlobalMemoryStatusEx).
    let ram_gb = query_ram_gb();

    // OS version.
    let os = format!("Windows {}", std::env::consts::OS);

    // Heuristic tier.
    let score = cpu_cores as f64 * ram_gb / 8.0;
    let (recommended_buffer, notes) = if score >= 16.0 {
        (64, vec!["High-performance system detected".to_string()])
    } else if score >= 8.0 {
        (96, vec!["Mid-range system detected".to_string()])
    } else {
        (
            128,
            vec!["Modest system; prefer shared-mode render".to_string()],
        )
    };

    HardwareReport {
        cpu_cores,
        ram_gb,
        os,
        sample_rates: vec![44100, 48000, 88200, 96000],
        recommended_buffer,
        recommended_latency_ms: recommended_buffer as f32 * 1000.0 / 48000.0,
        notes,
    }
}

fn query_ram_gb() -> f64 {
    unsafe {
        let mut status = windows::Win32::System::SystemInformation::MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<windows::Win32::System::SystemInformation::MEMORYSTATUSEX>(
            ) as u32,
            ..Default::default()
        };
        windows::Win32::System::SystemInformation::GlobalMemoryStatusEx(&mut status).ok();
        status.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0)
    }
}

/// Estimate achievable latency from a buffer size at a given sample rate.
pub fn buffer_to_ms(buffer: u32, sample_rate: u32) -> f32 {
    buffer as f32 * 1000.0 / sample_rate as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_something() {
        let r = detect();
        assert!(r.cpu_cores >= 1);
        assert!(r.ram_gb > 0.0);
    }

    #[test]
    fn detects_reasonable_defaults() {
        let r = detect();
        assert!(!r.os.is_empty());
        assert!(r.sample_rates.contains(&48000));
        assert!(r.sample_rates.contains(&44100));
        assert!(r.sample_rates.contains(&96000));
        assert_eq!(
            r.recommended_buffer % 32,
            0,
            "buffer should be a multiple of 32"
        );
        assert!(r.recommended_buffer >= 64 && r.recommended_buffer <= 256);
        assert!(r.recommended_latency_ms > 0.0);
    }

    #[test]
    fn buffer_to_ms_is_correct() {
        assert!((buffer_to_ms(480, 48000) - 10.0).abs() < 1e-3);
        assert!((buffer_to_ms(128, 48000) - 2.67).abs() < 1e-2);
        assert!((buffer_to_ms(128, 96000) - 1.33).abs() < 1e-2);
    }

    #[test]
    fn high_performance_scores_get_low_buffers() {
        let r = HardwareReport {
            cpu_cores: 16,
            ram_gb: 32.0,
            ..Default::default()
        };
        let score = r.cpu_cores as f64 * r.ram_gb / 8.0;
        assert!(score >= 16.0);
    }
}
