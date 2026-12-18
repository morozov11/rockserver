//! Content ETags and owner-scoped monotonic revisions for dashboard snapshots.
//!
//! The snapshot carries a volatile `generated_at` timestamp on every read. Identity is
//! derived from all semantic snapshot fields only, so two reads of identical data keep
//! the same strong ETag and revision and never force a device redraw.

use std::{
    collections::HashMap,
    fmt::Write,
    sync::{Arc, Mutex},
};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::dashboard::model::DashboardSnapshot;

/// Upper bound of owner revision entries kept in process-local memory.
const MAX_TRACKED_OWNERS: usize = 10_000;

/// Computes the strong content ETag of a dashboard snapshot, excluding `generated_at`.
pub fn snapshot_etag(snapshot: &DashboardSnapshot) -> String {
    let mut content = snapshot.clone();
    content.generated_at.clear();
    let bytes = serde_json::to_vec(&content).expect("dashboard snapshot serializes");
    let digest = Sha256::digest(bytes);
    let mut etag = String::with_capacity(74);
    etag.push_str("\"sha256:");
    for byte in digest {
        write!(&mut etag, "{byte:02x}").expect("writing to String cannot fail");
    }
    etag.push('"');
    etag
}

struct OwnerRevision {
    etag: String,
    revision: u64,
}

/// Process-local, owner-scoped monotonic revisions keyed by content ETag.
///
/// State is shared across all router clones, so HTTP reads and control-socket pushes for
/// one owner observe one revision sequence. The map is bounded to avoid unbounded memory
/// growth from historic owners; evicting an idle owner resets only that owner's counter.
#[derive(Clone, Default)]
pub struct DashboardRevisions {
    state: Arc<Mutex<HashMap<Uuid, OwnerRevision>>>,
}

impl DashboardRevisions {
    /// Records one observation and returns the owner's revision for this content ETag.
    ///
    /// The first observation returns `1`. Repeating the same ETag returns the existing
    /// revision; a different ETag advances the owner's revision by one.
    pub fn observe(&self, owner: Uuid, etag: &str) -> u64 {
        let mut state = self
            .state
            .lock()
            .expect("dashboard revision mutex is not poisoned");
        if let Some(existing) = state.get_mut(&owner) {
            if existing.etag == etag {
                return existing.revision;
            }
            existing.etag.clear();
            existing.etag.push_str(etag);
            existing.revision = existing.revision.saturating_add(1);
            return existing.revision;
        }
        if state.len() >= MAX_TRACKED_OWNERS
            && let Some(evicted) = state.keys().next().copied()
        {
            state.remove(&evicted);
        }
        state.insert(
            owner,
            OwnerRevision {
                etag: etag.to_owned(),
                revision: 1,
            },
        );
        1
    }
}

#[cfg(test)]
#[path = "revision_tests.rs"]
mod tests;
