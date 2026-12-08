//! Thread-safe cache of per-volume-pair CoW reflink capability probes.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use std::collections::HashMap;
use std::sync::RwLock;

use crate::VolumeId;

/// Caches `(source_volume, destination_volume) -> bool` CoW reflink probe
/// results so non-CoW filesystems (`ext4`, `tmpfs`, `NTFS`) or cross-volume
/// pairs short-circuit after the first probe.
///
/// ```
/// use vibe_reflink::{CapabilityCache, VolumeId};
///
/// let cache = CapabilityCache::new();
/// let a = VolumeId::from_raw(1);
/// let b = VolumeId::from_raw(2);
/// assert_eq!(cache.get(a, b), None);
/// cache.record(a, b, false);
/// assert_eq!(cache.get(a, b), Some(false));
/// assert_eq!(cache.len(), 1);
/// ```
#[derive(Debug, Default)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS"
)]
pub struct CapabilityCache {
    entries: RwLock<HashMap<(VolumeId, VolumeId), bool>>,
    #[cfg(windows)]
    clusters: RwLock<HashMap<VolumeId, u64>>,
}

impl CapabilityCache {
    /// Create an empty [`CapabilityCache`].
    ///
    /// ```
    /// use vibe_reflink::CapabilityCache;
    ///
    /// let cache = CapabilityCache::new();
    /// assert!(cache.is_empty());
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Look up a previously recorded CoW probe result for `(src_vol, dst_vol)`.
    ///
    /// ```
    /// use vibe_reflink::{CapabilityCache, VolumeId};
    ///
    /// let cache = CapabilityCache::new();
    /// let vol = VolumeId::from_raw(10);
    /// assert_eq!(cache.get(vol, vol), None);
    /// cache.record(vol, vol, true);
    /// assert_eq!(cache.get(vol, vol), Some(true));
    /// ```
    #[must_use]
    pub fn get(&self, src_vol: VolumeId, dst_vol: VolumeId) -> Option<bool> {
        let guard = self
            .entries
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.get(&(src_vol, dst_vol)).copied()
    }

    /// Record whether CoW reflink is supported for `(src_vol, dst_vol)`.
    ///
    /// ```
    /// use vibe_reflink::{CapabilityCache, VolumeId};
    ///
    /// let cache = CapabilityCache::new();
    /// let vol = VolumeId::from_raw(3);
    /// cache.record(vol, vol, false);
    /// assert_eq!(cache.get(vol, vol), Some(false));
    /// ```
    pub fn record(&self, src_vol: VolumeId, dst_vol: VolumeId, supported: bool) {
        let mut guard = self
            .entries
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert((src_vol, dst_vol), supported);
    }

    /// Return the allocation unit in bytes for the Windows volume containing `path`.
    /// `volume` must identify that same volume for the lifetime of this cache.
    ///
    /// ```
    /// # #[cfg(windows)] {
    /// let dir = tempfile::tempdir().unwrap();
    /// let volume = vibe_reflink::volume_id(dir.path()).unwrap();
    /// let cache = vibe_reflink::CapabilityCache::new();
    /// assert!(cache.cluster_size(volume, dir.path()).unwrap() > 0);
    /// # }
    /// ```
    #[cfg(windows)]
    pub fn cluster_size(&self, volume: VolumeId, path: &std::path::Path) -> std::io::Result<u64> {
        if let Some(size) = self
            .clusters
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&volume)
        {
            return Ok(*size);
        }
        let mut clusters = self.clusters.write().unwrap_or_else(|e| e.into_inner());
        match clusters.entry(volume) {
            std::collections::hash_map::Entry::Occupied(e) => Ok(*e.get()),
            std::collections::hash_map::Entry::Vacant(e) => {
                Ok(*e.insert(crate::platform::volume_cluster_size(path)?))
            }
        }
    }

    /// Remove all cached probe entries.
    ///
    /// ```
    /// use vibe_reflink::{CapabilityCache, VolumeId};
    ///
    /// let cache = CapabilityCache::new();
    /// cache.record(VolumeId::from_raw(1), VolumeId::from_raw(1), true);
    /// cache.clear();
    /// assert!(cache.is_empty());
    /// ```
    pub fn clear(&self) {
        let mut guard = self
            .entries
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.clear();
        #[cfg(windows)]
        self.clusters
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Return the number of cached `(src_vol, dst_vol)` pairs.
    ///
    /// ```
    /// use vibe_reflink::{CapabilityCache, VolumeId};
    ///
    /// let cache = CapabilityCache::new();
    /// assert_eq!(cache.len(), 0);
    /// cache.record(VolumeId::from_raw(1), VolumeId::from_raw(2), false);
    /// assert_eq!(cache.len(), 1);
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        let guard = self
            .entries
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.len()
    }

    /// Return `true` when no probe results have been cached yet.
    ///
    /// ```
    /// use vibe_reflink::CapabilityCache;
    ///
    /// assert!(CapabilityCache::new().is_empty());
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
