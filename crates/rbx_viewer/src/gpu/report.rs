//! What a device holds, summed by label from its allocator, so a leak
//! shows up as the one label that keeps growing. `RBXVIEW_GPU_REPORT=1`
//! prints it after every scene build and rebuild (see [`log`]).

use std::collections::HashMap;

/// Every live allocation of one label.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) count: u32,
    pub(crate) bytes: u64,
}

/// The device's live allocations by label, `None` where its backend keeps
/// no allocator report (Metal, GL, the no-op device).
pub(crate) fn by_label(device: &wgpu::Device) -> Option<HashMap<String, Held>> {
    let report = device.generate_allocator_report()?;
    let mut labels: HashMap<String, Held> = HashMap::new();
    for allocation in report.allocations {
        let held = labels.entry(allocation.name).or_default();
        held.count += 1;
        held.bytes += allocation.size;
    }
    Some(labels)
}

/// Prints the device's total and its biggest labels, when
/// `RBXVIEW_GPU_REPORT` is set.
pub(crate) fn log(device: &wgpu::Device, after: &str) {
    if std::env::var_os("RBXVIEW_GPU_REPORT").is_none() {
        return;
    }
    let Some(labels) = by_label(device) else {
        return;
    };
    let mut labels: Vec<_> = labels.into_iter().collect();
    labels.sort_by_key(|(_, held)| std::cmp::Reverse(held.bytes));
    let total: u64 = labels.iter().map(|(_, held)| held.bytes).sum();
    let count: u32 = labels.iter().map(|(_, held)| held.count).sum();
    let top: Vec<String> = labels
        .iter()
        .take(12)
        .map(|(label, held)| format!("{label} {}x {} KB", held.count, held.bytes / 1024))
        .collect();
    eprintln!(
        "rbxview: GPU after {after}: {count} allocations, {} MB; {}",
        total >> 20,
        top.join(", ")
    );
}
