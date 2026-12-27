use std::sync::Mutex;

use super::*;

/// Answers `video_state` from a script, then repeats the last answer.
struct Script(Mutex<Vec<Result<VideoState, &'static str>>>);

impl GenerationProvider for Script {
    fn capabilities(&self) -> &'static [Capability] {
        &[]
    }
    fn catalog(&self) -> BoxFuture<'_, Result<Catalog, GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn image<'a>(&'a self, _: &'a ImageRequest) -> BoxFuture<'a, Result<Picture, GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn start_video<'a>(&'a self, _: &'a VideoRequest) -> BoxFuture<'a, Result<String, GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn video_state<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<VideoState, GenError>> {
        let mut steps = self.0.lock().unwrap();
        let step = if steps.len() > 1 { steps.remove(0) } else { steps[0].clone() };
        Box::pin(async { step.map_err(|e| GenError::Upstream(e.into())) })
    }
    fn save_video<'a>(&'a self, _: &'a str, _: &'a Path) -> BoxFuture<'a, Result<(), GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn start_sound<'a>(&'a self, _: &'a SoundRequest) -> BoxFuture<'a, Result<String, GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn sound_state<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<SoundState, GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn cancel_sound<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<(), GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn save_sound<'a>(&'a self, _: &'a str, _: &'a Path) -> BoxFuture<'a, Result<(), GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn library_ready(&self) -> BoxFuture<'_, Result<(), GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn search_sounds<'a>(&'a self, _: &'a SoundSearch) -> BoxFuture<'a, Result<LibrarySounds, GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn start_import<'a>(&'a self, _: &'a AddSound) -> BoxFuture<'a, Result<String, GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn import_state<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<ImportState, GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
    fn rewrite<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
        _: &'a [Shown],
    ) -> BoxFuture<'a, Result<String, GenError>> {
        Box::pin(async { Err(GenError::NotConfigured) })
    }
}

async fn wait(steps: Vec<Result<VideoState, &'static str>>, deadline: Duration) -> Result<(), GenError> {
    let policy = PollPolicy { interval: Duration::from_millis(1), deadline, max_failures: 3 };
    wait_for_video(&Script(Mutex::new(steps)), "v", policy, &|_| {}, &CancellationToken::new()).await
}

const LONG: Duration = Duration::from_secs(5);

#[tokio::test]
async fn waits_through_the_queue_and_two_failed_polls() {
    let steps = vec![
        Ok(VideoState::Queued),
        Err("blip"),
        Err("blip"),
        Ok(VideoState::Running),
        Err("blip"),
        Err("blip"),
        Ok(VideoState::Completed),
    ];
    wait(steps, LONG).await.unwrap();
}

#[tokio::test]
async fn gives_up_on_failure_on_repeated_errors_and_on_the_deadline() {
    let failed = wait(vec![Ok(VideoState::Failed("no room.".into()))], LONG).await;
    assert_eq!(failed.unwrap_err().to_string(), "no room.");
    let errors = wait(vec![Err("down")], LONG).await;
    assert_eq!(errors.unwrap_err().to_string(), "down");
    let slow = wait(vec![Ok(VideoState::Running)], Duration::from_millis(5)).await;
    assert_eq!(slow.unwrap_err().code(), "timed_out");
}

#[tokio::test]
async fn cancelling_stops_the_polling() {
    let script = Script(Mutex::new(vec![Ok(VideoState::Running)]));
    let cancel = CancellationToken::new();
    let stopper = cancel.clone();
    // Cancelled during the 5 s wait between polls, which must not be sat out.
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(20)).await;
        stopper.cancel();
    });
    let started = Instant::now();
    let error = wait_for_video(&script, "v", PollPolicy::default(), &|_| {}, &cancel).await.unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(error.code(), "cancelled");
}
