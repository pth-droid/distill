//! A local transcription and the speech engine: it holds the files while it runs, and falls back to an earlier
//! version when the engine fails (AC-05).

use std::future::Future;
use std::path::PathBuf;
use std::time::Duration;

use super::device::card_number;
use super::{Device, Kind, Slot, Speech, State, Version};
use crate::audio::AudioError;

/// One engine to run a transcription with.
pub struct Engine {
    pub program: PathBuf,
    pub device: Device,
}

/// The line the program writes for a language hint that the model does not know.
pub const UNSUPPORTED_LANGUAGE: &str = "unsupported language";

/// Another engine version may do better. A cancel, a time-out, an unsupported language or unreadable audio would
/// come out the same.
fn engine_failed(error: &AudioError) -> bool {
    matches!(error.code.as_str(), "provider_failed" | "missing_dependency" | "invalid_output")
        && error.diagnostics["reason"] != UNSUPPORTED_LANGUAGE
}

impl Speech {
    /// Held by a local transcription while it needs the engine and the model. A job that starts during a change
    /// waits for it to end. None: the job was cancelled while it waited.
    pub async fn for_a_job(
        &self,
        say: &(dyn Fn(String) + Send + Sync),
        cancelled: &(dyn Fn() -> bool + Send + Sync),
    ) -> Option<tokio::sync::RwLockReadGuard<'_, ()>> {
        if let Ok(files) = self.locks.files.try_read() {
            return Some(files);
        }
        say("Waiting for a change of the speech engine to finish".into());
        let files = self.locks.files.read();
        tokio::pin!(files);
        loop {
            tokio::select! {
                files = &mut files => return Some(files),
                _ = tokio::time::sleep(Duration::from_millis(200)) => {
                    if cancelled() {
                        return None;
                    }
                }
            }
        }
    }

    fn program_of(&self, slot: Slot) -> Option<PathBuf> {
        match slot {
            Slot::BuiltIn => self.built_in.clone(),
            Slot::Downloaded(version) => Some(self.folder(version, Kind::Cpu).join(self.program())),
        }
    }

    /// The graphics card folder of a version and the number of the card for this job.
    async fn card_engine(&self, version: Version) -> Result<Engine, String> {
        let folder = self.folder(version, Kind::Gpu);
        if !self.complete(&folder) {
            return Err("its files are missing or damaged. Turn the option on again to download them.".into());
        }
        let program = folder.join(self.program());
        let device = Device::Card(card_number(&program).await?);
        Ok(Engine { program, device })
    }

    /// The card does not work: the option turns off and Settings says why (AC-12).
    fn drop_card(&self, reason: String) -> String {
        let _ = self.save_card(false, Some(&reason));
        reason
    }

    /// Runs one local transcription with the engine in use: on the graphics card when that option is on, and on the
    /// processor when the card fails (AC-12). When the engine fails, it runs again with the previous version and then
    /// with the one that came with Distill, and the first that works stays in use (AC-05). `run` is one complete
    /// transcription with the engine it is given.
    pub async fn transcribe<T, F, Run>(&self, say: &(dyn Fn(String) + Send + Sync), mut run: F) -> Result<T, AudioError>
    where
        F: FnMut(Engine) -> Run,
        Run: Future<Output = Result<T, AudioError>>,
    {
        if self.built_in.is_none() {
            return Err(AudioError::new("missing_dependency", "The local speech engine is not installed. Reinstall the app."));
        }
        let state = self.effective().state;
        let mut card_problem = None;
        if state.graphics_card {
            match self.card_engine(self.version_of(state.active)).await {
                Err(reason) => {
                    card_problem = Some(self.drop_card(format!("The graphics card was turned off: {reason}")));
                    say("The graphics card cannot be used. Using the processor.".into());
                }
                Ok(engine) => match run(engine).await {
                    Ok(value) => return Ok(value),
                    // A card that hangs ends as a time-out; the processor can still do the job.
                    Err(error) if engine_failed(&error) || error.code == "timeout" => {
                        let reason = "The graphics card failed during a transcription, so Distill now uses the processor.";
                        card_problem = Some(self.drop_card(reason.into()));
                        say("The graphics card failed. Trying again on the processor.".into());
                    }
                    Err(error) => return Err(error),
                },
            }
        }
        let mut slots = vec![state.active];
        for slot in [state.previous, (!self.fixed).then_some(Slot::BuiltIn)].into_iter().flatten() {
            if !slots.contains(&slot) {
                slots.push(slot);
            }
        }
        let mut failure = None;
        for (position, slot) in slots.iter().copied().enumerate() {
            if position > 0 {
                let failed = self.version_of(slots[position - 1]);
                say(format!("Speech engine {failed} failed. Trying version {}.", self.version_of(slot)));
            }
            let program = self.program_of(slot).expect("the built-in engine is there");
            match run(Engine { program, device: Device::Cpu }).await {
                Ok(value) => {
                    if position > 0 {
                        self.adopt(state.active, slot, card_problem);
                    }
                    return Ok(value);
                }
                Err(error) if engine_failed(&error) => failure = Some(error),
                Err(error) => return Err(error),
            }
        }
        Err(failure.expect("at least the engine in use was tried"))
    }

    /// A fallback that worked becomes the version in use, and Settings says why.
    fn adopt(&self, failed: Slot, worked: Slot, card_problem: Option<String>) {
        let _state = self.lock_state();
        let saved = self.load();
        let switched = format!(
            "Speech engine {} failed during a transcription, so Distill now uses version {}.",
            self.version_of(failed),
            self.version_of(worked)
        );
        let problem = match card_problem {
            Some(card) => format!("{card} {switched}"),
            None => switched,
        };
        let _ = self.save(&State { active: worked, previous: Some(failed), problem: Some(problem), ..saved });
    }
}
