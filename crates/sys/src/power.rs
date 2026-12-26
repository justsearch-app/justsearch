//! Whether this computer runs on mains power, for work that should wait for it.
use std::path::Path;

/// On mains, or without a battery of its own. An unreadable Windows status counts as battery.
pub fn on_mains() -> bool {
    #[cfg(target_os = "linux")]
    {
        mains_from(Path::new("/sys/class/power_supply"))
    }
    #[cfg(windows)]
    {
        use windows::System::Power::{BatteryStatus, PowerManager, PowerSupplyStatus};
        PowerManager::BatteryStatus().is_ok_and(|s| s == BatteryStatus::NotPresent)
            || PowerManager::PowerSupplyStatus().is_ok_and(|s| s != PowerSupplyStatus::NotPresent)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        false
    }
}

/// Linux's power supply listing: any adapter online, or no battery that powers the system
/// (a mouse's battery has scope Device and does not count). A kernel without the listing
/// has no supply to report: a computer without a battery.
pub fn mains_from(folder: &Path) -> bool {
    let read = |entry: &Path, name: &str| {
        std::fs::read_to_string(entry.join(name))
            .map(|text| text.trim().to_owned())
            .unwrap_or_default()
    };
    let Ok(entries) = std::fs::read_dir(folder) else {
        return true;
    };
    let mut battery = false;
    for entry in entries.flatten() {
        let entry = entry.path();
        let kind = read(&entry, "type");
        if kind == "Battery" {
            battery |= read(&entry, "scope") != "Device";
        } else if read(&entry, "online") == "1" {
            return true;
        }
    }
    !battery
}

#[cfg(test)]
mod tests {
    use super::mains_from;
    use std::fs;

    fn supply(root: &std::path::Path, name: &str, fields: &[(&str, &str)]) {
        let entry = root.join(name);
        fs::create_dir_all(&entry).ok();
        for (field, value) in fields {
            fs::write(entry.join(field), format!("{value}\n")).ok();
        }
    }

    #[test]
    fn mains_means_an_adapter_online_or_no_system_battery() {
        let root = std::env::temp_dir().join(format!("jsr-power-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).ok();
        assert!(mains_from(&root), "a desktop without any supply listed");
        supply(
            &root,
            "hidpp_battery_0",
            &[("type", "Battery"), ("scope", "Device")],
        );
        assert!(
            mains_from(&root),
            "a mouse battery does not power the computer"
        );
        supply(&root, "BAT0", &[("type", "Battery")]);
        supply(&root, "AC", &[("type", "Mains"), ("online", "0")]);
        assert!(!mains_from(&root), "a laptop on battery");
        supply(&root, "AC", &[("type", "Mains"), ("online", "1")]);
        assert!(mains_from(&root), "a laptop on mains");
        supply(&root, "AC", &[("online", "0")]);
        supply(
            &root,
            "ucsi-source-psy-USBC000:001",
            &[("type", "USB"), ("online", "1")],
        );
        assert!(mains_from(&root), "charging over USB-C");
        assert!(mains_from(&root.join("missing")), "no listing, no battery");
        let _ = fs::remove_dir_all(&root);
    }
}
