//! SigmaOS Driver Framework
//!
//! Driver registration, device matching by compatible ID, and the
//! probe/bind/remove lifecycle used by the device model.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// Driver lifecycle errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DriverError {
    #[error("duplicate driver name: {0}")]
    DuplicateDriver(String),
    #[error("driver not found: {0}")]
    NotFound(String),
    #[error("driver already bound to device {device}: {driver}")]
    AlreadyBound { driver: String, device: String },
    #[error("driver probe failed: {0}")]
    ProbeFailed(String),
}

/// A hardware device presented to drivers for matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Stable device identifier (e.g. PCI BDF or MMIO base).
    pub id: String,
    /// Compatible strings from firmware/ACPI/DT, most-specific first.
    pub compatible: Vec<String>,
}

/// State of a registered driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverState {
    Registered,
    Bound,
    Suspended,
    Removed,
}

/// A driver implementation registered with the framework.
#[derive(Debug)]
pub struct Driver {
    pub name: String,
    /// Compatible IDs this driver claims, in preference order.
    pub compatibles: Vec<String>,
    pub state: DriverState,
    /// Device this driver is bound to, if any.
    pub bound_device: Option<String>,
}

impl Driver {
    pub fn new(name: &str, compatibles: &[&str]) -> Self {
        Self {
            name: name.to_string(),
            compatibles: compatibles.iter().map(|s| s.to_string()).collect(),
            state: DriverState::Registered,
            bound_device: None,
        }
    }

    /// Score how well this driver matches a device: index of first
    /// compatible string found, or None. Lower is better.
    pub fn match_score(&self, dev: &Device) -> Option<usize> {
        self.compatibles
            .iter()
            .position(|c| dev.compatible.iter().any(|d| d == c))
            .or_else(|| {
                // Fall back: driver compatible is a suffix of a device
                // compatible (e.g. "pci1638,beef" matches "pci1638,beef,rev2").
                self.compatibles.iter().position(|c| {
                    dev.compatible
                        .iter()
                        .any(|d| d.starts_with(&format!("{c},")) || d == c)
                })
            })
    }
}

/// The driver registry.
#[derive(Debug, Default)]
pub struct DriverFramework {
    drivers: BTreeMap<String, Driver>,
}

impl DriverFramework {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a driver. Fails on duplicate names.
    pub fn register(&mut self, driver: Driver) -> Result<(), DriverError> {
        if self.drivers.contains_key(&driver.name) {
            return Err(DriverError::DuplicateDriver(driver.name));
        }
        self.drivers.insert(driver.name.clone(), driver);
        Ok(())
    }

    /// Find the best-matching registered driver for a device.
    /// Returns (driver_name, score) with lowest score winning.
    pub fn best_match(&self, dev: &Device) -> Option<(&Driver, usize)> {
        self.drivers
            .values()
            .filter_map(|d| d.match_score(dev).map(|s| (d, s)))
            .min_by_key(|(_, s)| *s)
    }

    /// Bind a driver to a device (probe → bind lifecycle).
    pub fn bind(&mut self, driver_name: &str, dev: &Device) -> Result<(), DriverError> {
        let score = self
            .drivers
            .get(driver_name)
            .and_then(|d| d.match_score(dev))
            .ok_or_else(|| {
                DriverError::ProbeFailed(format!("{driver_name} does not match {}", dev.id))
            })?;
        let _ = score;

        // Ensure no other driver already bound to this device.
        if let Some(existing) = self
            .drivers
            .values()
            .find(|d| d.bound_device.as_deref() == Some(dev.id.as_str()))
        {
            return Err(DriverError::AlreadyBound {
                driver: existing.name.clone(),
                device: dev.id.clone(),
            });
        }

        let d = self
            .drivers
            .get_mut(driver_name)
            .ok_or_else(|| DriverError::NotFound(driver_name.to_string()))?;
        d.state = DriverState::Bound;
        d.bound_device = Some(dev.id.clone());
        Ok(())
    }

    /// Unbind a driver from its device.
    pub fn unbind(&mut self, driver_name: &str) -> Result<(), DriverError> {
        let d = self
            .drivers
            .get_mut(driver_name)
            .ok_or_else(|| DriverError::NotFound(driver_name.to_string()))?;
        d.state = DriverState::Registered;
        d.bound_device = None;
        Ok(())
    }

    /// Suspend a bound driver.
    pub fn suspend(&mut self, driver_name: &str) -> Result<(), DriverError> {
        let d = self
            .drivers
            .get_mut(driver_name)
            .ok_or_else(|| DriverError::NotFound(driver_name.to_string()))?;
        if d.state != DriverState::Bound {
            return Err(DriverError::ProbeFailed(format!(
                "{driver_name} is not bound"
            )));
        }
        d.state = DriverState::Suspended;
        Ok(())
    }

    /// Remove a driver from the registry entirely.
    pub fn remove(&mut self, driver_name: &str) -> Result<Driver, DriverError> {
        let mut d = self
            .drivers
            .remove(driver_name)
            .ok_or_else(|| DriverError::NotFound(driver_name.to_string()))?;
        d.state = DriverState::Removed;
        Ok(d)
    }

    pub fn get(&self, name: &str) -> Option<&Driver> {
        self.drivers.get(name)
    }

    pub fn len(&self) -> usize {
        self.drivers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.drivers.is_empty()
    }
}

impl fmt::Display for DriverFramework {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for d in self.drivers.values() {
            writeln!(
                f,
                "{} ({:?}){}",
                d.name,
                d.state,
                d.bound_device
                    .as_ref()
                    .map(|dev| format!(" -> {dev}"))
                    .unwrap_or_default()
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, compat: &[&str]) -> Device {
        Device {
            id: id.into(),
            compatible: compat.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn register_and_match() {
        let mut fw = DriverFramework::new();
        fw.register(Driver::new("nvme", &["pci8086,7d0b", "nvme,generic"]))
            .unwrap();
        let d = dev("0000:00:1f.0", &["pci8086,7d0b", "nvme,generic"]);
        let (drv, score) = fw.best_match(&d).unwrap();
        assert_eq!(drv.name, "nvme");
        assert_eq!(score, 0);
    }

    #[test]
    fn suffix_compatible_matches() {
        let mut fw = DriverFramework::new();
        fw.register(Driver::new("usb", &["usb,ehci"])).unwrap();
        let d = dev("usb-1", &["usb,ehci,rev2"]);
        assert!(fw.best_match(&d).is_some());
    }

    #[test]
    fn duplicate_register_fails() {
        let mut fw = DriverFramework::new();
        fw.register(Driver::new("a", &["x"])).unwrap();
        assert_eq!(
            fw.register(Driver::new("a", &["y"])),
            Err(DriverError::DuplicateDriver("a".into()))
        );
    }

    #[test]
    fn bind_unbind_lifecycle() {
        let mut fw = DriverFramework::new();
        fw.register(Driver::new("snd", &["hdaudio"])).unwrap();
        let d = dev("card0", &["hdaudio"]);
        fw.bind("snd", &d).unwrap();
        assert_eq!(fw.get("snd").unwrap().state, DriverState::Bound);
        assert_eq!(
            fw.get("snd").unwrap().bound_device.as_deref(),
            Some("card0")
        );

        // Second driver cannot bind same device.
        fw.register(Driver::new("snd2", &["hdaudio"])).unwrap();
        assert!(matches!(
            fw.bind("snd2", &d),
            Err(DriverError::AlreadyBound { .. })
        ));

        fw.unbind("snd").unwrap();
        assert_eq!(fw.get("snd").unwrap().state, DriverState::Registered);
    }

    #[test]
    fn suspend_requires_bound() {
        let mut fw = DriverFramework::new();
        fw.register(Driver::new("x", &["y"])).unwrap();
        assert!(fw.suspend("x").is_err());
    }

    #[test]
    fn remove_driver() {
        let mut fw = DriverFramework::new();
        fw.register(Driver::new("tmp", &["z"])).unwrap();
        let d = fw.remove("tmp").unwrap();
        assert_eq!(d.state, DriverState::Removed);
        assert!(fw.get("tmp").is_none());
    }
}
