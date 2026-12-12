use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tempfile::{NamedTempFile, tempdir_in};
use uuid::Uuid;

use crate::transcript::{FinalTranscript, Segment, Utterance};

const METADATA: &str = "metadata.json";
const AUDIO: &str = "capture.wav";
const RAW: &str = "transcript_raw.json";
const FINAL: &str = "transcript_final.json";
const VERSION: u32 = 1;
const RUN_PREFIX: &str = "run-";
const DELETED_PREFIX: &str = "deleted-";

#[derive(Clone)]
pub struct Library(Arc<Storage>);

#[derive(Debug, PartialEq, Eq)]
pub enum DeleteRecording {
    Deleted,
    Missing,
    Temporary,
}

struct Storage {
    archived: PathBuf,
    runs: PathBuf,
    run: PathBuf,
    lock_path: PathBuf,
    run_lock: Option<File>,
}

impl Drop for Storage {
    fn drop(&mut self) {
        if let Ok(_guard) = exclusive_lock(&self.lock_path) {
            drop(self.run_lock.take());
            let _ = fs::remove_dir_all(&self.run);
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Metadata {
    version: u32,
    id: Uuid,
    started_at_ms: u64,
    duration_ms: u64,
    language: String,
    #[serde(default)]
    archived_at_ms: Option<u64>,
    #[serde(default)]
    error: Option<String>,
    speaker_ids: BTreeSet<String>,
    speaker_aliases: BTreeMap<String, String>,
    peaks: Vec<f32>,
}

#[derive(Serialize)]
pub struct Summary {
    id: Uuid,
    started_at_ms: u64,
    duration_ms: u64,
    archived: bool,
    speaker_names: Vec<String>,
    speaker_labels: Vec<SpeakerLabel>,
    state: &'static str,
}

#[derive(Serialize)]
struct SpeakerLabel {
    speaker_id: String,
    alias: Option<String>,
}

impl SpeakerLabel {
    fn number(&self) -> Option<u8> {
        self.speaker_id.strip_prefix("SPEAKER_")?.parse().ok()
    }
}

#[derive(Serialize)]
pub struct Listing {
    recordings: Vec<Summary>,
    archived_count: usize,
}

#[derive(Serialize)]
pub struct Detail {
    #[serde(flatten)]
    summary: Summary,
    language: String,
    archived_at_ms: Option<u64>,
    error: Option<String>,
    segments: Vec<Segment>,
    raw_utterances: Vec<Utterance>,
    speaker_aliases: BTreeMap<String, String>,
    peaks: Vec<f32>,
    formatted_text: String,
}

impl Metadata {
    fn summary(&self) -> Summary {
        let speaker_labels: Vec<_> = self
            .speaker_ids
            .iter()
            .map(|id| SpeakerLabel {
                speaker_id: id.clone(),
                alias: self.speaker_aliases.get(id).cloned(),
            })
            .collect();
        Summary {
            id: self.id,
            started_at_ms: self.started_at_ms,
            duration_ms: self.duration_ms,
            archived: self.archived_at_ms.is_some(),
            speaker_names: speaker_labels
                .iter()
                .map(|speaker| {
                    speaker.alias.clone().unwrap_or_else(|| {
                        speaker
                            .number()
                            .map(|number| format!("Người nói {number}"))
                            .unwrap_or_else(|| speaker.speaker_id.clone())
                    })
                })
                .collect(),
            speaker_labels,
            state: if self.error.is_some() {
                "failed"
            } else {
                "complete"
            },
        }
    }
}

impl Library {
    pub fn open(portable_root: &Path) -> Result<Self> {
        let data = subdirectory(&portable_root.canonicalize()?, "data")?;
        let archived = subdirectory(&data, "recordings")?;
        let runs = subdirectory(&data, "recording-runs")?;
        let lock_path = runs.join("library.lock");
        let _guard = exclusive_lock(&lock_path)?;

        for entry in fs::read_dir(&runs)? {
            let entry = entry?;
            let path = entry.path();
            if !entry.file_type()?.is_dir() || !managed_directory(&path, RUN_PREFIX) {
                continue;
            }
            // The inventory lock prevents a new run from appearing before its lease is locked.
            let Ok(lease) = open_lock(&path.join("run.lock")) else {
                continue;
            };
            if lease.try_lock().is_ok() {
                drop(lease);
                let _ = fs::remove_dir_all(&path);
            }
        }

        for entry in fs::read_dir(&archived)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() && managed_directory(&path, DELETED_PREFIX) {
                purge_deleted(&path);
            }
        }

        let run = runs.join(format!("{RUN_PREFIX}{}", Uuid::new_v4()));
        fs::create_dir(&run)?;
        let run_lock = exclusive_lock(&run.join("run.lock"))?;
        Ok(Self(Arc::new(Storage {
            archived,
            runs,
            run,
            lock_path,
            run_lock: Some(run_lock),
        })))
    }

    pub fn temp_dir(&self) -> &Path {
        &self.0.run
    }

    pub fn keep(
        &self,
        id: Uuid,
        started_at_ms: u64,
        wav_path: &Path,
        raw: &[Utterance],
        final_transcript: &FinalTranscript,
        error: Option<&str>,
    ) -> Result<()> {
        let staged = tempdir_in(&self.0.run)?;
        copy_synced(wav_path, &staged.path().join(AUDIO))?;
        let metadata = Metadata {
            version: VERSION,
            id,
            started_at_ms,
            duration_ms: final_transcript.duration_ms,
            language: final_transcript.language.clone(),
            archived_at_ms: None,
            error: error.map(str::to_owned),
            speaker_ids: final_transcript
                .segments
                .iter()
                .filter_map(|s| s.speaker_id.clone())
                .collect(),
            speaker_aliases: BTreeMap::new(),
            peaks: wav_peaks(&staged.path().join(AUDIO))?,
        };
        write_json(staged.path(), RAW, raw)?;
        write_json(staged.path(), FINAL, final_transcript)?;
        write_json(staged.path(), METADATA, &metadata)?;
        let _guard = exclusive_lock(&self.0.lock_path)?;
        if self.find(id)?.is_none() {
            fs::rename(staged.path(), self.0.run.join(id.to_string()))?;
        }
        Ok(())
    }

    pub fn archive(&self, id: Uuid) -> Result<()> {
        let _guard = exclusive_lock(&self.0.lock_path)?;
        let (source, mut metadata) = self.find(id)?.context("Recording not found")?;
        if metadata.archived_at_ms.is_some() {
            return Ok(());
        }
        let staged = tempdir_in(&self.0.run)?;
        for filename in [AUDIO, RAW, FINAL] {
            copy_synced(&source.join(filename), &staged.path().join(filename))?;
        }
        metadata.archived_at_ms = Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)?
                .as_millis()
                .try_into()?,
        );
        write_json(staged.path(), METADATA, &metadata)?;
        let destination = self.0.archived.join(id.to_string());
        ensure!(
            !destination.try_exists()?,
            "Archive destination is already occupied: {}",
            destination.display()
        );
        fs::rename(staged.path(), destination)?;
        let _ = fs::remove_dir_all(source);
        Ok(())
    }

    pub fn delete_archived(&self, id: Uuid) -> Result<DeleteRecording> {
        let _guard = exclusive_lock(&self.0.lock_path)?;
        ensure!(
            checked_directory(&self.0.archived)?,
            "Archive directory is missing"
        );
        let name = id.to_string();
        let archive = self.0.archived.join(&name);
        if !checked_directory(&archive)? {
            return Ok(if self.find(id)?.is_some() {
                DeleteRecording::Temporary
            } else {
                DeleteRecording::Missing
            });
        }
        read_package(&archive, id, true)?.context("Archived recording disappeared")?;

        let deleted = self.0.archived.join(format!("{DELETED_PREFIX}{id}"));
        if checked_directory(&deleted)? {
            fs::remove_dir_all(&deleted)?;
        }
        ensure!(
            checked_directory(&self.0.runs)?,
            "Recording run directory is missing"
        );
        for entry in fs::read_dir(&self.0.runs)? {
            let entry = entry?;
            let run = entry.path();
            if !entry.file_type()?.is_dir() || !managed_directory(&run, RUN_PREFIX) {
                continue;
            }
            let temporary = run.join(&name);
            if checked_directory(&temporary)? {
                // Archive cleanup can leave a complete or partially removed copy.
                fs::remove_dir_all(&temporary)?;
            }
        }

        // Detach the whole package before cleanup can partially remove its contents.
        fs::rename(&archive, &deleted)?;
        purge_deleted(&deleted);
        Ok(DeleteRecording::Deleted)
    }

    pub fn rename_speaker(&self, id: Uuid, speaker_id: String, name: String) -> Result<bool> {
        let _guard = exclusive_lock(&self.0.lock_path)?;
        let Some((directory, mut metadata)) = self.find(id)? else {
            return Ok(false);
        };
        if !metadata.speaker_ids.contains(&speaker_id) {
            return Ok(false);
        }
        metadata.speaker_aliases.insert(speaker_id, name);
        write_json(&directory, METADATA, &metadata)?;
        Ok(true)
    }

    pub fn list(&self, archived: Option<bool>, query: &str) -> Result<Listing> {
        let _guard = exclusive_lock(&self.0.lock_path)?;
        let query = query.trim().to_lowercase();
        let mut recordings = Vec::new();
        let mut archived_count = 0;
        let mut seen = BTreeSet::new();
        for directory in [&self.0.archived, &self.0.run] {
            for entry in fs::read_dir(directory)? {
                let entry = entry?;
                let Some(id) = entry
                    .file_name()
                    .to_str()
                    .and_then(|name| Uuid::parse_str(name).ok())
                else {
                    continue;
                };
                let Ok(Some(metadata)) =
                    read_package(&entry.path(), id, directory == &self.0.archived)
                else {
                    continue;
                };
                if !seen.insert(id) {
                    continue;
                }
                let summary = metadata.summary();
                archived_count += usize::from(summary.archived);
                if archived.is_none_or(|only| summary.archived == only)
                    && (query.is_empty() || matches_query(&summary, &query))
                {
                    recordings.push(summary);
                }
            }
        }
        recordings.sort_unstable_by_key(|entry| (std::cmp::Reverse(entry.started_at_ms), entry.id));
        Ok(Listing {
            recordings,
            archived_count,
        })
    }

    pub fn detail(&self, id: Uuid) -> Result<Option<Detail>> {
        let _guard = exclusive_lock(&self.0.lock_path)?;
        let Some((directory, metadata)) = self.find(id)? else {
            return Ok(None);
        };
        let final_transcript: FinalTranscript = read_json(&directory.join(FINAL))?;
        Ok(Some(Detail {
            summary: metadata.summary(),
            language: metadata.language,
            archived_at_ms: metadata.archived_at_ms,
            error: metadata.error,
            segments: final_transcript.segments,
            raw_utterances: read_json(&directory.join(RAW))?,
            speaker_aliases: metadata.speaker_aliases,
            peaks: metadata.peaks,
            formatted_text: final_transcript.formatted_text,
        }))
    }

    pub fn audio(&self, id: Uuid) -> Result<Option<File>> {
        let _guard = exclusive_lock(&self.0.lock_path)?;
        self.find(id)?
            .map(|(directory, _)| File::open(directory.join(AUDIO)))
            .transpose()
            .map_err(Into::into)
    }

    pub fn exists(&self, id: Uuid) -> Result<bool> {
        let _guard = exclusive_lock(&self.0.lock_path)?;
        Ok(self.find(id)?.is_some())
    }

    fn find(&self, id: Uuid) -> Result<Option<(PathBuf, Metadata)>> {
        for (root, archived) in [(&self.0.archived, true), (&self.0.run, false)] {
            let directory = root.join(id.to_string());
            if let Some(metadata) = read_package(&directory, id, archived)? {
                return Ok(Some((directory, metadata)));
            }
        }
        Ok(None)
    }
}

fn has_managed_name(path: &Path, prefix: &str) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(prefix))
        .and_then(|name| Uuid::parse_str(name).ok())
        .is_some()
}

fn managed_directory(path: &Path, prefix: &str) -> bool {
    has_managed_name(path, prefix) && path.canonicalize().ok().as_deref() == Some(path)
}

fn checked_directory(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => ensure!(
            metadata.is_dir() && path.canonicalize()? == path,
            "Invalid recording directory {}",
            path.display()
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    }
    Ok(true)
}

fn purge_deleted(path: &Path) {
    if let Err(error) = fs::remove_dir_all(path) {
        eprintln!("Purge deleted recording {}: {error}", path.display());
    }
}

pub(crate) fn subdirectory(parent: &Path, name: &str) -> Result<PathBuf> {
    let path = parent.join(name);
    match fs::create_dir(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    let resolved = path.canonicalize()?;
    ensure!(
        resolved.is_dir() && resolved == path,
        "Invalid portable directory {}",
        path.display()
    );
    Ok(resolved)
}

fn open_lock(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

pub(crate) fn exclusive_lock(path: &Path) -> io::Result<File> {
    let file = open_lock(path)?;
    file.lock()?;
    Ok(file)
}

fn read_package(directory: &Path, id: Uuid, archived: bool) -> Result<Option<Metadata>> {
    if !directory.is_dir() {
        return Ok(None);
    }
    let metadata: Metadata = read_json(&directory.join(METADATA))?;
    ensure!(
        metadata.id == id
            && metadata.version == VERSION
            && metadata.archived_at_ms.is_some() == archived,
        "Invalid metadata in {}",
        directory.display()
    );
    ensure!(
        [AUDIO, RAW, FINAL]
            .iter()
            .all(|name| directory.join(name).is_file()),
        "Incomplete recording package in {}",
        directory.display()
    );
    Ok(Some(metadata))
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_reader(BufReader::new(File::open(path)?))
        .with_context(|| format!("Read {}", path.display()))
}

pub(crate) fn write_json<T: Serialize + ?Sized>(
    directory: &Path,
    name: &str,
    value: &T,
) -> Result<()> {
    let mut file = NamedTempFile::new_in(directory)?;
    {
        let mut writer = BufWriter::new(file.as_file_mut());
        serde_json::to_writer(&mut writer, value)?;
        writer.flush()?;
    }
    file.as_file().sync_all()?;
    file.persist(directory.join(name))?;
    Ok(())
}

fn copy_synced(source: &Path, destination: &Path) -> Result<()> {
    let mut input = File::open(source)?;
    let mut output = File::create_new(destination)?;
    io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    Ok(())
}

fn wav_peaks(path: &Path) -> Result<Vec<f32>> {
    const MAX_BUCKETS: u64 = 240;
    let file = File::open(path)?;
    let file_length = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut header = [0; 12];
    reader.read_exact(&mut header)?;
    ensure!(
        &header[..4] == b"RIFF" && &header[8..] == b"WAVE",
        "Invalid WAV header"
    );
    let mut sample_format = None;
    loop {
        let mut chunk = [0; 8];
        reader.read_exact(&mut chunk)?;
        let length = u64::from(u32::from_le_bytes(chunk[4..].try_into()?));
        let end = reader.stream_position()? + length;
        ensure!(end <= file_length, "Truncated WAV chunk");
        match &chunk[..4] {
            b"fmt " => {
                ensure!(length >= 16, "Invalid WAV format chunk");
                let mut format = [0; 16];
                reader.read_exact(&mut format)?;
                let encoding = u16::from_le_bytes(format[0..2].try_into()?);
                let channels = u16::from_le_bytes(format[2..4].try_into()?);
                let bits = u16::from_le_bytes(format[14..16].try_into()?);
                ensure!(
                    channels == 1 && matches!((encoding, bits), (1, 16) | (3, 32)),
                    "Unsupported review WAV format"
                );
                sample_format = Some(usize::from(bits / 8));
            }
            b"data" => {
                let bytes_per_sample = sample_format.context("Missing WAV format chunk")?;
                ensure!(
                    length % bytes_per_sample as u64 == 0,
                    "Incomplete WAV sample"
                );
                let samples = length / bytes_per_sample as u64;
                let buckets = samples.min(MAX_BUCKETS);
                let mut peaks = vec![0.0_f32; buckets as usize];
                let mut buffer = [0; 64 * 1024];
                let mut offset = 0;
                while offset < samples {
                    let count =
                        (samples - offset).min((buffer.len() / bytes_per_sample) as u64) as usize;
                    reader.read_exact(&mut buffer[..count * bytes_per_sample])?;
                    for (index, bytes) in buffer[..count * bytes_per_sample]
                        .chunks_exact(bytes_per_sample)
                        .enumerate()
                    {
                        let value = if bytes_per_sample == 2 {
                            f32::from(i16::from_le_bytes(bytes.try_into()?)) / 32768.0
                        } else {
                            f32::from_le_bytes(bytes.try_into()?)
                        };
                        let bucket = ((offset + index as u64) * buckets / samples) as usize;
                        peaks[bucket] = peaks[bucket].max(value.abs().min(1.0));
                    }
                    offset += count as u64;
                }
                return Ok(peaks);
            }
            _ => {}
        }
        reader.seek(SeekFrom::Start(end + length % 2))?;
    }
}

fn matches_query(summary: &Summary, query: &str) -> bool {
    if summary
        .speaker_names
        .iter()
        .any(|name| name.to_lowercase().contains(query))
        || summary.speaker_labels.iter().any(|label| {
            label.alias.is_none()
                && label
                    .number()
                    .is_some_and(|number| format!("speaker {number}").contains(query))
        })
    {
        return true;
    }
    let Some((year, month, day, hour, minute)) = local_time(summary.started_at_ms) else {
        return false;
    };
    [
        format!("{day:02}/{month:02}/{year:04} {hour:02}:{minute:02}"),
        format!("{day}/{month}/{year} {hour:02}:{minute:02}"),
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}"),
    ]
    .iter()
    .any(|date| date.contains(query))
}

#[cfg(windows)]
fn local_time(ms: u64) -> Option<(u16, u16, u16, u16, u16)> {
    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[derive(Default)]
    #[repr(C)]
    struct CalendarTime {
        year: u16,
        month: u16,
        weekday: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millisecond: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FileTimeToSystemTime(input: *const FileTime, output: *mut CalendarTime) -> i32;
        fn SystemTimeToTzSpecificLocalTimeEx(
            zone: *const std::ffi::c_void,
            input: *const CalendarTime,
            output: *mut CalendarTime,
        ) -> i32;
    }
    let ticks = ms.checked_add(11_644_473_600_000)?.checked_mul(10_000)?;
    let file = FileTime {
        low: ticks as u32,
        high: (ticks >> 32) as u32,
    };
    let mut utc = CalendarTime::default();
    let mut local = CalendarTime::default();
    // A null time zone instructs Windows to use the machine's configured zone.
    if unsafe { FileTimeToSystemTime(&file, &mut utc) } == 0
        || unsafe { SystemTimeToTzSpecificLocalTimeEx(std::ptr::null(), &utc, &mut local) } == 0
    {
        return None;
    }
    Some((local.year, local.month, local.day, local.hour, local.minute))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn fixture(library: &Library, started_at_ms: u64, sample_count: usize) -> Uuid {
        let mut wav = NamedTempFile::new_in(library.temp_dir()).unwrap();
        let size = (sample_count * 4) as u32;
        let header = [
            b"RIFF".as_slice(),
            &(size + 48).to_le_bytes(),
            b"WAVEfmt ",
            &16u32.to_le_bytes(),
            &3u16.to_le_bytes(),
            &1u16.to_le_bytes(),
            &16_000u32.to_le_bytes(),
            &64_000u32.to_le_bytes(),
            &4u16.to_le_bytes(),
            &32u16.to_le_bytes(),
            b"fact",
            &4u32.to_le_bytes(),
            &(sample_count as u32).to_le_bytes(),
            b"data",
            &size.to_le_bytes(),
        ]
        .concat();
        wav.write_all(&header).unwrap();
        let samples = (-0.75_f32).to_le_bytes().repeat(sample_count);
        wav.write_all(&samples).unwrap();
        let id = Uuid::new_v4();
        let transcript = FinalTranscript {
            language: "vi-VN".into(),
            duration_ms: sample_count as u64 / 16,
            segments: vec![Segment {
                start_ms: 0,
                end_ms: 10,
                speaker_id: Some("SPEAKER_01".into()),
                text: "Xin chào.".into(),
            }],
            formatted_text: "Xin chào.".into(),
        };
        let raw = [Utterance {
            start_ms: 0,
            end_ms: 10,
            text: "xin chào".into(),
            words: vec![],
        }];
        library
            .keep(id, started_at_ms, wav.path(), &raw, &transcript, None)
            .unwrap();
        id
    }

    #[test]
    fn archive_retry_concurrent_rename_and_restart() {
        let portable = tempfile::tempdir().unwrap();
        let library = Library::open(portable.path()).unwrap();
        let first = fixture(&library, 1_800_000_000_000, 400);
        let second = fixture(&library, 1_800_000_010_000, 200);
        for query in ["Người nói 1", "Speaker 1"] {
            assert_eq!(library.list(None, query).unwrap().recordings.len(), 2);
        }
        let blocked_target = library.0.archived.join(first.to_string());
        File::create(&blocked_target).unwrap();
        assert!(library.archive(first).is_err());
        assert!(!library.detail(first).unwrap().unwrap().summary.archived);
        fs::remove_file(blocked_target).unwrap();
        std::thread::scope(|scope| {
            let a = scope.spawn(|| library.archive(first).unwrap());
            let b = scope.spawn(|| library.archive(first).unwrap());
            let rename = scope.spawn(|| {
                assert!(
                    library
                        .rename_speaker(first, "SPEAKER_01".into(), "Mai".into())
                        .unwrap()
                );
            });
            a.join().unwrap();
            b.join().unwrap();
            rename.join().unwrap();
        });
        let listing = library.list(None, "").unwrap();
        assert_eq!(
            listing
                .recordings
                .iter()
                .map(|row| row.id)
                .collect::<Vec<_>>(),
            [second, first]
        );
        assert_eq!(listing.archived_count, 1);
        let detail = library.detail(first).unwrap().unwrap();
        assert_eq!(detail.raw_utterances[0].text, "xin chào");
        assert_eq!(detail.segments[0].text, "Xin chào.");
        assert_eq!(detail.peaks, vec![0.75; 240]);
        assert_eq!(detail.language, "vi-VN");
        assert_eq!(detail.summary.speaker_names, ["Mai"]);
        assert_eq!(
            serde_json::to_value(&detail.summary).unwrap()["speaker_labels"],
            serde_json::json!([{ "speaker_id": "SPEAKER_01", "alias": "Mai" }]),
        );
        assert!(
            library
                .list(Some(true), "Speaker 1")
                .unwrap()
                .recordings
                .is_empty()
        );
        assert_eq!(library.list(Some(true), "mAI").unwrap().recordings.len(), 1);
        let (year, month, day, _, _) = local_time(detail.summary.started_at_ms).unwrap();
        assert_eq!(
            library
                .list(Some(true), &format!("{day:02}/{month:02}/{year:04}"))
                .unwrap()
                .recordings
                .len(),
            1
        );
        drop(library);
        let library = Library::open(portable.path()).unwrap();
        assert!(!library.exists(second).unwrap());
        assert!(library.exists(first).unwrap());
        assert_eq!(
            library.detail(first).unwrap().unwrap().speaker_aliases["SPEAKER_01"],
            "Mai"
        );
    }

    #[test]
    fn startup_sweeps_abandoned_runs_and_preserves_live_runs() {
        let portable = tempfile::tempdir().unwrap();
        let first = Library::open(portable.path()).unwrap();
        let id = fixture(&first, 0, 0);
        let root = first.temp_dir().parent().unwrap();
        let abandoned = root.join(format!("{RUN_PREFIX}{}", Uuid::new_v4()));
        fs::create_dir(&abandoned).unwrap();
        File::create(abandoned.join("unfinished")).unwrap();
        let unrelated = root.join(Uuid::new_v4().to_string());
        fs::create_dir(&unrelated).unwrap();
        let second = Library::open(portable.path()).unwrap();
        assert!(!abandoned.exists());
        assert!(unrelated.exists());
        assert!(first.exists(id).unwrap());
        assert!(!second.exists(id).unwrap());
        assert!(first.detail(id).unwrap().unwrap().peaks.is_empty());
    }

    #[test]
    fn deleting_archive_removes_package_and_leftovers_across_live_runs() {
        let portable = tempfile::tempdir().unwrap();
        let first = Library::open(portable.path()).unwrap();
        let second = Library::open(portable.path()).unwrap();
        let id = fixture(&first, 0, 400);
        let temp_id = fixture(&first, 1, 200);
        assert_eq!(
            first.delete_archived(id).unwrap(),
            DeleteRecording::Temporary
        );
        assert_eq!(
            second.delete_archived(id).unwrap(),
            DeleteRecording::Missing
        );

        let original = first.temp_dir().join(id.to_string());
        let leftover = second.temp_dir().join(id.to_string());
        fs::create_dir(&leftover).unwrap();
        for name in [METADATA, AUDIO, RAW, FINAL] {
            fs::copy(original.join(name), leftover.join(name)).unwrap();
        }
        first.archive(id).unwrap();

        let archive = first.0.archived.join(id.to_string());
        let deleted = first.0.archived.join(format!("{DELETED_PREFIX}{id}"));
        File::create(&deleted).unwrap();
        assert!(first.delete_archived(id).is_err());
        assert!(first.detail(id).unwrap().unwrap().summary.archived);
        assert!(leftover.exists());
        fs::remove_file(&deleted).unwrap();

        assert_eq!(first.delete_archived(id).unwrap(), DeleteRecording::Deleted);
        assert_eq!(first.delete_archived(id).unwrap(), DeleteRecording::Missing);
        assert!(!archive.exists());
        assert!(!deleted.exists());
        assert!(!original.exists());
        assert!(!leftover.exists());
        for library in [&first, &second] {
            assert!(!library.exists(id).unwrap());
            assert!(library.detail(id).unwrap().is_none());
            assert!(library.audio(id).unwrap().is_none());
            assert_eq!(library.list(None, "").unwrap().archived_count, 0);
        }
        assert!(first.exists(temp_id).unwrap());
    }
}
