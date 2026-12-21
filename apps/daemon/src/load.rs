//! How busy this computer is, and the addresses it can be woken by.

use std::path::Path;

use crucible_proto::Load;
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, Networks, System};

/// `data` is the folder of Crucible's data: its drive is the one that fills up.
pub async fn now(data: &Path) -> Load {
    let disk = Load {
        disk_free: crucible_disk::free(data).unwrap_or_default(),
        disk_total: crucible_disk::total(data).unwrap_or_default(),
        system: System::long_os_version().or_else(|_| System::name()).unwrap_or_default(),
        up: System::uptime().unwrap_or_default(),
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
    Load {
        cpu: system.global_cpu_usage().round().clamp(0.0, 100.0) as u8,
        memory_used: system.used_memory(),
        memory_total: system.total_memory(),
        wake: cards.unwrap_or_default(),
        ..disk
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

    #[tokio::test]
    async fn the_load_says_what_it_can() {
        let load = now(&std::env::temp_dir()).await;
        assert!(load.memory_total > 0 && load.memory_used <= load.memory_total);
        assert!(load.disk_total > 0 && load.disk_free <= load.disk_total);
        assert!(load.cpu <= 100);
    }
}
