//! How busy this computer is, and the addresses it can be woken by.

use std::path::Path;

use crucible_proto::{Load, Shape};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, Networks, Product, System};

/// `data` is the folder of Crucible's data: its drive is the one that fills up.
pub async fn now(data: &Path) -> Load {
    let disk = Load {
        disk_free: crucible_disk::free(data).unwrap_or_default(),
        disk_total: crucible_disk::total(data).unwrap_or_default(),
        system: System::long_os_version().or_else(|_| System::name()).unwrap_or_default(),
        up: System::uptime().unwrap_or_default(),
        cpus: std::thread::available_parallelism()
            .map_or(0, |it| u16::try_from(it.get()).unwrap_or(u16::MAX)),
        shape: Some(shape()),
        drives: crate::drives::all(data).await,
        ..Load::default()
    };
    let Ok(mut system) = System::new() else { return disk };
    // The processors are measured over a short while, not at one moment.
    system.refresh_cpu_usage();
    tokio::time::sleep(MINIMUM_CPU_UPDATE_INTERVAL).await;
    system.refresh_cpu_usage();
    system.refresh_memory();
    let cards = Networks::new_with_refreshed_list().map(|networks| {
        wake(
            networks
                .iter()
                .map(|(name, data)| (name.to_string_lossy().into_owned(), data.mac_address().to_string())),
        )
    });
    let mut load = Load {
        cpu: system.global_cpu_usage().round().clamp(0.0, 100.0) as u8,
        memory_used: system.used_memory(),
        memory_total: system.total_memory(),
        wake: cards.unwrap_or_default(),
        ..disk
    };
    load.strain = crate::strain::now(&load, crate::engine::now()).await;
    load
}

fn shape() -> Shape {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    if cfg!(target_os = "linux") {
        return shape_of_linux(&read("/proc/version"), &read("/sys/class/dmi/id/chassis_type"));
    }
    match Product::name() {
        Ok(name) if name.contains("MacBook") => Shape::Laptop,
        Ok(name) if name.contains("Macmini") => Shape::Small,
        _ => Shape::Desktop,
    }
}

/// By what the kernel says about itself, and by the number that SMBIOS has for the case.
fn shape_of_linux(kernel: &str, case: &str) -> Shape {
    if kernel.to_lowercase().contains("microsoft") {
        return Shape::Linux;
    }
    match case.trim() {
        "3" | "4" | "5" | "6" | "7" | "13" => Shape::Desktop,
        "8" | "9" | "10" | "14" | "31" | "32" => Shape::Laptop,
        "35" => Shape::Small,
        _ => Shape::Server,
    }
}

/// The addresses of real cards, once each: not the loopback, not the empty one.
fn wake(cards: impl Iterator<Item = (String, String)>) -> Vec<String> {
    let mut found: Vec<String> = cards
        .filter(|(name, _)| !name.starts_with("lo") && !name.contains("Loopback"))
        .map(|(_, address)| address.to_lowercase())
        .filter(|address| address.len() == 17 && address != "00:00:00:00:00:00")
        .collect();
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_cards_can_wake_a_computer() {
        let cards = [
            ("lo", "00:00:00:00:00:00".to_owned()),
            ("eth0", "A8:A1:59:12:34:56".to_owned()),
            ("wlan0", "00:00:00:00:00:00".to_owned()),
            ("br0", "a8:a1:59:12:34:56".to_owned()),
        ];
        assert_eq!(
            wake(cards.iter().map(|(name, it)| ((*name).to_owned(), it.clone()))),
            ["a8:a1:59:12:34:56"]
        );
    }

    #[test]
    fn linux_says_what_kind_of_computer_it_is() {
        assert_eq!(shape_of_linux("Linux version 6.6.87.2-microsoft-standard-WSL2", ""), Shape::Linux);
        assert_eq!(shape_of_linux("Linux version 6.12.0", "10\n"), Shape::Laptop);
        assert_eq!(shape_of_linux("Linux version 6.12.0", "3\n"), Shape::Desktop);
        assert_eq!(shape_of_linux("Linux version 6.12.0", ""), Shape::Server);
    }

    #[tokio::test]
    async fn the_load_says_what_it_can() {
        let load = now(&std::env::temp_dir()).await;
        assert!(load.memory_total > 0 && load.memory_used <= load.memory_total);
        assert!(load.disk_total > 0 && load.disk_free <= load.disk_total);
        assert!(load.cpu <= 100 && load.cpus > 0);
    }
}
