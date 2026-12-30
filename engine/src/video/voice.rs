//! The voice services and the clips of a piece (tasks T5 and T8).
//!
//! What it guarantees.
//! - No request is made without a yes. Only `paid_use` can make a `PaidUse`, and `clips` takes one, so a caller cannot
//!   leave the question out. It names the service that the yes is for, and it pays for no other.
//! - A request holds the words to say, the name of the voice, the language where the service asks for it, and the fixed
//!   fields of the protocol (`call`). The key goes in one header and nowhere else.
//! - One request for each missing clip, one after the other. The first failure ends the run, the finished clips stay, and
//!   the app never repeats a call that was paid for or may have been (`store` keeps the marks that say so). Only a
//!   person's "Try again" does.
//! - Every message is written by the app and holds no word of the service.
//!
//! The clips lie in `<piece folder>\video\voice\` (plan, section 3.5).
#![allow(dead_code)] // The video job (T3) and the sound track (T6) are its callers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Map, Value};

use super::VideoError;
use crate::providers::Cancelled;

mod call;
mod store;
mod wav;

/// The key of the Gemini voice in the store of the service keys. Soniox uses the key of the transcription.
pub const KEY_ID: &str = "gemini_voice";
/// The time limit of one request. A clip has at most 30 words.
const TIME_LIMIT: Duration = Duration::from_secs(120);

/// The voice services. All that differs between them is here and, for the request itself, in `call`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Gemini,
    Soniox,
}

impl Service {
    /// The name in the settings, in the input of a job and in the record of a clip.
    pub fn id(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::Soniox => "soniox",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [Self::Gemini, Self::Soniox].into_iter().find(|service| service.id() == id)
    }

    /// The name that the app shows.
    pub fn name(self) -> &'static str {
        match self {
            Self::Gemini => "Gemini",
            Self::Soniox => "Soniox",
        }
    }

    fn key_id(self) -> &'static str {
        match self {
            Self::Gemini => KEY_ID,
            Self::Soniox => "soniox",
        }
    }

    /// Where a person saves the key, for the messages.
    pub fn key_place(self) -> &'static str {
        match self {
            Self::Gemini => "Settings, under Services API Key",
            Self::Soniox => "Settings, under Services API Key",
        }
    }

    /// The one voice for a language (each service has the same for Vietnamese and English; plan, section 5).
    fn voice_for(self, _language: &str) -> &'static str {
        match self {
            Self::Gemini => "Charon",
            Self::Soniox => "Adrian",
        }
    }

    /// The service for a new request that names none.
    pub fn of_settings(settings: &Map<String, Value>) -> Self {
        settings.get("voice_service").and_then(Value::as_str).and_then(Self::from_id).unwrap_or(Self::Gemini)
    }

    /// The service that the yes of a job named. A job from before there was a choice has no field: Gemini. A name that is
    /// not known gives none, so that nobody is paid by mistake.
    pub fn of_job(input: &Value) -> Option<Self> {
        match input.get("voice_service") {
            None => Some(Self::Gemini),
            Some(id) => id.as_str().and_then(Self::from_id),
        }
    }

    /// A key is saved, so the voice can be used.
    pub fn ready(self) -> bool {
        saved_key(self).is_some()
    }
}

/// A test never reads the credential store: it places a key for its own thread (`tool_seam::place_key`).
#[cfg(not(test))]
fn saved_key(service: Service) -> Option<String> {
    crate::credential_value(service.key_id())
}

#[cfg(test)]
fn saved_key(service: Service) -> Option<String> {
    crate::providers::tool_seam::key(service.key_id())
}

/// Where the requests go, and with which key. It has no `Debug`, so the key cannot be printed with it.
pub struct VoiceService {
    service: Service,
    /// Without the path, which belongs to the protocol (`call`).
    address: String,
    key: Option<String>,
    time_limit: Duration,
}

impl VoiceService {
    /// The service of the app, with the saved key. A test build knows only the stand-in on this computer, whatever the
    /// service and the saved key: no real address is in its reach.
    pub fn for_app(service: Service) -> Self {
        #[cfg(any(test, feature = "test-fixtures"))]
        let address = crate::test_voice_service::of_the_app().address.clone();
        #[cfg(not(any(test, feature = "test-fixtures")))]
        let address = call::home(service).to_string();
        Self { service, address, key: saved_key(service), time_limit: TIME_LIMIT }
    }

    /// A stand-in of a test, with a key of the test.
    #[cfg(test)]
    pub fn at(service: Service, address: &str, key: Option<&str>) -> Self {
        Self { service, address: address.into(), key: key.map(str::to_string), time_limit: TIME_LIMIT }
    }

    #[cfg(test)]
    fn with_time_limit(mut self, limit: Duration) -> Self {
        self.time_limit = limit;
        self
    }
}

/// The answer to "may the app make paid voice calls now?". Only `paid_use` makes one.
#[derive(Debug)]
pub struct PaidUse {
    service: Service,
    allowed: bool,
}

/// The rule (spec, section 5 point 7): the person said yes on this request, or the setting `allow_paid_llm` is on. That the
/// text AI is a subscription tool is not a yes: the voice is a paid service of its own. The yes is for `service` only.
pub fn paid_use(service: Service, yes_on_this_request: bool, standing_setting: bool) -> PaidUse {
    PaidUse { service, allowed: yes_on_this_request || standing_setting }
}

/// Who asks for the clips.
#[derive(Debug, Clone, Copy)]
pub enum Ask<'a> {
    /// The app does its work: a new job, or one that goes on after a restart. A clip whose call was or may have been
    /// paid for is not asked for again.
    ByTheApp,
    /// A person pressed "Try again". `press` is an id that is new for each press and is saved with the job: when the app
    /// ends during the paid call and the job goes on later, the mark holds the same id, and the app does not pay again.
    TryAgain { press: &'a str },
}

/// A clip that is saved and good.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub path: PathBuf,
    pub seconds: f64,
}

/// What `clips` needs of the job.
pub struct Reading<'a> {
    /// The folder of the piece.
    pub piece: &'a Path,
    /// The checked script (plan, section 3.2).
    pub script: &'a Value,
    pub paid_use: PaidUse,
    pub ask: Ask<'a>,
    pub cancelled: Option<Cancelled>,
}

/// One clip for each scene that has words, by scene id. It asks the service only for the clips that are missing, and when
/// none is, it needs no key and no yes.
pub async fn clips(at: &VoiceService, reading: &Reading<'_>) -> Result<BTreeMap<String, Clip>, VideoError> {
    let service = at.service;
    let language = reading.script["language"].as_str().unwrap_or_default();
    let voice = service.voice_for(language);
    let folder = reading.piece.join("video").join("voice");
    let press = match reading.ask {
        Ask::ByTheApp => None,
        Ask::TryAgain { press } => Some(press),
    };
    let check_cancelled = || match &reading.cancelled {
        Some(cancelled) if cancelled() => Err(VideoError::cancelled()),
        _ => Ok(()),
    };
    check_cancelled()?;
    let mut made = BTreeMap::new();
    let mut missing = Vec::new();
    for (number, id, words) in spoken_scenes(reading.script)? {
        let files = store::Files::new(&folder, service, words, voice, language);
        match saved(&files, words) {
            Some(clip) => {
                made.insert(id.to_string(), clip);
            }
            None => missing.push((number, id, words, files)),
        }
    }
    if missing.is_empty() {
        return Ok(made);
    }
    if !reading.paid_use.allowed || reading.paid_use.service != service {
        return Err(VideoError::new("paid_approval", "The voice is a paid service, and nobody said yes to its cost. No voice was asked for."));
    }
    let Some(key) = at.key.as_deref().filter(|key| !key.is_empty()) else {
        return Err(VideoError::new("voice_not_set_up", format!("No key for the voice service is saved. Set it up in {}.", service.key_place())));
    };
    let key = call::key_header(service, key).ok_or_else(|| key_refused(service))?;
    // All marks are read before the first request, so that nothing is spent on a run that must stop.
    for (number, _, _, files) in &missing {
        match files.past(press) {
            store::Past::NeverAsked => {}
            store::Past::Unknown => return Err(unknown(*number)),
            store::Past::Bad => return Err(bad_clip(*number, "cannot be used")),
        }
    }
    for (number, id, words, files) in missing {
        // An earlier scene with the same words has made it.
        if let Some(clip) = saved(&files, words) {
            made.insert(id.to_string(), clip);
            continue;
        }
        check_cancelled()?;
        files.mark_sent(press).map_err(|_| storage())?;
        let request = call::Request { service, words, voice, language };
        let answer = call::ask(&at.address, &key, &request, at.time_limit, reading.cancelled.as_ref()).await;
        let sound = answer.map_err(|trouble| match trouble {
            call::Trouble::NotSent => {
                files.not_paid();
                VideoError::new("voice_failed", "The voice service could not be reached, so nothing was sent. Check the internet connection, and then choose Try again.")
            }
            call::Trouble::Refused { status, code } => {
                files.not_paid();
                // The person can cancel while the reason is read.
                check_cancelled().err().unwrap_or_else(|| refused(service, status, code, number))
            }
            call::Trouble::Unusable => {
                files.mark_bad(press);
                bad_clip(number, "holds no sound that the app can use")
            }
            call::Trouble::Unknown => unknown(number),
            call::Trouble::Cancelled => VideoError::cancelled(),
        })?;
        let seconds = wav::check(&sound.wav, words).map_err(|fault| {
            files.mark_bad(press);
            bad_clip(
                number,
                match fault {
                    wav::Fault::NotSound => "holds no sound that the app can use",
                    wav::Fault::Silent => "is silent",
                    wav::Fault::TooShort => "is much too short for its words",
                },
            )
        })?;
        let record = json!({
            "service": service.id(), "model": call::model(service), "voice": voice, "language": language, "seconds": seconds, "usage": sound.usage, "made_at": crate::utcnow(),
        });
        files.save(&sound.wav, &record.to_string()).map_err(|_| storage())?;
        made.insert(id.to_string(), Clip { path: files.wav(), seconds });
    }
    Ok(made)
}

/// The scenes that have words: the number of the scene as a person counts it, its id and its words.
fn spoken_scenes(script: &Value) -> Result<Vec<(usize, &str, &str)>, VideoError> {
    let broken = || VideoError::new("script_refused", "The saved script of this video cannot be read. Write a new script.");
    let mut spoken = Vec::new();
    for (at, scene) in script["scenes"].as_array().ok_or_else(broken)?.iter().enumerate() {
        let words = scene["say"].as_str().ok_or_else(broken)?.trim();
        if !words.is_empty() {
            spoken.push((at + 1, scene["id"].as_str().ok_or_else(broken)?, words));
        }
    }
    Ok(spoken)
}

/// The saved clip, when it is there and good for its words.
fn saved(files: &store::Files, words: &str) -> Option<Clip> {
    let path = files.wav();
    let seconds = wav::check(&std::fs::read(&path).ok()?, words).ok()?;
    files.forget_marks();
    Some(Clip { path, seconds })
}

fn key_refused(service: Service) -> VideoError {
    VideoError::new("voice_key_refused", format!("The voice service did not accept the key. Replace it in {}, and then choose Try again.", service.key_place()))
}

/// The message for a refusal. `code` is the service's own name for it, from the error pages of both services (read
/// 2026-12-24). A name that is not known here leaves the status to speak alone.
fn refused(service: Service, status: u16, code: Option<String>, scene: usize) -> VideoError {
    let name = service.name();
    let named = code.as_deref().filter(|_| matches!(status, 402 | 403 | 429));
    let mut error = match (named, status) {
        // `limit_exceeded` of Soniox: for speech these are the requests in a minute and at the same time.
        (Some("rate_limit_exceeded" | "too_many_requests" | "limit_exceeded"), _) => {
            VideoError::new("voice_limit_short", format!("{name} says that it got too many requests in a short time. Wait a minute, and then choose Try again."))
        }
        (Some("quota_exceeded"), _) => {
            VideoError::new("voice_limit_day", format!("{name} says that the limit of your account for today is used up. Choose Try again tomorrow, or change to a paid or higher plan at {name}."))
        }
        (Some("payment_required" | "organization_balance_exhausted" | "organization_monthly_budget_exhausted" | "project_monthly_budget_exhausted"), _) => {
            VideoError::new("voice_no_credit", format!("{name} says that your account has no credit left, or that its budget is used up. Add credit or check the billing at {name}, and then choose Try again."))
        }
        (Some("permission_denied" | "PERMISSION_DENIED"), _) => {
            VideoError::new("voice_not_allowed", format!("{name} does not allow this use for your account. Check the billing and the permissions of the key at {name}, and then choose Try again."))
        }
        (_, status) => refused_by_status(service, status, scene),
    };
    let mut details = json!({"service": name, "status": status});
    if let Some(code) = code {
        details["code"] = json!(code);
    }
    error.details = Some(details);
    error
}

fn refused_by_status(service: Service, status: u16, scene: usize) -> VideoError {
    match status {
        401 | 403 => key_refused(service),
        402 | 429 => VideoError::new("voice_limit", "The voice service says that a limit of your account is reached. Wait, or check the account, and then choose Try again."),
        400 => VideoError::new("voice_failed", format!("The voice service did not take the request for scene {scene}. Check the key in {}, and then choose Try again.", service.key_place())),
        _ => VideoError::new("voice_failed", format!("The voice service has a problem and made no sound for scene {scene}. Choose Try again later.")),
    }
}

fn unknown(scene: usize) -> VideoError {
    VideoError::new(
        "voice_unknown",
        format!("The app does not know if the voice service made the sound for scene {scene}. It may have been charged, so the app does not ask again by itself. Choose Try again to ask for it once more."),
    )
}

fn bad_clip(scene: usize, why: &str) -> VideoError {
    VideoError::new(
        "voice_bad_clip",
        format!("The sound for scene {scene} {why}. It may have been charged, so the app does not ask again by itself. Choose Try again to ask for it once more."),
    )
}

fn storage() -> VideoError {
    VideoError::new("storage", "The voice could not be saved in the folder of this piece. Check the free space on the disk.")
}

#[cfg(test)]
mod tests;
