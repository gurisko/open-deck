use super::*;
use bmc_upgrade::offers::PackageOffer;
use bmc_upgrade::packages::{InstallablePackage, PackageProbeError, SystemPackageChange};

#[derive(Clone, Copy, Debug)]
enum Index {
    /// Offers `widget-weather` 1.0.0 → 1.1.0.
    Update,
    /// [`Index::Update`], and the built-in clock 1.0.0 → 1.1.0 as a user widget.
    UpdateWithClock,
    /// Holds `widget-weather` back for a newer core, changing nothing.
    NeedsCore,
    /// Rebuilds `widget-weather` 1.1.0 at the same version.
    Rebuilt,
    UpToDate,
}

/// Answers a widget-scope probe as scripted and records each scope applied.
#[derive(Debug)]
struct UpdateBackend {
    index: Index,
    apply_fails: bool,
    applied: std::sync::Mutex<Vec<UpgradeScope>>,
}

impl UpdateBackend {
    fn new(index: Index) -> Arc<Self> {
        Arc::new(Self {
            index,
            apply_fails: false,
            applied: std::sync::Mutex::default(),
        })
    }

    fn applied(&self) -> Vec<UpgradeScope> {
        self.applied
            .lock()
            .expect("BUG: apply log poisoned")
            .clone()
    }
}

fn widget_change(name: &str) -> SystemPackageChange {
    SystemPackageChange {
        name: name.to_owned(),
        version_from: Some("1.0.0".to_owned()),
        version_to: Some("1.1.0".to_owned()),
        category: Some("widget".to_owned()),
        changelog: None,
    }
}

fn offer(scope: &UpgradeScope, index: Index) -> PackageOffer {
    let changes = match index {
        Index::Update => vec![widget_change("widget-weather")],
        Index::UpdateWithClock => vec![
            widget_change("widget-weather"),
            widget_change("widget-clock"),
        ],
        Index::Rebuilt => vec![SystemPackageChange {
            version_from: Some("1.1.0".to_owned()),
            ..widget_change("widget-weather")
        }],
        Index::NeedsCore | Index::UpToDate => Vec::new(),
    };
    PackageOffer {
        index: bmc_nix::types::MergedIndex {
            packages: Vec::new(),
            by_name: std::collections::BTreeMap::new(),
            caches: std::collections::BTreeMap::new(),
        },
        manifest: bmc_nix::types::Manifest::default(),
        preview: bmc_upgrade::packages::PackagesPreview {
            changes,
            download_size_bytes: None,
            unpacked_size_bytes: None,
            bmc_version: None,
            bmc_changelog: None,
            widgets_stop_working: Vec::new(),
            widgets_need_system_update: match index {
                Index::NeedsCore => vec!["widget-weather".to_owned()],
                Index::Update | Index::UpdateWithClock | Index::Rebuilt | Index::UpToDate => {
                    Vec::new()
                }
            },
        },
        scope: scope.clone(),
        changes_nothing: !matches!(
            index,
            Index::Update | Index::UpdateWithClock | Index::Rebuilt
        ),
    }
}

#[async_trait::async_trait]
impl PackageBackend for UpdateBackend {
    async fn install_widget_package(
        &self,
        _upload: bmc_upgrade::widget_package::WidgetUpload,
    ) -> Result<bmc_upgrade::packages::InstalledWidget, bmc_upgrade::packages::WidgetInstallError>
    {
        unreachable!("BUG: an update installs no package file")
    }

    async fn gc(&self, _request: PackageGcRequest) -> Result<PackageGcOutcome, PackageGcError> {
        unreachable!("BUG: a widget update collects no garbage")
    }

    async fn probe(
        &self,
        _firmware: Option<&str>,
        _estimate: EstimateMode,
        _install: &[String],
        scope: &UpgradeScope,
    ) -> PackageProbe {
        match self.index {
            Index::UpToDate => PackageProbe::UpToDate,
            Index::Update | Index::UpdateWithClock | Index::Rebuilt | Index::NeedsCore => {
                PackageProbe::Available(offer(scope, self.index))
            }
        }
    }

    async fn apply(
        &self,
        _merged: bmc_nix::types::MergedIndex,
        _install: Vec<String>,
        scope: UpgradeScope,
        _progress: Arc<dyn bmc_nix::upgrade::UpgradeProgress>,
    ) -> Result<(), ApplyError> {
        self.applied
            .lock()
            .expect("BUG: apply log poisoned")
            .push(scope);
        if self.apply_fails {
            Err(ApplyError::Failed("scripted failure".to_owned()))
        } else {
            Ok(())
        }
    }

    async fn list_installable_packages(
        &self,
        _firmware: Option<&str>,
    ) -> Result<Vec<InstallablePackage>, PackageProbeError> {
        Ok(Vec::new())
    }

    fn store_free_bytes(&self) -> std::io::Result<u64> {
        Ok(u64::MAX)
    }
}

#[derive(Debug)]
struct QuietLifecycle;

#[async_trait::async_trait]
impl WidgetLifecycle for QuietLifecycle {
    async fn stop_all_widgets(&self) {}
    async fn restart_widgets(&self) {}
    async fn refresh_widgets(&self) {}
}

async fn service_over(
    backend: Arc<UpdateBackend>,
) -> (
    SystemUpgradeService<DiscoveryIndex, StubManager>,
    watch::Sender<Timezone>,
) {
    let (timezone, timezone_receiver) = watch::channel(Timezone::default());
    let service = SystemUpgradeService::new(
        DiscoveryIndex(Ok(None)),
        &PathBuf::from("/nonexistent/upgrade.img"),
        Arc::new(StubManager::default()),
        StateService::new(),
        JobScheduler::init(timezone_receiver, None).await,
        tokio::time::Instant::now(),
        backend as _,
        Arc::new(QuietLifecycle),
        PathBuf::from("/nonexistent/pending-install"),
    );
    (service, timezone)
}

fn weather_only() -> Vec<String> {
    vec!["widget-weather".to_owned()]
}

async fn available(service: &SystemUpgradeService<DiscoveryIndex, StubManager>) -> WidgetUpdate {
    match service.check_widget_update(weather_only()).await {
        Ok(WidgetUpdateCheck::Available(update)) => *update,
        other => panic!("BUG: the index offers an update, got {other:?}"),
    }
}

#[tokio::test]
async fn a_check_names_the_widgets_it_updates() {
    let (service, _timezone) = service_over(UpdateBackend::new(Index::Update)).await;

    assert_eq!(available(&service).await.updated, weather_only());
}

#[tokio::test]
async fn a_check_leaves_the_web_apps_offer_claimable() {
    let (service, _timezone) = service_over(UpdateBackend::new(Index::Update)).await;
    let id = firmware_offer(&service.system_upgrades).await;

    let _update = available(&service).await;

    assert!(service.system_upgrades.lock().await.claim(id).is_some());
}

#[tokio::test]
async fn nothing_to_update_reads_up_to_date() {
    let (service, _timezone) = service_over(UpdateBackend::new(Index::UpToDate)).await;

    assert!(matches!(
        service.check_widget_update(Vec::new()).await,
        Ok(WidgetUpdateCheck::UpToDate {
            needs_system_update: false
        })
    ));
}

#[tokio::test]
async fn a_rebuild_at_the_same_version_reads_up_to_date() {
    let (service, _timezone) = service_over(UpdateBackend::new(Index::Rebuilt)).await;

    assert!(matches!(
        service.check_widget_update(Vec::new()).await,
        Ok(WidgetUpdateCheck::UpToDate {
            needs_system_update: false
        })
    ));
}

#[tokio::test]
async fn an_update_held_back_for_a_newer_core_says_so() {
    let (service, _timezone) = service_over(UpdateBackend::new(Index::NeedsCore)).await;

    assert!(matches!(
        service.check_widget_update(weather_only()).await,
        Ok(WidgetUpdateCheck::UpToDate {
            needs_system_update: true
        })
    ));
}

#[tokio::test]
async fn a_check_while_an_upgrade_runs_is_busy() {
    let (service, _timezone) = service_over(UpdateBackend::new(Index::Update)).await;
    let _upgrade = service
        .run_gate
        .try_lock()
        .expect("BUG: nothing holds the gate yet");

    assert!(matches!(
        service.check_widget_update(weather_only()).await,
        Err(SystemUpgradeError::UpgradeInProgress)
    ));
}

#[tokio::test]
async fn a_run_applies_the_named_widgets_only() {
    let backend = UpdateBackend::new(Index::Update);
    let (service, _timezone) = service_over(Arc::clone(&backend)).await;
    let update = available(&service).await;

    let result = service.run_widget_update(update).await;

    assert!(result.is_ok(), "got {result:?}");
    assert_eq!(
        backend.applied(),
        vec![UpgradeScope::Widgets {
            only: weather_only()
        }]
    );
}

#[tokio::test]
async fn an_update_of_every_widget_runs_only_the_ones_its_check_found() {
    let backend = UpdateBackend::new(Index::Update);
    let (service, _timezone) = service_over(Arc::clone(&backend)).await;
    let Ok(WidgetUpdateCheck::Available(update)) = service.check_widget_update(Vec::new()).await
    else {
        panic!("BUG: the index offers an update");
    };

    service
        .run_widget_update(*update)
        .await
        .expect("BUG: the run succeeds");

    assert_eq!(
        backend.applied(),
        vec![UpgradeScope::Widgets {
            only: weather_only()
        }],
        "a widget installed while the prompt shows must stay out of the run"
    );
}

#[tokio::test]
async fn an_update_leaves_the_built_in_widgets_out() {
    let backend = UpdateBackend::new(Index::UpdateWithClock);
    let (service, _timezone) = service_over(Arc::clone(&backend)).await;
    let Ok(WidgetUpdateCheck::Available(update)) = service.check_widget_update(Vec::new()).await
    else {
        panic!("BUG: the index offers an update");
    };
    assert_eq!(update.updated, weather_only());

    service
        .run_widget_update(*update)
        .await
        .expect("BUG: the run succeeds");

    assert_eq!(
        backend.applied(),
        vec![UpgradeScope::Widgets {
            only: weather_only()
        }],
        "the clock ships with the device and updates with the core"
    );
}

#[tokio::test]
async fn a_failed_run_reports_its_failure() {
    let backend = Arc::new(UpdateBackend {
        apply_fails: true,
        ..Arc::into_inner(UpdateBackend::new(Index::Update)).expect("BUG: one owner")
    });
    let (service, _timezone) = service_over(backend).await;
    let update = available(&service).await;

    assert!(matches!(
        service.run_widget_update(update).await,
        Err(SystemUpgradeError::PackageUpgradeFailed(_))
    ));
}

#[tokio::test]
async fn a_run_finding_an_upgrade_running_is_busy() {
    let (service, _timezone) = service_over(UpdateBackend::new(Index::Update)).await;
    let update = available(&service).await;
    let _upgrade = service
        .run_gate
        .try_lock()
        .expect("BUG: nothing holds the gate yet");

    assert!(matches!(
        service.run_widget_update(update).await,
        Err(SystemUpgradeError::UpgradeInProgress)
    ));
}
