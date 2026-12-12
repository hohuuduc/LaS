use std::{
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use serde::Serialize;
use tempfile::NamedTempFile;
use tokio::sync::{broadcast, oneshot};
use uuid::Uuid;

use crate::{
    audio::{AudioSource, Capture, CaptureEvent},
    library::Library,
    nemo::{AsrStream, Decoded, Engine, SAMPLE_RATE},
    transcript::{FinalTranscript, Utterance, format_result},
};

#[derive(Clone, Debug, Serialize)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
}

impl Failure {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn from_error(code: &'static str, error: anyhow::Error) -> Self {
        Self::new(code, format!("{error:#}"))
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Health {
    Loading,
    Ready { sdk_version: String },
    Unavailable { error: Failure },
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Recording,
    Paused,
    Finalizing,
    Complete,
    Failed,
}

#[derive(Clone, Serialize)]
pub struct CaptureStatus {
    pub id: Uuid,
    pub state: Phase,
    pub duration_ms: u64,
    pub peak: f32,
    pub archive_on_finish: bool,
    pub language: String,
    pub audio_source: AudioSource,
}

pub struct CaptureCommand {
    pub paused: bool,
    reply: oneshot::Sender<Result<CaptureStatus, Failure>>,
}

impl Phase {
    pub fn terminal(self) -> bool {
        matches!(self, Self::Complete | Self::Failed)
    }
}

#[derive(Clone, Serialize)]
pub struct Live {
    pub utterance_id: usize,
    pub audio_ms: u64,
    pub text: String,
    pub start_ms: Option<u64>,
}

#[derive(Clone)]
pub enum Payload {
    Partial(Arc<Live>),
    Utterance(Arc<Live>),
    CaptureStatus(CaptureStatus),
    ArchiveError(Failure),
    Finalizing,
    Final(Arc<FinalTranscript>),
    Error(Failure),
}

impl Payload {
    pub fn terminal(&self) -> bool {
        matches!(self, Self::Final(_) | Self::Error(_))
    }
}

#[derive(Clone)]
pub struct Notice {
    pub seq: u64,
    pub payload: Payload,
}

struct Output {
    phase: Phase,
    duration_ms: u64,
    peak: f32,
    archive_on_finish: bool,
    seq: u64,
    utterances: Vec<Notice>,
    partial: Option<Notice>,
    status: Option<Notice>,
    capture_status: Option<Notice>,
    archive_error: Option<Notice>,
}

pub struct Session {
    pub id: Uuid,
    pub language: String,
    audio_source: AudioSource,
    keep_for_review: bool,
    started_at_ms: u64,
    stop: Arc<AtomicBool>,
    controls: Sender<CaptureCommand>,
    output: Mutex<Output>,
    events: broadcast::Sender<Notice>,
}

impl Session {
    fn new(
        language: String,
        keep_for_review: bool,
        audio_source: AudioSource,
        controls: Sender<CaptureCommand>,
    ) -> Self {
        let (events, _) = broadcast::channel(64);
        Self {
            id: Uuid::new_v4(),
            language,
            audio_source,
            keep_for_review,
            started_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            controls,
            stop: Arc::new(AtomicBool::new(false)),
            events,
            output: Mutex::new(Output {
                phase: Phase::Recording,
                duration_ms: 0,
                peak: 0.0,
                archive_on_finish: false,
                seq: 0,
                utterances: Vec::new(),
                partial: None,
                status: None,
                capture_status: None,
                archive_error: None,
            }),
        }
    }

    pub fn stop(&self) -> Phase {
        let mut output = self.output.lock().unwrap();
        if matches!(output.phase, Phase::Recording | Phase::Paused) {
            self.stop.store(true, Ordering::Release);
            self.publish_locked(&mut output, Payload::Finalizing);
            output.peak = 0.0;
            self.publish_capture_status(&mut output);
        }
        output.phase
    }

    pub fn capture_status(&self) -> CaptureStatus {
        self.current_status(&self.output.lock().unwrap())
    }

    fn current_status(&self, output: &Output) -> CaptureStatus {
        CaptureStatus {
            id: self.id,
            state: output.phase,
            duration_ms: output.duration_ms,
            peak: output.peak,
            archive_on_finish: output.archive_on_finish,
            language: self.language.clone(),
            audio_source: self.audio_source,
        }
    }

    fn publish_capture_status(&self, output: &mut Output) -> CaptureStatus {
        let status = self.current_status(output);
        self.publish_locked(output, Payload::CaptureStatus(status.clone()));
        status
    }

    pub async fn set_capture_state(&self, paused: bool) -> Result<CaptureStatus, Failure> {
        let (reply, response) = oneshot::channel();
        {
            let output = self.output.lock().unwrap();
            if !matches!(output.phase, Phase::Recording | Phase::Paused) {
                return Err(inactive());
            }
            self.controls
                .send(CaptureCommand { paused, reply })
                .map_err(|_| inactive())?;
        }
        response.await.map_err(|_| inactive())?
    }

    pub fn set_archive_on_finish(&self, enabled: bool) -> Result<CaptureStatus, Failure> {
        let mut output = self.output.lock().unwrap();
        if !matches!(output.phase, Phase::Recording | Phase::Paused) {
            return Err(inactive());
        }
        if enabled && !self.keep_for_review {
            return Err(Failure::new(
                "review_not_enabled",
                "The session was started without keep_for_review",
            ));
        }
        output.archive_on_finish = enabled;
        Ok(self.publish_capture_status(&mut output))
    }

    fn apply_capture_state(&self, command: CaptureCommand, duration_ms: u64) {
        let mut output = self.output.lock().unwrap();
        let result = if matches!(output.phase, Phase::Recording | Phase::Paused) {
            let phase = if command.paused {
                Phase::Paused
            } else {
                Phase::Recording
            };
            if output.phase != phase {
                output.phase = phase;
                output.peak = 0.0;
            }
            output.duration_ms = duration_ms;
            Ok(self.publish_capture_status(&mut output))
        } else {
            Err(inactive())
        };
        let _ = command.reply.send(result);
    }

    fn progress(&self, duration_ms: u64, peak: f32) {
        let mut output = self.output.lock().unwrap();
        output.duration_ms = duration_ms;
        output.peak = if output.phase == Phase::Recording {
            peak
        } else {
            0.0
        };
        self.publish_capture_status(&mut output);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Notice> {
        self.events.subscribe()
    }

    pub fn snapshot(&self) -> Vec<Notice> {
        let output = self.output.lock().unwrap();
        if output.phase.terminal() {
            return output
                .archive_error
                .iter()
                .chain(output.status.iter())
                .cloned()
                .collect();
        }
        let mut notices = output.utterances.clone();
        notices.extend(output.partial.iter().cloned());
        notices.extend(output.status.iter().cloned());
        notices.extend(output.capture_status.iter().cloned());
        notices.sort_unstable_by_key(|notice| notice.seq);
        notices
    }

    pub fn result(&self) -> (Phase, Option<Payload>) {
        let output = self.output.lock().unwrap();
        (
            output.phase,
            output.status.as_ref().map(|notice| notice.payload.clone()),
        )
    }

    fn publish(&self, payload: Payload) {
        let mut output = self.output.lock().unwrap();
        if !output.phase.terminal()
            && !(output.phase == Phase::Finalizing && matches!(payload, Payload::Partial(_)))
        {
            self.publish_locked(&mut output, payload);
        }
    }

    fn publish_locked(&self, output: &mut Output, payload: Payload) {
        output.seq += 1;
        let notice = Notice {
            seq: output.seq,
            payload,
        };
        match &notice.payload {
            Payload::Partial(_) => output.partial = Some(notice.clone()),
            Payload::Utterance(_) => {
                output.utterances.push(notice.clone());
                output.partial = None;
            }
            Payload::CaptureStatus(_) => output.capture_status = Some(notice.clone()),
            Payload::ArchiveError(_) => output.archive_error = Some(notice.clone()),
            Payload::Finalizing => {
                output.phase = Phase::Finalizing;
                output.status = Some(notice.clone());
            }
            Payload::Final(_) | Payload::Error(_) => {
                output.phase = if matches!(notice.payload, Payload::Final(_)) {
                    Phase::Complete
                } else {
                    Phase::Failed
                };
                output.utterances.clear();
                output.partial = None;
                output.status = Some(notice.clone());
            }
        }
        let _ = self.events.send(notice);
    }
}

fn inactive() -> Failure {
    Failure::new(
        "session_inactive",
        "The recording is no longer accepting changes",
    )
}

struct Store {
    health: Health,
    session: Option<Arc<Session>>,
    starting: bool,
    shutting_down: bool,
}

struct Command {
    session: Arc<Session>,
    controls: mpsc::Receiver<CaptureCommand>,
    started: oneshot::Sender<Result<(), Failure>>,
}

#[derive(Clone)]
pub struct State {
    store: Arc<Mutex<Store>>,
    commands: Sender<Command>,
}

impl State {
    pub fn health(&self) -> Health {
        self.store.lock().unwrap().health.clone()
    }

    pub fn session(&self, id: Uuid) -> Option<Arc<Session>> {
        self.store
            .lock()
            .unwrap()
            .session
            .clone()
            .filter(|session| session.id == id)
    }

    pub fn active(&self) -> Option<CaptureStatus> {
        let store = self.store.lock().unwrap();
        store
            .session
            .as_ref()
            .map(|session| session.capture_status())
            .filter(|status| !status.state.terminal())
    }

    pub async fn start(
        &self,
        language: String,
        keep_for_review: bool,
        audio_source: AudioSource,
    ) -> Result<Arc<Session>, Failure> {
        let (send, controls) = mpsc::channel();
        let session = Arc::new(Session::new(language, keep_for_review, audio_source, send));
        let (started, reply) = oneshot::channel();
        {
            let mut store = self.store.lock().unwrap();
            if store.shutting_down || !matches!(store.health, Health::Ready { .. }) {
                return Err(Failure::new("not_ready", "The model worker is unavailable"));
            }
            if store.starting
                || store
                    .session
                    .as_ref()
                    .is_some_and(|s| !s.result().0.terminal())
            {
                return Err(Failure::new(
                    "session_in_progress",
                    "Another recording is active",
                ));
            }
            store.starting = true;
            if self
                .commands
                .send(Command {
                    session: session.clone(),
                    controls,
                    started,
                })
                .is_err()
            {
                store.starting = false;
                return Err(Failure::new("not_ready", "The model worker has stopped"));
            }
        }
        reply
            .await
            .map_err(|_| Failure::new("not_ready", "The model worker has stopped"))??;
        Ok(session)
    }

    pub fn stop_active(&self) {
        let mut store = self.store.lock().unwrap();
        store.shutting_down = true;
        if let Some(session) = &store.session {
            session.stop();
        }
    }
}

pub fn launch(root: PathBuf, temp: PathBuf, library: Library) -> Result<(State, JoinHandle<()>)> {
    let (commands, queue) = mpsc::channel::<Command>();
    let store = Arc::new(Mutex::new(Store {
        health: Health::Loading,
        session: None,
        starting: false,
        shutting_down: false,
    }));
    let worker_store = store.clone();
    let worker = thread::Builder::new().name("nemo".into()).spawn(move || {
        let engine = match Engine::load(&root) {
            Ok(engine) => engine,
            Err(error) => {
                eprintln!("Model setup failed: {error:#}");
                worker_store.lock().unwrap().health = Health::Unavailable {
                    error: Failure::from_error("model_setup_failed", error),
                };
                return;
            }
        };
        worker_store.lock().unwrap().health = Health::Ready {
            sdk_version: engine.version(),
        };

        for Command {
            session,
            started,
            controls,
        } in queue
        {
            let session_dir = if session.keep_for_review {
                library.temp_dir()
            } else {
                &temp
            };
            let prepared = Recording::start(&engine, session_dir, &session, controls);
            let recording = {
                let mut store = worker_store.lock().unwrap();
                store.starting = false;
                if store.shutting_down {
                    let _ = started.send(Err(Failure::new("not_ready", "Server is shutting down")));
                    break;
                }
                let recording = match prepared {
                    Ok(recording) => recording,
                    Err(error) => {
                        let _ = started.send(Err(error));
                        continue;
                    }
                };
                session.progress(0, 0.0);
                store.session = Some(session.clone());
                let _ = started.send(Ok(()));
                recording
            };
            match recording.run(&engine, &session, &library) {
                Ok(result) => session.publish(Payload::Final(Arc::new(result))),
                Err(error) => {
                    eprintln!("Session {} failed: {}", session.id, error.message);
                    session.publish(Payload::Error(error));
                }
            }
        }
    })?;
    Ok((State { store, commands }, worker))
}

const WAV_HEADER_BYTES: u64 = 56;
const MAX_WAV_SAMPLES: u64 = (u32::MAX as u64 - (WAV_HEADER_BYTES - 8)) / 4;

struct Recording<'a> {
    capture: Capture,
    asr: AsrStream<'a>,
    audio: BufWriter<std::fs::File>,
    review_file: Option<NamedTempFile>,
}

impl<'a> Recording<'a> {
    fn start(
        engine: &'a Engine,
        temp: &Path,
        session: &Session,
        controls: mpsc::Receiver<CaptureCommand>,
    ) -> Result<Self, Failure> {
        let (audio, review_file) = (|| -> Result<_> {
            if session.keep_for_review {
                let wav = NamedTempFile::new_in(temp).context("Create session WAV")?;
                let mut audio = BufWriter::new(wav.reopen()?);
                audio.write_all(&wav_header(0))?;
                Ok((audio, Some(wav)))
            } else {
                let pcm = tempfile::tempfile_in(temp).context("Create session PCM")?;
                Ok((BufWriter::new(pcm), None))
            }
        })()
        .map_err(|error| Failure::from_error("recording_io_failed", error))?;
        let asr = engine
            .asr(&session.language)
            .map_err(|error| Failure::from_error("asr_failed", error))?;
        let capture = Capture::start(session.audio_source, session.stop.clone(), controls)?;
        Ok(Self {
            capture,
            asr,
            audio,
            review_file,
        })
    }

    fn run(
        mut self,
        engine: &Engine,
        session: &Session,
        library: &Library,
    ) -> Result<FinalTranscript, Failure> {
        let mut text = Transcript::default();
        let mut samples_written = 0u64;
        let mut asr_time = Duration::ZERO;
        let mut asr_failure = None;
        let mut size_failure = None;
        let mut reported_samples = 0u64;
        let mut peak = 0.0f32;
        let mut bytes = Vec::new();
        while let Some(event) = self.capture.next() {
            let samples = match event {
                CaptureEvent::Samples(samples) => samples,
                CaptureEvent::State(command) => {
                    session
                        .apply_capture_state(command, samples_written * 1000 / SAMPLE_RATE as u64);
                    reported_samples = samples_written;
                    peak = 0.0;
                    continue;
                }
            };
            if size_failure.is_some() {
                continue;
            }
            let next_sample_count = samples_written + samples.len() as u64;
            if self.review_file.is_some() && next_sample_count > MAX_WAV_SAMPLES {
                size_failure = Some(Failure::new(
                    "wav_size_limit",
                    "The recording reached the maximum WAV size",
                ));
                session.stop();
                continue;
            }
            bytes.clear();
            bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
            self.audio
                .write_all(&bytes)
                .context("Write session PCM")
                .map_err(|error| Failure::from_error("recording_io_failed", error))?;
            samples_written = next_sample_count;
            peak = samples
                .iter()
                .fold(peak, |max, sample| max.max(sample.abs()));
            if samples_written - reported_samples >= SAMPLE_RATE as u64 / 10 {
                session.progress(samples_written * 1000 / SAMPLE_RATE as u64, peak);
                reported_samples = samples_written;
                peak = 0.0;
            }
            if asr_failure.is_none() {
                let start = Instant::now();
                if let Err(error) = self
                    .asr
                    .push(&samples)
                    .and_then(|()| text.drain(&mut self.asr, session))
                {
                    asr_failure = Some(Failure::from_error("asr_failed", error));
                    session.stop();
                }
                asr_time += start.elapsed();
            }
        }
        let capture_failure = self.capture.finish().err();
        session.stop();
        let finalizing = Instant::now();
        let duration_ms = samples_written * 1000 / SAMPLE_RATE as u64;
        session.progress(duration_ms, 0.0);
        if asr_failure.is_none() {
            let start = Instant::now();
            asr_failure = self
                .asr
                .finish()
                .and_then(|()| text.drain(&mut self.asr, session))
                .err()
                .map(|error| Failure::from_error("asr_failed", error));
            asr_time += start.elapsed();
        }
        drop(self.asr);

        let audio_offset = if self.review_file.is_some() {
            WAV_HEADER_BYTES
        } else {
            0
        };
        if self.review_file.is_some() {
            self.audio
                .rewind()
                .and_then(|()| self.audio.write_all(&wav_header(samples_written)))
                .context("Complete session WAV header")
                .map_err(|error| Failure::from_error("recording_io_failed", error))?;
        }
        let mut pcm = self.audio.into_inner().map_err(|error| {
            Failure::new("recording_io_failed", format!("Flush session PCM: {error}"))
        })?;
        let mut failure = size_failure.or(capture_failure).or(asr_failure);
        let intervals = if text.utterances.is_empty() {
            Vec::new()
        } else {
            let diarize = || {
                pcm.seek(SeekFrom::Start(audio_offset))
                    .context("Seek to session PCM")
                    .map_err(|error| Failure::from_error("recording_io_failed", error))?;
                let mut pcm = BufReader::new(pcm);
                let mut diar = engine
                    .diarization()
                    .map_err(|error| Failure::from_error("diarization_failed", error))?;
                let mut remaining = samples_written;
                let mut bytes = vec![0; SAMPLE_RATE as usize * 4];
                let mut samples = Vec::with_capacity(SAMPLE_RATE as usize);
                while remaining > 0 {
                    let count = remaining.min(SAMPLE_RATE as u64) as usize;
                    let chunk = &mut bytes[..count * 4];
                    pcm.read_exact(chunk)
                        .context("Read session PCM")
                        .map_err(|error| Failure::from_error("recording_io_failed", error))?;
                    samples.clear();
                    samples.extend(
                        chunk
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .copied()
                            .map(f32::from_le_bytes),
                    );
                    diar.push(&samples)
                        .map_err(|error| Failure::from_error("diarization_failed", error))?;
                    remaining -= count as u64;
                }
                diar.finish()
                    .map_err(|error| Failure::from_error("diarization_failed", error))
            };
            match diarize() {
                Ok(intervals) => intervals,
                Err(error) => {
                    failure.get_or_insert(error);
                    Vec::new()
                }
            }
        };
        let result = format_result(
            session.language.clone(),
            duration_ms,
            &text.utterances,
            &intervals,
        );
        if let Some(wav) = self.review_file {
            library
                .keep(
                    session.id,
                    session.started_at_ms,
                    wav.path(),
                    &text.utterances,
                    &result,
                    failure.as_ref().map(|error| error.message.as_str()),
                )
                .map_err(|error| Failure::from_error("review_save_failed", error))?;
            if failure.is_none()
                && session.capture_status().archive_on_finish
                && let Err(error) = library.archive(session.id)
            {
                let error = Failure::from_error("archive_failed", error);
                eprintln!("Session {} archive failed: {}", session.id, error.message);
                session.publish(Payload::ArchiveError(error));
            }
        }
        println!(
            "Session {}: audio_ms={duration_ms} asr_ms={} finalize_ms={}",
            session.id,
            asr_time.as_millis(),
            finalizing.elapsed().as_millis()
        );
        failure.map_or(Ok(result), Err)
    }
}

fn wav_header(samples: u64) -> [u8; WAV_HEADER_BYTES as usize] {
    let data_bytes = (samples * 4) as u32;
    let riff_bytes = data_bytes + (WAV_HEADER_BYTES as u32 - 8);
    let mut header = [0; WAV_HEADER_BYTES as usize];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&riff_bytes.to_le_bytes());
    header[8..16].copy_from_slice(b"WAVEfmt ");
    header[16..20].copy_from_slice(&16u32.to_le_bytes());
    header[20..22].copy_from_slice(&3u16.to_le_bytes()); // IEEE float
    header[22..24].copy_from_slice(&1u16.to_le_bytes()); // mono
    header[24..28].copy_from_slice(&SAMPLE_RATE.to_le_bytes());
    header[28..32].copy_from_slice(&(SAMPLE_RATE * 4).to_le_bytes());
    header[32..34].copy_from_slice(&4u16.to_le_bytes());
    header[34..36].copy_from_slice(&32u16.to_le_bytes());
    header[36..40].copy_from_slice(b"fact");
    header[40..44].copy_from_slice(&4u32.to_le_bytes());
    header[44..48].copy_from_slice(&(samples as u32).to_le_bytes());
    header[48..52].copy_from_slice(b"data");
    header[52..56].copy_from_slice(&data_bytes.to_le_bytes());
    header
}

#[derive(Default)]
struct Transcript {
    utterances: Vec<Utterance>,
    partial: String,
    previous_end_ms: u64,
}

impl Transcript {
    fn drain(&mut self, stream: &mut AsrStream, session: &Session) -> Result<()> {
        while let Some(decoded) = stream.next()? {
            self.output(decoded, session);
        }
        Ok(())
    }

    fn output(&mut self, decoded: Decoded, session: &Session) {
        if decoded.text.trim().is_empty() {
            return;
        }
        let utterance_id = self.utterances.len() + 1;
        let live = Live {
            utterance_id,
            audio_ms: decoded.audio_ms,
            text: decoded.text.clone(),
            start_ms: decoded.words.first().map(|word| word.start_ms),
        };
        if decoded.is_final {
            let start_ms = decoded
                .words
                .first()
                .map_or(self.previous_end_ms, |word| word.start_ms);
            let end_ms = decoded
                .words
                .last()
                .map_or(decoded.audio_ms, |word| word.end_ms);
            self.previous_end_ms = decoded.audio_ms;
            self.partial.clear();
            self.utterances.push(Utterance {
                start_ms,
                end_ms,
                text: decoded.text,
                words: decoded.words,
            });
            session.publish(Payload::Utterance(Arc::new(live)));
        } else if decoded.text != self.partial {
            self.partial = decoded.text;
            session.publish(Payload::Partial(Arc::new(live)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn capture_state_acknowledges_the_consumed_audio_boundary() {
        let (send, controls) = mpsc::channel();
        let session = Arc::new(Session::new(
            "vi-VN".into(),
            true,
            AudioSource::Microphone,
            send,
        ));
        session.progress(100, 0.75);
        let capture_session = session.clone();
        let worker = thread::spawn(move || {
            let command = controls.recv().unwrap();
            assert!(matches!(
                capture_session.capture_status().state,
                Phase::Recording
            ));
            capture_session.apply_capture_state(command, 135);
        });
        let status = session.set_capture_state(true).await.unwrap();
        worker.join().unwrap();
        assert!(matches!(status.state, Phase::Paused));
        assert_eq!(status.duration_ms, 135);
        assert_eq!(status.peak, 0.0);
        assert_eq!(
            serde_json::to_value(&status).unwrap()["audio_source"],
            "microphone"
        );
        assert!(
            session
                .set_archive_on_finish(true)
                .unwrap()
                .archive_on_finish
        );
        assert!(matches!(session.stop(), Phase::Finalizing));
        assert!(session.set_archive_on_finish(false).is_err());
        assert!(session.set_capture_state(false).await.is_err());
        assert!(session.capture_status().archive_on_finish);
        assert_eq!(
            session.capture_status().audio_source,
            AudioSource::Microphone
        );
    }

    #[test]
    fn wave_header_matches_the_pcm_consumed_by_asr() {
        let header = wav_header(16_000);
        assert_eq!(&header[20..22], &3u16.to_le_bytes());
        assert_eq!(&header[24..28], &16_000u32.to_le_bytes());
        assert_eq!(&header[44..48], &16_000u32.to_le_bytes());
        assert_eq!(&header[52..56], &64_000u32.to_le_bytes());
        assert_eq!(&header[4..8], &64_048u32.to_le_bytes());
    }

    #[test]
    #[ignore = "requires the portable NVIDIA SDK, models, RTX GPU and a mono f32le speech fixture"]
    fn replay_thirty_minutes_on_cuda() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("LAS_TEST_ROOT").context("Set LAS_TEST_ROOT")?)
            .canonicalize()?;
        let fixture = std::env::var_os("LAS_TEST_PCM").context("Set LAS_TEST_PCM")?;
        let bytes = std::fs::read(fixture)?;
        let (frames, remainder) = bytes.as_chunks::<4>();
        anyhow::ensure!(
            !frames.is_empty() && remainder.is_empty(),
            "Expected mono 16 kHz f32le PCM"
        );
        let fixture: Vec<f32> = frames.iter().copied().map(f32::from_le_bytes).collect();
        let engine = Engine::load(&root)?;
        let session = Session::new(
            "vi-VN".into(),
            false,
            AudioSource::SystemAudio,
            mpsc::channel().0,
        );
        let mut transcript = Transcript::default();
        let mut asr = engine.asr(&session.language)?;
        let sample_count = SAMPLE_RATE as usize * 30 * 60;
        let mut samples = fixture.iter().copied().cycle();
        let mut chunk = vec![0.0; SAMPLE_RATE as usize * 320 / 1000];
        let mut steps = Vec::new();
        let started = Instant::now();
        for _ in 0..sample_count / chunk.len() {
            for sample in &mut chunk {
                *sample = samples.next().expect("Nonempty repeating PCM");
            }
            let step = Instant::now();
            asr.push(&chunk)?;
            transcript.drain(&mut asr, &session)?;
            steps.push(step.elapsed());
        }
        asr.finish()?;
        transcript.drain(&mut asr, &session)?;
        let asr_elapsed = started.elapsed();
        drop(asr);

        let finalizing = Instant::now();
        let mut diar = engine.diarization()?;
        let mut samples = fixture.iter().copied().cycle();
        let mut chunk = vec![0.0; SAMPLE_RATE as usize];
        for _ in 0..sample_count / chunk.len() {
            for sample in &mut chunk {
                *sample = samples.next().expect("Nonempty repeating PCM");
            }
            diar.push(&chunk)?;
        }
        let intervals = diar.finish()?;
        let result = format_result(
            session.language,
            1_800_000,
            &transcript.utterances,
            &intervals,
        );
        steps.sort_unstable();
        let p95 = steps[(steps.len() * 95 / 100).saturating_sub(1)];
        println!(
            "audio_ms=1800000 asr_ms={} step_p95_ms={} finalize_ms={} segments={}",
            asr_elapsed.as_millis(),
            p95.as_millis(),
            finalizing.elapsed().as_millis(),
            result.segments.len()
        );
        assert!(asr_elapsed < Duration::from_secs(1800));
        assert!(p95 < Duration::from_millis(320));
        assert!(
            result
                .segments
                .iter()
                .any(|segment| segment.speaker_id.is_some())
        );
        assert!(
            result
                .segments
                .last()
                .is_some_and(|segment| segment.end_ms > 1_770_000)
        );
        Ok(())
    }
}
