//! Single-flight read-only status probes for Studio's default Flow profile.
use crate::services::gflow::{self, Status};
use std::{
    future::Future,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{sync::OwnedMutexGuard, task::JoinHandle};

const CACHE_TTL: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct GflowStatusCache {
    cached: Mutex<Option<(Instant, Status)>>,
    probe: Arc<tokio::sync::Mutex<()>>,
}

impl GflowStatusCache {
    fn fresh(&self) -> Option<Status> {
        let guard = self.cached.lock().ok()?;
        let (at, status) = guard.as_ref()?;
        (at.elapsed() < CACHE_TTL).then(|| status.clone())
    }

    fn spawn_probe(
        self: &Arc<Self>,
        permit: OwnedMutexGuard<()>,
        probe: impl Future<Output = Status> + Send + 'static,
    ) -> JoinHandle<Status> {
        let cache = Arc::clone(self);
        // A disconnected HTTP caller must not unlock the gate while the
        // underlying blocking gflow child is still running.
        tokio::spawn(async move {
            let status = probe.await;
            if let Ok(mut guard) = cache.cached.lock() {
                *guard = Some((Instant::now(), status.clone()));
            }
            drop(permit);
            status
        })
    }

    fn warm(self: &Arc<Self>, probe: impl Future<Output = Status> + Send + 'static) -> bool {
        let Ok(permit) = Arc::clone(&self.probe).try_lock_owned() else {
            return false;
        };
        if self.fresh().is_some() {
            return false;
        }
        drop(self.spawn_probe(permit, probe));
        true
    }

    async fn get_or_load(
        self: &Arc<Self>,
        force: bool,
        probe: impl Future<Output = Status> + Send + 'static,
    ) -> Option<Status> {
        if !force && let Some(status) = self.fresh() {
            return Some(status);
        }
        let permit = Arc::clone(&self.probe).lock_owned().await;
        // A background warm or another detail request may have completed.
        if !force && let Some(status) = self.fresh() {
            return Some(status);
        }
        self.spawn_probe(permit, probe).await.ok()
    }

    pub(super) fn cached_or_fast(self: &Arc<Self>, root: &Path) -> Status {
        if let Some(status) = self.fresh() {
            return status;
        }
        let fast = gflow::status_fast_local(root);
        if fast.installed {
            let root_owned = root.to_path_buf();
            self.warm(async move { gflow::status(&root_owned, false).await });
        }
        fast
    }

    pub(super) async fn status(
        self: &Arc<Self>,
        root: &Path,
        force: bool,
        check_latest: bool,
    ) -> Status {
        let root_owned = root.to_path_buf();
        self.get_or_load(force, async move {
            gflow::status(&root_owned, check_latest).await
        })
        .await
        .unwrap_or_else(|| gflow::status_fast_local(root))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{sync::oneshot, time::timeout};

    fn fixture(detail: &str) -> Status {
        Status {
            installed: true,
            binary_path: Some("fixture-gflow".to_owned()),
            version: Some("0.125.0".to_owned()),
            latest_version: None,
            update_available: false,
            authenticated: true,
            auth_detail: detail.to_owned(),
            credits: None,
            submodule_present: true,
            uv_available: true,
        }
    }

    #[tokio::test]
    async fn cold_detail_shares_warming_probe() {
        let cache = Arc::new(GflowStatusCache::default());
        let (started_tx, started_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        assert!(cache.warm(async move {
            started_tx.send(()).unwrap();
            release_rx.await.unwrap();
            fixture("warm")
        }));
        timeout(Duration::from_secs(2), started_rx)
            .await
            .unwrap()
            .unwrap();
        assert!(!cache.warm(async { fixture("duplicate warm") }));

        let detail = cache.get_or_load(false, async { fixture("duplicate detail") });
        tokio::pin!(detail);
        assert!(
            timeout(Duration::from_millis(20), &mut detail)
                .await
                .is_err()
        );
        release_tx.send(()).unwrap();
        assert_eq!(
            timeout(Duration::from_secs(2), detail).await.unwrap(),
            Some(fixture("warm"))
        );
        assert_eq!(cache.fresh(), Some(fixture("warm")));
        assert!(!cache.warm(async { fixture("already cached") }));
    }

    #[tokio::test]
    async fn explicit_refresh_waits_for_warm_and_replaces_result() {
        let cache = Arc::new(GflowStatusCache::default());
        let (started_tx, started_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        assert!(cache.warm(async move {
            started_tx.send(()).unwrap();
            release_rx.await.unwrap();
            fixture("older")
        }));
        timeout(Duration::from_secs(2), started_rx)
            .await
            .unwrap()
            .unwrap();

        let refresh = cache.get_or_load(true, async { fixture("newer") });
        tokio::pin!(refresh);
        assert!(
            timeout(Duration::from_millis(20), &mut refresh)
                .await
                .is_err()
        );
        release_tx.send(()).unwrap();
        assert_eq!(
            timeout(Duration::from_secs(2), refresh).await.unwrap(),
            Some(fixture("newer"))
        );
        assert_eq!(cache.fresh(), Some(fixture("newer")));
    }

    #[tokio::test]
    async fn dropped_request_does_not_release_active_probe() {
        let cache = Arc::new(GflowStatusCache::default());
        let (started_tx, started_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        let waiter_cache = Arc::clone(&cache);
        let waiter = tokio::spawn(async move {
            waiter_cache
                .get_or_load(false, async move {
                    started_tx.send(()).unwrap();
                    release_rx.await.unwrap();
                    fixture("completed")
                })
                .await
        });
        timeout(Duration::from_secs(2), started_rx)
            .await
            .unwrap()
            .unwrap();
        waiter.abort();
        assert!(waiter.await.unwrap_err().is_cancelled());
        assert!(!cache.warm(async { fixture("duplicate") }));
        release_tx.send(()).unwrap();
        assert_eq!(
            timeout(
                Duration::from_secs(2),
                cache.get_or_load(false, async { fixture("duplicate") })
            )
            .await
            .unwrap(),
            Some(fixture("completed"))
        );
    }
}
