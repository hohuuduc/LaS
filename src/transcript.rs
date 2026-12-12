use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Word {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Utterance {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub words: Vec<Word>,
}
#[derive(Debug, Clone, Serialize)]
pub struct SpeakerInterval {
    pub start_ms: u64,
    pub end_ms: u64,
    pub speaker: u8,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub speaker_id: Option<String>,
    pub text: String,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FinalTranscript {
    pub language: String,
    pub duration_ms: u64,
    pub segments: Vec<Segment>,
    pub formatted_text: String,
}

fn speaker_for(word: &Word, intervals: &[SpeakerInterval], duration: u64) -> Option<u8> {
    let start = word.start_ms.min(duration);
    let end = word.end_ms.min(duration).max(start);
    let mut scores = [0u64; 8];
    for speaker in 1..=8u8 {
        let mut spans: Vec<(u64, u64)> = intervals
            .iter()
            .filter(|i| i.speaker == speaker)
            .filter_map(|i| {
                let a = i.start_ms.min(duration);
                let b = i.end_ms.min(duration);
                if end == start {
                    if a <= start && start < b {
                        Some((start, start))
                    } else {
                        None
                    }
                } else {
                    let lo = a.max(start);
                    let hi = b.min(end);
                    if hi > lo { Some((lo, hi)) } else { None }
                }
            })
            .collect();
        if end == start {
            scores[(speaker - 1) as usize] = u64::from(!spans.is_empty());
            continue;
        }
        spans.sort_unstable();
        let mut merged: Option<(u64, u64)> = None;
        for (a, b) in spans {
            match merged {
                Some((lo, hi)) if a <= hi => merged = Some((lo, hi.max(b))),
                Some((lo, hi)) => {
                    scores[(speaker - 1) as usize] += hi - lo;
                    merged = Some((a, b));
                }
                None => merged = Some((a, b)),
            }
        }
        if let Some((a, b)) = merged {
            scores[(speaker - 1) as usize] += b - a;
        }
    }
    let max = *scores.iter().max().unwrap();
    if max == 0 || scores.iter().filter(|&&n| n == max).count() != 1 {
        None
    } else {
        Some(scores.iter().position(|&n| n == max).unwrap() as u8 + 1)
    }
}
fn id(speaker: Option<u8>) -> Option<String> {
    speaker.map(|n| format!("SPEAKER_{n:02}"))
}
fn time(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}
fn append_word(target: &mut String, text: &str) {
    if !target.is_empty()
        && !text.is_empty()
        && !target.ends_with(char::is_whitespace)
        && !text.starts_with(char::is_whitespace)
        && !text.starts_with(|c: char| {
            matches!(
                c,
                '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '}' | '\'' | '’'
            )
        })
        && !target.ends_with(['(', '[', '{'])
    {
        target.push(' ');
    }
    target.push_str(text);
}

fn spoken_token(text: &str) -> &str {
    text.trim_matches(|c: char| {
        c.is_whitespace() || c.is_ascii_punctuation() || "…“”‘’–—".contains(c)
    })
}

fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn finish_sentence(text: &mut String) {
    if text.ends_with(char::is_alphanumeric) {
        text.push('.');
    }
}

pub fn format_result(
    language: String,
    duration_ms: u64,
    utterances: &[Utterance],
    intervals: &[SpeakerInterval],
) -> FinalTranscript {
    let mut segments: Vec<Segment> = Vec::new();
    for utterance in utterances {
        if utterance.words.is_empty() {
            let start = utterance.start_ms.min(duration_ms);
            let mut text = normalize(&utterance.text);
            finish_sentence(&mut text);
            segments.push(Segment {
                start_ms: start,
                end_ms: utterance.end_ms.min(duration_ms).max(start),
                speaker_id: None,
                text,
            });
            continue;
        }
        let first_segment = segments.len();
        let raw_tokens: Vec<_> = utterance.text.split_whitespace().collect();
        let use_raw_tokens = raw_tokens.len() == utterance.words.len()
            && raw_tokens.iter().zip(&utterance.words).all(|(raw, word)| {
                let spoken = spoken_token(&word.text);
                !spoken.is_empty() && spoken.to_lowercase() == spoken_token(raw).to_lowercase()
            });
        let mut current: Option<Segment> = None;
        for (index, word) in utterance.words.iter().enumerate() {
            let text = if use_raw_tokens {
                raw_tokens[index].to_owned()
            } else {
                normalize(&word.text)
            };
            let speaker_id = id(speaker_for(word, intervals, duration_ms));
            let start = word.start_ms.min(duration_ms);
            let end = word.end_ms.min(duration_ms).max(start);
            if let Some(ref mut segment) = current
                && segment.speaker_id == speaker_id
            {
                segment.start_ms = segment.start_ms.min(start);
                segment.end_ms = segment.end_ms.max(end);
                append_word(&mut segment.text, &text);
                continue;
            }
            if let Some(segment) = current.take() {
                segments.push(segment);
            }
            current = Some(Segment {
                start_ms: start,
                end_ms: end,
                speaker_id,
                text,
            });
        }
        if let Some(mut segment) = current {
            if segments.len() == first_segment {
                segment.text = normalize(&utterance.text);
            }
            finish_sentence(&mut segment.text);
            segments.push(segment);
        }
    }
    let formatted_text = segments
        .iter()
        .map(|s| {
            let speaker = s
                .speaker_id
                .as_deref()
                .and_then(|s| s.strip_prefix("SPEAKER_"))
                .unwrap_or("?");
            format!(
                "[{}–{}] Speaker {}: {}",
                time(s.start_ms),
                time(s.end_ms),
                speaker,
                s.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    FinalTranscript {
        language,
        duration_ms,
        segments,
        formatted_text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(a: u64, b: u64, t: &str) -> Word {
        Word {
            start_ms: a,
            end_ms: b,
            text: t.into(),
        }
    }
    fn i(a: u64, b: u64, s: u8) -> SpeakerInterval {
        SpeakerInterval {
            start_ms: a,
            end_ms: b,
            speaker: s,
        }
    }
    #[test]
    fn overlap_union_and_ties() {
        let spans = [i(0, 60, 1), i(0, 60, 1), i(0, 70, 2)];
        assert_eq!(speaker_for(&w(0, 100, "x"), &spans, 100), Some(2));
        assert_eq!(speaker_for(&w(0, 60, "x"), &spans, 100), None);
        assert_eq!(speaker_for(&w(80, 90, "x"), &spans, 100), None);
    }
    #[test]
    fn instant_and_sequence() {
        let spans = [i(0, 10, 1), i(10, 20, 2), i(20, 30, 1)];
        assert_eq!(speaker_for(&w(10, 10, "x"), &spans, 30), Some(2));
        let u = Utterance {
            start_ms: 0,
            end_ms: 30,
            text: "Hi, there!".into(),
            words: vec![
                w(0, 5, "Hi"),
                w(5, 8, ","),
                w(10, 15, "there"),
                w(20, 25, "!"),
            ],
        };
        let out = format_result("en".into(), 30, &[u], &spans);
        assert_eq!(
            out.segments
                .iter()
                .map(|s| s.speaker_id.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("SPEAKER_01"), Some("SPEAKER_02"), Some("SPEAKER_01")]
        );
        assert_eq!(out.segments[0].text, "Hi,");
        assert_eq!(out.segments[2].text, "!");
    }
    #[test]
    fn fallback_and_clamp() {
        let u = Utterance {
            start_ms: 40,
            end_ms: 100,
            text: "Exact punctuation!".into(),
            words: vec![],
        };
        let out = format_result("en".into(), 50, &[u], &[]);
        assert_eq!(out.segments[0].text, "Exact punctuation!");
        assert_eq!(
            out.formatted_text,
            "[00:00:00.040–00:00:00.050] Speaker ?: Exact punctuation!"
        );
    }

    #[test]
    fn retains_asr_punctuation_and_case_across_speakers() {
        let utterance = Utterance {
            start_ms: 0,
            end_ms: 600,
            text: "Chào  bạn!   Cảm  ơn".into(),
            words: vec![
                w(0, 100, "chào"),
                w(100, 200, "bạn"),
                w(400, 500, "cảm"),
                w(500, 600, "ơn"),
            ],
        };
        let out = format_result(
            "vi-VN".into(),
            600,
            &[utterance],
            &[i(0, 200, 1), i(400, 600, 2)],
        );
        assert_eq!(out.segments[0].text, "Chào bạn!");
        assert_eq!(out.segments[1].text, "Cảm ơn.");
    }
}
