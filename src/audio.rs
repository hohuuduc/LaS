use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, TrySendError, sync_channel},
    },
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use wasapi::{
    AudioCaptureClient, AudioClient, BufferInfo, DeviceEnumerator, Direction, Handle, SampleType,
    StreamMode, WasapiError, WaveFormat,
};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

use crate::{
    nemo::SAMPLE_RATE,
    recording::{CaptureCommand, Failure},
};

const CHUNK: usize = SAMPLE_RATE as usize / 50;
const CLOCK_UNITS: i64 = 10_000_000;
const PACKET_DELAY: i64 = SAMPLE_RATE as i64 / 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    #[default]
    SystemAudio,
    Microphone,
    Both,
}

impl AudioSource {
    fn unavailable(self, message: impl Into<String>) -> Failure {
        let code = match self {
            Self::Microphone => "microphone_unavailable",
            Self::SystemAudio | Self::Both => "capture_unavailable",
        };
        Failure::new(code, message)
    }
}

#[derive(Clone, Copy)]
enum Input {
    System,
    Microphone,
}

impl Input {
    fn endpoint(self) -> (Direction, &'static str, &'static str) {
        match self {
            Self::System => (
                Direction::Render,
                "default playback device",
                "WASAPI loopback",
            ),
            Self::Microphone => (
                Direction::Capture,
                "default microphone",
                "WASAPI microphone capture",
            ),
        }
    }

    fn unavailable(self, message: impl Into<String>) -> Failure {
        match self {
            Self::System => AudioSource::SystemAudio,
            Self::Microphone => AudioSource::Microphone,
        }
        .unavailable(message)
    }

    fn device_failure(self, error: WasapiError) -> Failure {
        let (code, endpoint) = match self {
            Self::System => ("capture_device_failed", "Default playback device"),
            Self::Microphone => ("microphone_device_failed", "Default microphone"),
        };
        Failure::new(code, format!("{endpoint}: {error}"))
    }
}

pub struct Capture {
    stop: Arc<AtomicBool>,
    frames: Receiver<CaptureEvent>,
    thread: Option<JoinHandle<Result<(), Failure>>>,
}

pub enum CaptureEvent {
    Samples(Vec<f32>),
    State(CaptureCommand),
}

impl Capture {
    pub fn start(
        source: AudioSource,
        stop: Arc<AtomicBool>,
        commands: Receiver<CaptureCommand>,
    ) -> Result<Self, Failure> {
        let (send, frames) = sync_channel(200);
        let (started, ready) = sync_channel(1);
        let close = stop.clone();
        let thread = thread::Builder::new()
            .name("wasapi".into())
            .spawn(move || {
                let com = wasapi::initialize_mta()
                    .ok()
                    .map_err(|error| source.unavailable(format!("Initialize COM: {error}")));
                com?;
                let result = match source {
                    AudioSource::Both => capture_both(&close, &send, started, commands),
                    AudioSource::SystemAudio => {
                        capture_audio(Input::System, &close, &send, started, commands)
                    }
                    AudioSource::Microphone => {
                        capture_audio(Input::Microphone, &close, &send, started, commands)
                    }
                };
                // The capture interfaces were released on this same COM thread.
                unsafe { wasapi::deinitialize() };
                result
            })
            .map_err(|error| source.unavailable(format!("Start WASAPI thread: {error}")))?;
        let capture = Self {
            stop,
            frames,
            thread: Some(thread),
        };
        if ready.recv().is_err() {
            capture.finish()?;
            return Err(source.unavailable("Capture ended during setup"));
        }
        Ok(capture)
    }

    pub fn next(&self) -> Option<CaptureEvent> {
        self.frames.recv().ok()
    }

    pub fn finish(mut self) -> Result<(), Failure> {
        self.join()
    }

    fn join(&mut self) -> Result<(), Failure> {
        self.thread.take().map_or(Ok(()), |thread| {
            thread
                .join()
                .map_err(|_| Failure::new("capture_failed", "WASAPI thread panicked"))?
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.join();
    }
}

struct Endpoint {
    input: Input,
    client: AudioClient,
    event: Handle,
    reader: AudioCaptureClient,
    bytes: Vec<u8>,
    running: bool,
}

impl Endpoint {
    fn open(input: Input) -> Result<Self, Failure> {
        Self::open_device(input).map_err(|error| input.unavailable(format!("{error:#}")))
    }

    fn open_device(input: Input) -> Result<Self> {
        let (direction, endpoint, stream) = input.endpoint();
        let enumerator = DeviceEnumerator::new().context("Open Windows audio service")?;
        let device = enumerator
            .get_default_device(direction)
            .with_context(|| format!("Find {endpoint}"))?;
        let mut client = device
            .get_iaudioclient()
            .with_context(|| format!("Open {endpoint}"))?;
        // Shared-mode WASAPI converts either endpoint to mono float32 at the model sample rate.
        let format = WaveFormat::new(32, 32, SampleType::Float, SAMPLE_RATE as usize, 1, None);
        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 1_000_000,
        };
        client
            .initialize_client(&format, Direction::Capture, mode, None)
            .with_context(|| format!("Initialize {stream}"))?;
        let event = client
            .set_get_eventhandle()
            .context("Subscribe to WASAPI packets")?;
        let reader = client
            .get_audiocaptureclient()
            .with_context(|| format!("Get {stream} reader"))?;
        Ok(Self {
            input,
            client,
            event,
            reader,
            bytes: Vec::new(),
            running: false,
        })
    }

    fn start(&mut self) -> Result<(), Failure> {
        let (_, _, stream) = self.input.endpoint();
        self.client
            .start_stream()
            .map_err(|error| self.input.unavailable(format!("Start {stream}: {error}")))?;
        self.running = true;
        Ok(())
    }

    fn wait(&self, timeout_ms: u32) -> Result<(), Failure> {
        match self.event.wait_for_event(timeout_ms) {
            Ok(()) | Err(WasapiError::EventTimeout) => Ok(()),
            Err(error) => Err(self.input.device_failure(error)),
        }
    }

    fn read(&mut self) -> Result<Option<(&[[u8; 4]], BufferInfo)>, Failure> {
        let device_failure = |error| self.input.device_failure(error);
        let Some(frames) = self.reader.get_next_packet_size().map_err(device_failure)? else {
            return Ok(None);
        };
        if frames == 0 {
            return Ok(None);
        }
        self.bytes.resize(frames as usize * 4, 0);
        let (read, info) = self
            .reader
            .read_from_device(&mut self.bytes)
            .map_err(device_failure)?;
        Ok((read != 0).then(|| (self.bytes[..read as usize * 4].as_chunks::<4>().0, info)))
    }

    fn stop(&mut self) -> Result<(), Failure> {
        if self.running {
            self.client
                .stop_stream()
                .map_err(|error| self.input.device_failure(error))?;
            self.running = false;
        }
        Ok(())
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn capture_audio(
    input: Input,
    stop: &AtomicBool,
    send: &SyncSender<CaptureEvent>,
    started: SyncSender<()>,
    commands: Receiver<CaptureCommand>,
) -> Result<(), Failure> {
    let mut endpoint = Endpoint::open(input)?;
    let clock = Clock::start().map_err(|error| input.unavailable(format!("{error:#}")))?;
    endpoint.start()?;
    let mut timeline = Timeline {
        sent: 0,
        pending: Vec::with_capacity(CHUNK),
        send,
    };
    let mut gap_reported = false;
    let mut paused = false;
    let mut offset = 0;
    let mut resumed_at = None;
    let mut awaiting_fresh_packet = false;
    let _ = started.send(());
    loop {
        // A loopback endpoint can stop delivering packets while nothing is playing.
        endpoint.wait(20)?;
        while let Some((samples, info)) = endpoint.read()? {
            let read = samples.len();
            if paused {
                continue;
            }
            let timestamp_valid = !info.flags.timestamp_error;
            let wall_position = clock.frame_at(info.timestamp as i64);
            // A packet may contain samples from before the resume command, even
            // if the audio engine delivers it after the command was applied.
            if (!timestamp_valid && awaiting_fresh_packet)
                || (timestamp_valid
                    && resumed_at.is_some_and(|start| wall_position + read as i64 <= start))
            {
                continue;
            }
            let (position, skip_at_resume) = if timestamp_valid {
                awaiting_fresh_packet = false;
                let skip = resumed_at.map_or(0, |start| (start - wall_position).max(0)) as usize;
                (wall_position - offset, skip)
            } else {
                (timeline.position(), 0)
            };
            let overlap = timeline.position() - position;
            let jitter = i64::from(SAMPLE_RATE) / 500;
            let skip = if overlap > jitter {
                (overlap as usize).min(read)
            } else {
                0
            }
            .max(skip_at_resume);
            if overlap < -jitter {
                timeline.silence_until(position)?;
            }
            if info.flags.data_discontinuity
                && timeline.position() > i64::from(SAMPLE_RATE)
                && !gap_reported
            {
                eprintln!("WASAPI reported a discontinuity; audio timing is retained");
                gap_reported = true;
            }
            for &sample in &samples[skip..] {
                timeline.push(pcm_sample(sample))?;
            }
        }
        let now = clock
            .now()
            .map_err(|error| Failure::new("capture_failed", format!("{error:#}")))?;
        if stop.load(Ordering::Acquire) {
            endpoint.stop()?;
            if !paused {
                timeline.silence_until(now - offset)?;
            }
            return timeline.flush();
        }
        while let Ok(command) = commands.try_recv() {
            let next_paused = command.paused;
            if paused != next_paused {
                if next_paused {
                    timeline.silence_until(now - offset)?;
                    timeline.flush()?;
                } else {
                    offset = now - timeline.position();
                    resumed_at = Some(now);
                    awaiting_fresh_packet = true;
                }
                paused = next_paused;
            }
            timeline.send(CaptureEvent::State(command))?;
        }
        // Leave room for packets that arrived in the audio engine but have yet to be exposed.
        if !paused {
            timeline.silence_until(now - offset - PACKET_DELAY)?;
        }
    }
}

fn capture_both(
    stop: &AtomicBool,
    send: &SyncSender<CaptureEvent>,
    started: SyncSender<()>,
    commands: Receiver<CaptureCommand>,
) -> Result<(), Failure> {
    let mut system = Endpoint::open(Input::System)?;
    let mut microphone = Endpoint::open(Input::Microphone)?;
    let clock =
        Clock::start().map_err(|error| AudioSource::Both.unavailable(format!("{error:#}")))?;
    system.start()?;
    microphone.start()?;
    let mut mixer = Mixer::new(send);
    let mut positions = [None, None];
    let mut paused = false;
    let mut offset = 0;
    let mut resumed_at = None;
    let now = || {
        clock
            .now()
            .map_err(|error| Failure::new("capture_failed", format!("{error:#}")))
    };
    let _ = started.send(());
    loop {
        // The microphone normally signals regularly. Poll both queues after each
        // bounded wait so a quiet or delayed endpoint cannot stall the other.
        microphone.wait(10)?;
        system.wait(0)?;
        let read_at = now()?;
        let wall_end = read_at - offset;
        if !paused {
            // Bound the buffer even after an unusually long scheduling delay.
            mixer.emit_until(wall_end - 3 * PACKET_DELAY)?;
        }
        for (endpoint, next) in [&mut system, &mut microphone]
            .into_iter()
            .zip(&mut positions)
        {
            while let Some((samples, info)) = endpoint.read()? {
                if paused {
                    continue;
                }
                let wall_position =
                    (!info.flags.timestamp_error).then(|| clock.frame_at(info.timestamp as i64));
                let Some(position) = packet_position(
                    wall_position,
                    *next,
                    resumed_at,
                    offset,
                    wall_end,
                    samples.len() as i64,
                    info.flags.data_discontinuity,
                ) else {
                    continue;
                };
                let limit = wall_end + PACKET_DELAY;
                if position < limit {
                    mixer.add(position, *next, limit, samples);
                    *next = Some(
                        next.unwrap_or(position)
                            .max((position + samples.len() as i64).min(limit)),
                    );
                }
            }
        }
        let now = now()?;
        if stop.load(Ordering::Acquire) {
            let system_stop = system.stop();
            system_stop.and(microphone.stop())?;
            if !paused {
                mixer.emit_until(now - offset)?;
            }
            return mixer.timeline.flush();
        }
        while let Ok(command) = commands.try_recv() {
            if paused != command.paused {
                if command.paused {
                    mixer.emit_until(now - offset)?;
                    mixer.timeline.flush()?;
                    mixer.pending.clear();
                } else {
                    offset = now - mixer.timeline.position();
                    resumed_at = Some(now);
                    positions = [None, None];
                }
                paused = command.paused;
            }
            mixer.timeline.send(CaptureEvent::State(command))?;
        }
        if !paused {
            mixer.emit_until(now - offset - PACKET_DELAY)?;
        }
    }
}

fn packet_position(
    wall_position: Option<i64>,
    next: Option<i64>,
    resumed_at: Option<i64>,
    offset: i64,
    wall_end: i64,
    frames: i64,
    discontinuity: bool,
) -> Option<i64> {
    let Some(wall_position) = wall_position else {
        return if resumed_at.is_some() && next.is_none() {
            None
        } else {
            Some(next.map_or(wall_end - frames, |next| next.max(wall_end - PACKET_DELAY)))
        };
    };
    if resumed_at.is_some_and(|resume| wall_position + frames <= resume) {
        return None;
    }
    let position = wall_position - offset;
    let jitter = i64::from(SAMPLE_RATE) / 500;
    Some(
        next.filter(|next| !discontinuity && (next - position).abs() <= jitter)
            .unwrap_or(position),
    )
}

fn pcm_sample(bytes: [u8; 4]) -> f32 {
    let sample = f32::from_le_bytes(bytes);
    if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

struct Mixer<'a> {
    timeline: Timeline<'a>,
    pending: VecDeque<f32>,
}

impl<'a> Mixer<'a> {
    fn new(send: &'a SyncSender<CaptureEvent>) -> Self {
        Self {
            timeline: Timeline {
                sent: 0,
                pending: Vec::with_capacity(CHUNK),
                send,
            },
            pending: VecDeque::new(),
        }
    }

    fn add(&mut self, position: i64, next: Option<i64>, limit: i64, samples: &[[u8; 4]]) {
        let cursor = self.timeline.position();
        let start = position.max(next.unwrap_or(position)).max(cursor);
        let end = (position + samples.len() as i64).min(limit);
        if end <= start {
            return;
        }
        self.pending
            .resize(self.pending.len().max((end - cursor) as usize), 0.0);
        for (index, &sample) in samples[(start - position) as usize..(end - position) as usize]
            .iter()
            .enumerate()
        {
            self.pending[(start - cursor) as usize + index] += pcm_sample(sample);
        }
    }

    fn emit_until(&mut self, position: i64) -> Result<(), Failure> {
        while self.timeline.position() < position {
            let Some(sample) = self.pending.pop_front() else {
                return self.timeline.silence_until(position);
            };
            self.timeline.push(sample.clamp(-1.0, 1.0))?;
        }
        Ok(())
    }
}

struct Clock {
    frequency: i64,
    start: i64,
}

impl Clock {
    fn start() -> Result<Self> {
        let mut frequency = 0;
        ensure!(
            unsafe { QueryPerformanceFrequency(&mut frequency) } != 0 && frequency > 0,
            "Windows audio clock frequency is unavailable"
        );
        let mut clock = Self {
            frequency,
            start: 0,
        };
        clock.start = clock.timestamp()?;
        Ok(clock)
    }

    fn timestamp(&self) -> Result<i64> {
        let mut counter = 0;
        ensure!(
            unsafe { QueryPerformanceCounter(&mut counter) } != 0,
            "Read Windows audio clock"
        );
        Ok((i128::from(counter) * i128::from(CLOCK_UNITS) / i128::from(self.frequency)) as i64)
    }

    fn frame_at(&self, timestamp: i64) -> i64 {
        ((i128::from(timestamp) - i128::from(self.start)) * i128::from(SAMPLE_RATE)
            / i128::from(CLOCK_UNITS)) as i64
    }

    fn now(&self) -> Result<i64> {
        Ok(self.frame_at(self.timestamp()?))
    }
}

struct Timeline<'a> {
    sent: i64,
    pending: Vec<f32>,
    send: &'a SyncSender<CaptureEvent>,
}

impl Timeline<'_> {
    fn position(&self) -> i64 {
        self.sent + self.pending.len() as i64
    }

    fn push(&mut self, sample: f32) -> Result<(), Failure> {
        self.pending.push(sample);
        if self.pending.len() == CHUNK {
            self.flush()?;
        }
        Ok(())
    }

    fn silence_until(&mut self, position: i64) -> Result<(), Failure> {
        while self.position() < position {
            let count =
                (position - self.position()).min((CHUNK - self.pending.len()) as i64) as usize;
            self.pending.resize(self.pending.len() + count, 0.0);
            if self.pending.len() == CHUNK {
                self.flush()?;
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Failure> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let samples = std::mem::replace(&mut self.pending, Vec::with_capacity(CHUNK));
        self.sent += samples.len() as i64;
        self.send(CaptureEvent::Samples(samples))
    }

    fn send(&self, event: CaptureEvent) -> Result<(), Failure> {
        self.send.try_send(event).map_err(|error| match error {
            TrySendError::Full(_) => Failure::new(
                "capture_overrun",
                "ASR could not keep up with the audio stream",
            ),
            TrySendError::Disconnected(_) => {
                Failure::new("capture_closed", "The recording consumer stopped")
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_delayed_and_overlapping_packets_once_on_one_timeline() {
        let (send, receive) = sync_channel(8);
        let mut mixer = Mixer::new(&send);
        mixer.add(0, None, 12, &[0.75_f32.to_le_bytes(); 4]);
        mixer.add(2, Some(4), 12, &[0.25_f32.to_le_bytes(); 4]);
        mixer.add(1, None, 12, &[0.5_f32.to_le_bytes(); 2]);
        mixer.emit_until(6).unwrap();
        mixer.add(5, Some(3), 12, &[(-0.5_f32).to_le_bytes(); 3]);
        mixer.add(9, Some(8), 11, &[f32::NAN.to_le_bytes(); 4]);
        assert_eq!(mixer.pending.len(), 5);
        mixer.emit_until(12).unwrap();
        mixer.timeline.flush().unwrap();
        let CaptureEvent::Samples(samples) = receive.try_recv().unwrap() else {
            panic!("expected mixed samples");
        };
        assert_eq!(
            samples,
            [
                0.75, 1.0, 1.0, 0.75, 0.25, 0.25, -0.5, -0.5, 0.0, 0.0, 0.0, 0.0
            ]
        );
        assert!(receive.try_recv().is_err());
    }

    #[test]
    fn each_endpoint_recovers_its_own_timestamps_after_resume() {
        let resume = 2 * i64::from(SAMPLE_RATE);
        let committed = 50;
        let offset = resume - committed;
        assert_eq!(
            packet_position(None, None, Some(resume), offset, 100, 20, false),
            None
        );
        assert_eq!(
            packet_position(
                Some(resume - 20),
                None,
                Some(resume),
                offset,
                100,
                20,
                false
            ),
            None
        );
        let first = packet_position(
            Some(resume - 10),
            None,
            Some(resume),
            offset,
            100,
            20,
            false,
        );
        assert_eq!(first, Some(40));
        assert_eq!(
            packet_position(None, Some(60), Some(resume), offset, 100, 20, false),
            Some(60)
        );
        let (send, receive) = sync_channel(8);
        let mut mixer = Mixer::new(&send);
        mixer.emit_until(committed).unwrap();
        mixer.timeline.flush().unwrap();
        mixer.add(first.unwrap(), None, 100, &[0.5_f32.to_le_bytes(); 20]);
        mixer.emit_until(60).unwrap();
        mixer.timeline.flush().unwrap();
        assert!(matches!(receive.try_recv().unwrap(), CaptureEvent::Samples(v) if v.len() == 50));
        assert!(matches!(receive.try_recv().unwrap(), CaptureEvent::Samples(v) if v == [0.5; 10]));
    }
}
