//! A check's answer for a minute, so a page that is opened again does not ask every service again. A change of the
//! settings asks at once, and requests that arrive together share one check.

use std::time::Duration;

use cutroom_core::net::Clients;
use cutroom_core::{Settings, SuiteService};
use tokio::sync::Mutex;
use tokio::time::Instant;

use super::{ServiceStatus, check_saved};

const TTL: Duration = Duration::from_secs(60);

struct Entry {
    at: Instant,
    settings: Settings,
    status: ServiceStatus,
}

/// The last answer of each service.
#[derive(Default)]
pub struct Cache {
    slots: [Mutex<Option<Entry>>; 4],
}

impl Cache {
    fn slot(&self, service: SuiteService) -> &Mutex<Option<Entry>> {
        let [openprocessor, hearth, transcribe, openspeakers] = &self.slots;
        match service {
            SuiteService::Openprocessor => openprocessor,
            SuiteService::Hearth => hearth,
            SuiteService::Transcribe => transcribe,
            SuiteService::Openspeakers => openspeakers,
        }
    }

    /// The saved service as it was in the last minute, else as it is now.
    pub async fn status(&self, http: &Clients, settings: &Settings, service: SuiteService) -> ServiceStatus {
        let mut slot = self.slot(service).lock().await;
        if let Some(entry) = slot.as_ref()
            && entry.at.elapsed() < TTL
            && entry.settings == *settings
        {
            return entry.status.clone();
        }
        Self::fill(&mut slot, http, settings, service).await
    }

    /// The saved service as it is now, which is also the answer for the next minute.
    pub async fn refresh(&self, http: &Clients, settings: &Settings, service: SuiteService) -> ServiceStatus {
        Self::fill(&mut *self.slot(service).lock().await, http, settings, service).await
    }

    async fn fill(
        slot: &mut Option<Entry>,
        http: &Clients,
        settings: &Settings,
        service: SuiteService,
    ) -> ServiceStatus {
        let status = check_saved(http, settings, service).await;
        *slot = Some(Entry { at: Instant::now(), settings: settings.clone(), status: status.clone() });
        status
    }
}
