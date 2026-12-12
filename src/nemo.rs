//! Minimal, size-prefixed bindings to the NeMo-Speech.cpp v0.3.1 C ABI.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    mem::size_of,
    path::Path,
    ptr::{null, null_mut},
};

use anyhow::{Context, Result, ensure};
use libloading::os::windows::{
    LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, Library,
};

use crate::transcript::{SpeakerInterval, Word};

pub const SAMPLE_RATE: i32 = 16_000;
pub const ASR_MODEL: &str = "nemotron-3.5-asr-streaming-0.6b.q8_0.gguf";
pub const DIAR_MODEL: &str = "Nemotron-3-Diarization.q8_0.gguf";
type Handle = *mut c_void;
type Status = i32;

#[repr(C)]
struct Backend {
    size: usize,
    gpu: i32,
}

#[repr(C)]
struct Model {
    size: usize,
    path: *const c_char,
    name: *const c_char,
}

#[repr(C)]
struct Streaming {
    size: usize,
    chunk_size: f32,
    ctc_left_padding: f32,
    ctc_right_padding: f32,
    rnnt_right_context: i32,
}

#[repr(C)]
struct Endpointing {
    size: usize,
    enable: bool,
    vad_based: bool,
    stop_history_eou_ms: i32,
}

#[repr(C)]
struct Recognizer {
    size: usize,
    backend: *const Backend,
    model: *const Model,
    streaming: *const Streaming,
    decoder: *const c_void,
    vad: *const c_void,
    endpointing: *const Endpointing,
    postproc: *const c_void,
    diar: *const c_void,
    batching: *const c_void,
    salm: *const c_void,
}

#[repr(C)]
struct Options {
    size: usize,
    request_id: *const c_char,
    language_code: *const c_char,
    interim_results: bool,
    enable_word_time_offsets: bool,
    enable_automatic_punctuation: bool,
    verbatim_transcripts: bool,
    profanity_filter: bool,
    stop_history_eou_ms: i32,
    speech_contexts: *const c_void,
    speech_context_count: usize,
    max_alternatives: i32,
    enable_speaker_diarization: bool,
    max_speaker_count: i32,
}

#[repr(C)]
struct DiarModel {
    size: usize,
    model_path: *const c_char,
    gpu: i32,
    preset: *const c_char,
    chunk_frames: i32,
    right_context_frames: i32,
    left_context_frames: i32,
    fifo_frames: i32,
    spkcache_frames: i32,
    update_period_frames: i32,
}

#[derive(Clone, Default)]
#[repr(C)]
struct DiarSegment {
    start_time: f64,
    end_time: f64,
    speaker: i32,
}

macro_rules! bindings {
    ($($field:ident : $signature:ty = $symbol:literal;)+) => {
        struct Api {
            $($field: $signature,)+
            _library: Library,
        }

        impl Api {
            fn load(path: &Path) -> Result<Self> {
                // Load dependencies from the same directory as the SDK or Windows' own DLL locations.
                let library = unsafe {
                    Library::load_with_flags(path, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)
                }.with_context(|| format!("Load {}", path.display()))?;
                Ok(Self {
                    $($field: *unsafe { library.get(concat!($symbol, "\0").as_bytes()) }
                        .with_context(|| format!("Resolve {}", $symbol))?,)+
                    _library: library,
                })
            }
        }
    };
}

bindings! {
    version: unsafe extern "C" fn() -> *const c_char = "nemo_speech_asr_version";
    last_error: unsafe extern "C" fn() -> *const c_char = "nemo_speech_asr_last_error";
    asr_create: unsafe extern "C" fn(*const Recognizer, *mut Handle) -> Status = "nemo_speech_asr_create";
    asr_destroy: unsafe extern "C" fn(Handle) = "nemo_speech_asr_destroy";
    options: unsafe extern "C" fn() -> Options = "nemo_speech_asr_recognition_options_default";
    asr_open: unsafe extern "C" fn(Handle, *const Options, *mut Handle) -> Status = "nemo_speech_asr_streaming_recognize";
    asr_push: unsafe extern "C" fn(Handle, *const f32, usize, i32) -> Status = "nemo_speech_asr_stream_push_f32";
    asr_next: unsafe extern "C" fn(Handle, *mut Handle) -> Status = "nemo_speech_asr_stream_next";
    asr_finish: unsafe extern "C" fn(Handle) -> Status = "nemo_speech_asr_stream_finish";
    asr_close: unsafe extern "C" fn(Handle) = "nemo_speech_asr_stream_close";
    result_destroy: unsafe extern "C" fn(Handle) = "nemo_speech_asr_result_destroy";
    is_final: unsafe extern "C" fn(Handle) -> bool = "nemo_speech_asr_result_is_final";
    audio_processed: unsafe extern "C" fn(Handle) -> f32 = "nemo_speech_asr_result_audio_processed";
    alternative_count: unsafe extern "C" fn(Handle) -> usize = "nemo_speech_asr_result_alternative_count";
    transcript: unsafe extern "C" fn(Handle, usize) -> *const c_char = "nemo_speech_asr_result_transcript";
    word_count: unsafe extern "C" fn(Handle, usize) -> usize = "nemo_speech_asr_result_word_count";
    word_text: unsafe extern "C" fn(Handle, usize, usize) -> *const c_char = "nemo_speech_asr_result_word_text";
    word_start: unsafe extern "C" fn(Handle, usize, usize) -> i32 = "nemo_speech_asr_result_word_start_time";
    word_end: unsafe extern "C" fn(Handle, usize, usize) -> i32 = "nemo_speech_asr_result_word_end_time";
    diar_create: unsafe extern "C" fn(*const DiarModel, *mut Handle) -> Status = "nemo_speech_diar_create";
    diar_destroy: unsafe extern "C" fn(Handle) = "nemo_speech_diar_destroy";
    diar_num_speakers: unsafe extern "C" fn(Handle) -> i32 = "nemo_speech_diar_num_speakers";
    diar_open: unsafe extern "C" fn(Handle, *mut Handle) -> Status = "nemo_speech_diar_stream_open";
    diar_push: unsafe extern "C" fn(Handle, *const f32, usize, i32) -> Status = "nemo_speech_diar_stream_push_f32";
    diar_finish: unsafe extern "C" fn(Handle) -> Status = "nemo_speech_diar_stream_finish";
    diar_close: unsafe extern "C" fn(Handle) = "nemo_speech_diar_stream_close";
    diar_segments: unsafe extern "C" fn(Handle, *const c_void, *mut DiarSegment, usize, *mut usize) -> Status = "nemo_speech_diar_segments";
}

impl Api {
    fn check(&self, status: Status, operation: &str) -> Result<()> {
        ensure!(
            status == 0,
            "{operation} ({status}): {}",
            self.copy_string(unsafe { (self.last_error)() })
        );
        Ok(())
    }

    // All non-null pointers passed here are SDK-owned C strings and are copied on the calling thread.
    fn copy_string(&self, value: *const c_char) -> String {
        if value.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned()
    }
}

fn asset(root: &Path, path: &str) -> Result<std::path::PathBuf> {
    let path = root.join(path);
    let canonical = path
        .canonicalize()
        .with_context(|| format!("Locate {}", path.display()))?;
    ensure!(
        canonical.is_file() && canonical.starts_with(root),
        "Invalid portable asset {}",
        path.display()
    );
    Ok(canonical)
}

pub struct Engine {
    api: Api,
    recognizer: Handle,
    diarizer: Handle,
}

impl Engine {
    pub fn load(root: &Path) -> Result<Self> {
        let asr_path = asset(root, &format!("models/{ASR_MODEL}"))?;
        let diar_path = asset(root, &format!("models/{DIAR_MODEL}"))?;
        let sdk = asset(root, "runtime/nemo_speech_asr_c.dll")?;
        // ggml on Windows opens UTF-8 model paths. Preserve Unicode and extended-length paths.
        let asr_path = CString::new(asr_path.to_str().context("ASR path is not valid Unicode")?)?;
        let diar_path = CString::new(
            diar_path
                .to_str()
                .context("Diarization path is not valid Unicode")?,
        )?;
        let api = Api::load(&sdk)?;
        let mut engine = Self {
            api,
            recognizer: null_mut(),
            diarizer: null_mut(),
        };

        let backend = Backend {
            size: size_of::<Backend>(),
            gpu: 0,
        };
        let model = Model {
            size: size_of::<Model>(),
            path: asr_path.as_ptr(),
            name: null(),
        };
        let streaming = Streaming {
            size: size_of::<Streaming>(),
            chunk_size: 0.16,
            ctc_left_padding: 1.92,
            ctc_right_padding: 1.92,
            rnnt_right_context: 3,
        };
        let endpointing = Endpointing {
            size: size_of::<Endpointing>(),
            enable: true,
            vad_based: false,
            stop_history_eou_ms: 800,
        };
        let config = Recognizer {
            size: size_of::<Recognizer>(),
            backend: &backend,
            model: &model,
            streaming: &streaming,
            decoder: null(),
            vad: null(),
            endpointing: &endpointing,
            postproc: null(),
            diar: null(),
            batching: null(),
            salm: null(),
        };
        let cost = unsafe { (engine.api.asr_create)(&config, &mut engine.recognizer) };
        engine.api.check(cost, "Load Nemotron streaming ASR")?;
        ensure!(
            !engine.recognizer.is_null(),
            "SDK returned an empty ASR model handle"
        );

        let diar = DiarModel {
            size: size_of::<DiarModel>(),
            model_path: diar_path.as_ptr(),
            gpu: 0,
            preset: c"v3-offline".as_ptr(),
            chunk_frames: 0,
            right_context_frames: 0,
            left_context_frames: -1,
            fifo_frames: 0,
            spkcache_frames: 0,
            update_period_frames: 0,
        };
        let status = unsafe { (engine.api.diar_create)(&diar, &mut engine.diarizer) };
        engine.api.check(status, "Load Nemotron 3 Diarization")?;
        ensure!(
            !engine.diarizer.is_null(),
            "SDK returned an empty diarization model handle"
        );
        ensure!(
            unsafe { (engine.api.diar_num_speakers)(engine.diarizer) } == 8,
            "Expected the eight-speaker Nemotron 3 Diarization model"
        );
        Ok(engine)
    }

    pub fn version(&self) -> String {
        self.api.copy_string(unsafe { (self.api.version)() })
    }

    pub fn asr(&self, language: &str) -> Result<AsrStream<'_>> {
        let language = CString::new(language)?;
        let mut options = unsafe { (self.api.options)() };
        options.language_code = language.as_ptr();
        options.interim_results = true;
        options.enable_word_time_offsets = true;
        options.enable_automatic_punctuation = true;
        let mut stream = AsrStream {
            api: &self.api,
            handle: null_mut(),
        };
        let status = unsafe { (self.api.asr_open)(self.recognizer, &options, &mut stream.handle) };
        self.api.check(status, "Open streaming ASR")?;
        ensure!(
            !stream.handle.is_null(),
            "SDK returned an empty ASR stream handle"
        );
        Ok(stream)
    }

    pub fn diarization(&self) -> Result<DiarStream<'_>> {
        let mut stream = DiarStream {
            api: &self.api,
            handle: null_mut(),
        };
        let status = unsafe { (self.api.diar_open)(self.diarizer, &mut stream.handle) };
        self.api.check(status, "Open diarization stream")?;
        ensure!(
            !stream.handle.is_null(),
            "SDK returned an empty diarization stream handle"
        );
        Ok(stream)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            if !self.diarizer.is_null() {
                (self.api.diar_destroy)(self.diarizer);
            }
            if !self.recognizer.is_null() {
                (self.api.asr_destroy)(self.recognizer);
            }
        }
    }
}

pub struct AsrStream<'a> {
    api: &'a Api,
    handle: Handle,
}

pub struct Decoded {
    pub is_final: bool,
    pub audio_ms: u64,
    pub text: String,
    pub words: Vec<Word>,
}

impl AsrStream<'_> {
    pub fn push(&mut self, samples: &[f32]) -> Result<()> {
        let status = unsafe {
            (self.api.asr_push)(self.handle, samples.as_ptr(), samples.len(), SAMPLE_RATE)
        };
        self.api.check(status, "Feed ASR")
    }

    pub fn finish(&mut self) -> Result<()> {
        let status = unsafe { (self.api.asr_finish)(self.handle) };
        self.api.check(status, "Flush ASR")
    }

    pub fn next(&mut self) -> Result<Option<Decoded>> {
        let mut result = null_mut();
        let status = unsafe { (self.api.asr_next)(self.handle, &mut result) };
        self.api.check(status, "Read ASR result")?;
        if result.is_null() {
            return Ok(None);
        }
        let api = self.api;
        let decoded = unsafe {
            let is_final = (api.is_final)(result);
            let audio_ms = ((api.audio_processed)(result) as f64 * 1000.0).round() as u64;
            let mut decoded = Decoded {
                is_final,
                audio_ms,
                text: String::new(),
                words: Vec::new(),
            };
            if (api.alternative_count)(result) > 0 {
                decoded.text = api.copy_string((api.transcript)(result, 0));
                if is_final {
                    decoded.words = (0..(api.word_count)(result, 0))
                        .map(|i| Word {
                            start_ms: (api.word_start)(result, 0, i).max(0) as u64,
                            end_ms: (api.word_end)(result, 0, i).max(0) as u64,
                            text: api.copy_string((api.word_text)(result, 0, i)),
                        })
                        .collect();
                }
            }
            (api.result_destroy)(result);
            decoded
        };
        Ok(Some(decoded))
    }
}

impl Drop for AsrStream<'_> {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.api.asr_close)(self.handle) }
        }
    }
}

pub struct DiarStream<'a> {
    api: &'a Api,
    handle: Handle,
}

impl DiarStream<'_> {
    pub fn push(&mut self, samples: &[f32]) -> Result<()> {
        let status = unsafe {
            (self.api.diar_push)(self.handle, samples.as_ptr(), samples.len(), SAMPLE_RATE)
        };
        self.api.check(status, "Feed diarization")
    }

    pub fn finish(self) -> Result<Vec<SpeakerInterval>> {
        let status = unsafe { (self.api.diar_finish)(self.handle) };
        self.api.check(status, "Flush diarization")?;
        let mut count = 0;
        let status =
            unsafe { (self.api.diar_segments)(self.handle, null(), null_mut(), 0, &mut count) };
        self.api.check(status, "Count speaker intervals")?;
        if count == 0 {
            return Ok(Vec::new());
        }
        let mut segments = vec![DiarSegment::default(); count];
        let status = unsafe {
            (self.api.diar_segments)(
                self.handle,
                null(),
                segments.as_mut_ptr(),
                segments.len(),
                &mut count,
            )
        };
        self.api.check(status, "Read speaker intervals")?;
        Ok(segments
            .into_iter()
            .take(count)
            .filter(|s| (1..=8).contains(&s.speaker))
            .map(|s| SpeakerInterval {
                start_ms: (s.start_time * 1000.0).round() as u64,
                end_ms: (s.end_time * 1000.0).round() as u64,
                speaker: s.speaker as u8,
            })
            .collect())
    }
}

impl Drop for DiarStream<'_> {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.api.diar_close)(self.handle) }
        }
    }
}
