//! Speech recognition on this computer with TinyASR.
use crate::{
    auth::Cancel,
    models::{Hub, Pack, Problem, Selection},
    service::{Failure, Transcript},
    transcript,
};
use std::{
    fs,
    ops::Range,
    path::Path,
    sync::{Mutex, PoisonError, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};
use tinyasr::{Files, Models, Transcription, Vad, VadState, Word};

const RATE: usize = tinyasr::SAMPLE_RATE as usize;
/// Samples per decision of the voice detector.
const CHUNK: usize = 512;
/// A model takes about 100 MB of memory, so it is let go after a pause in dictation.
const IDLE: Duration = Duration::from_secs(300);

struct Loaded {
    pack: &'static str,
    models: Models,
    vad: Vad,
    used: Instant,
}
static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);

fn with_models<T>(
    pack: &'static Pack,
    run: impl FnOnce(&Loaded) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let mut slot = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.as_ref().is_none_or(|l| l.pack != pack.id) {
        *slot = None;
        let (asr, vad) = Hub::from_env().read(pack).map_err(Failure::Model)?;
        let damaged = |_| Failure::Model(Problem::Corrupt);
        let mut models = Models::load(Files {
            asr: &asr,
            vad: &vad,
        })
        .map_err(damaged)?;
        models.set_threads(thread::available_parallelism().map_or(1, |n| n.get().min(4)));
        *slot = Some(Loaded {
            pack: pack.id,
            models,
            vad: Vad::from_onnx(&vad).map_err(damaged)?,
            used: Instant::now(),
        });
    }
    let loaded = slot.as_mut().expect("loaded above");
    let result = run(loaded);
    loaded.used = Instant::now();
    result
}
/// Loads a model in the background, so that it is ready when the recording ends.
pub fn prepare(selection: Selection) {
    thread::spawn(move || {
        // A failure is reported when the recording is transcribed.
        let _ = with_models(selection.pack, |_| Ok(()));
    });
}
/// Frees the model after a while without dictation.
pub fn release_idle() {
    if let Ok(mut slot) = LOADED.try_lock()
        && slot.as_ref().is_some_and(|l| l.used.elapsed() > IDLE)
    {
        *slot = None;
    }
}
/// Frees the model now, for a deleted file.
pub fn release(pack: &Pack) {
    if let Ok(mut slot) = LOADED.try_lock()
        && slot.as_ref().is_some_and(|l| l.pack == pack.id)
    {
        *slot = None;
    }
}

pub fn transcribe(
    path: &Path,
    selection: Selection,
    cancel: &Cancel,
) -> Result<Transcript, Failure> {
    let wav = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
    if !wav {
        return Err(Failure::NotWav);
    }
    let bytes = fs::read(path).map_err(|_| Failure::InvalidAudio)?;
    let (samples, rate) = read_wav(&bytes).ok_or(Failure::InvalidAudio)?;
    let audio = tinyasr::lid::resample(&samples, rate, RATE as u32);
    if audio.is_empty() {
        return Err(Failure::InvalidAudio);
    }
    with_models(selection.pack, |loaded| {
        recognize(loaded, &audio, selection.lang, cancel)
    })
}
fn recognize(
    loaded: &Loaded,
    audio: &[f32],
    lang: &str,
    cancel: &Cancel,
) -> Result<Transcript, Failure> {
    let speech = speech(&loaded.vad, audio);
    let mut words = decode(loaded, audio, 0, lang, cancel)?;
    // The recognizer can leave out an unclear sentence without a sign. Decoding the audio
    // that got no words by itself usually brings it back.
    let mut tried: Vec<usize> = Vec::new();
    while !words.is_empty()
        && tried.len() < 12
        && let Some(gap) = gaps(&words, &speech, audio.len())
            .into_iter()
            .find(|g| !tried.contains(&g.start))
    {
        tried.push(gap.start);
        let mut part = audio[gap.clone()].to_vec();
        let mut found = decode(loaded, &part, gap.start, lang, cancel)?;
        if found.is_empty() {
            // A little noise helps with audio that is unnaturally clean.
            add_noise(&mut part);
            found = decode(loaded, &part, gap.start, lang, cancel)?;
        }
        let at = words
            .iter()
            .position(|w| sample(w.start) >= gap.end.min(audio.len()))
            .unwrap_or(words.len());
        words.splice(at..at, found);
    }
    let missed: usize = gaps(&words, &speech, audio.len())
        .into_iter()
        .map(|g| voiced(&speech, g))
        .sum();
    // Coughs, breaths and other short sounds are not missing text.
    let incomplete = missed >= RATE * 8 / 10;
    let mut text = join(&words);
    if lang == "en" {
        // Elsewhere "um" can be a word, as in German and Portuguese.
        text = transcript::clean(&text)
    }
    if !text.trim().is_empty() {
        Ok(Transcript { text, incomplete })
    } else if words.is_empty() && incomplete {
        Err(Failure::Unrecognized)
    } else {
        Err(Failure::NoSpeech)
    }
}
fn decode(
    loaded: &Loaded,
    audio: &[f32],
    offset: usize,
    lang: &str,
    cancel: &Cancel,
) -> Result<Vec<Word>, Failure> {
    let mut session = Transcription::new(&loaded.models, lang, tinyasr::DEFAULT_BEAM)
        .map_err(|_| Failure::NoModel)?;
    session.push(audio);
    session.finish();
    let shift = offset as f32 / RATE as f32;
    let mut words = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::Cancelled);
        }
        let Some(piece) = session.next() else {
            return Ok(words);
        };
        words.extend(piece.into_iter().map(|mut w| {
            w.start += shift;
            w.end += shift;
            w
        }));
    }
}
fn add_noise(audio: &mut [f32]) {
    let mut seed = 1u32;
    for v in audio {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        *v += (seed as f32 / u32::MAX as f32 - 0.5) * 0.02
    }
}
fn sample(seconds: f32) -> usize {
    (seconds.max(0.) * RATE as f32) as usize
}
/// Which chunks hold speech: by the voice detector, or as loud as the speech it did find.
fn speech(vad: &Vad, audio: &[f32]) -> Vec<bool> {
    let mut state = VadState::new();
    let mut on = false;
    let chunks = audio.as_chunks::<CHUNK>().0;
    let voice: Vec<bool> = chunks
        .iter()
        .map(|chunk| {
            let p = vad.chunk(&mut state, chunk);
            on = p > 0.5 || (on && p > 0.35);
            on
        })
        .collect();
    let level: Vec<f32> = chunks
        .iter()
        .map(|c| (c.iter().map(|v| v * v).sum::<f32>() / CHUNK as f32).sqrt())
        .collect();
    loud_as_speech(voice, &level)
}
/// The detector can miss a flat or unclear voice that is still as loud as the rest.
fn loud_as_speech(mut voice: Vec<bool>, level: &[f32]) -> Vec<bool> {
    let share = |mut v: Vec<f32>, part: usize| {
        v.sort_by(f32::total_cmp);
        v.get(v.len() * part / 100).copied()
    };
    let spoken = level.iter().zip(&voice).filter(|(_, on)| **on);
    let Some(usual) = share(spoken.map(|(l, _)| *l).collect(), 50) else {
        return voice;
    };
    // With a loud background, loudness says nothing about speech.
    if share(level.to_vec(), 10).is_some_and(|quiet| quiet < usual * 0.2) {
        for (on, l) in voice.iter_mut().zip(level) {
            *on |= *l > usual * 0.4
        }
    }
    voice
}
/// Samples of speech in a range.
fn voiced(speech: &[bool], range: Range<usize>) -> usize {
    let chunks = range.start.div_ceil(CHUNK)..(range.end / CHUNK).min(speech.len());
    speech
        .get(chunks)
        .map_or(0, |s| s.iter().filter(|v| **v).count())
        * CHUNK
}
/// Stretches with speech but no words: after the last word, and long ones before or between words.
fn gaps(words: &[Word], speech: &[bool], len: usize) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    for w in words {
        let to = sample(w.start).min(len);
        if to > from && voiced(speech, from..to) >= RATE * 12 / 10 {
            found.push(from..to);
        }
        from = from.max(sample(w.end).min(len));
    }
    if voiced(speech, from..len) >= RATE * 35 / 100 {
        found.push(from..len);
    }
    found
}
fn join(words: &[Word]) -> String {
    let mut text = String::new();
    for w in words {
        if !w.join && !text.is_empty() {
            text.push(' ')
        }
        text += &w.text
    }
    text
}
/// Mono samples and the sample rate of an uncompressed WAV file.
fn read_wav(b: &[u8]) -> Option<(Vec<f32>, u32)> {
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let short = |at: usize| Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let (mut at, mut format) = (12, None);
    loop {
        let (id, size) = (b.get(at..at + 4)?, long(at + 4)? as usize);
        at += 8;
        if id == b"fmt " {
            let mut kind = short(at)?;
            if kind == 0xfffe {
                // The extensible form names the real one at the start of a GUID.
                kind = short(at + 24)?
            }
            format = Some((
                kind,
                short(at + 2)? as usize,
                long(at + 4)?,
                short(at + 14)?,
            ));
        } else if id == b"data" {
            let (kind, channels, rate, bits) = format?;
            // A recorder that stopped early can leave the size at zero or too large.
            let end = if size == 0 {
                b.len()
            } else {
                b.len().min(at.saturating_add(size))
            };
            let data = &b[at..end];
            let samples: Vec<f32> = match (kind, bits) {
                (1, 16) => data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| i16::from_le_bytes(*c) as f32 / 32768.)
                    .collect(),
                (1, 24) => data
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|c| i32::from_le_bytes([0, c[0], c[1], c[2]]) as f32 / 2147483648.)
                    .collect(),
                (3, 32) => data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| f32::from_le_bytes(*c))
                    .map(|v| if v.is_finite() { v.clamp(-1., 1.) } else { 0. })
                    .collect(),
                _ => return None,
            };
            return match channels {
                0 => None,
                1 => Some((samples, rate)),
                n => Some((
                    samples
                        .chunks_exact(n)
                        .map(|frame| frame.iter().sum::<f32>() / n as f32)
                        .collect(),
                    rate,
                )),
            };
        }
        // Chunks are padded to an even size.
        at = at.checked_add(size)?.checked_add(size % 2)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(kind: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVEFLLR\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
        for v in [kind, channels] {
            b.extend(v.to_le_bytes())
        }
        b.extend(rate.to_le_bytes());
        b.extend([0; 6]);
        b.extend(bits.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }
    #[test]
    fn wav_formats() {
        let pcm: Vec<u8> = [16384i16, -16384, 0, 32767]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let (mono, rate) = read_wav(&wav(1, 1, 24000, 16, &pcm)).unwrap();
        assert_eq!((mono.len(), rate, mono[0], mono[1]), (4, 24000, 0.5, -0.5));
        assert_eq!(read_wav(&wav(1, 2, 8000, 16, &pcm)).unwrap().0[0], 0.);
        let float: Vec<u8> = [0.25f32, f32::NAN]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        assert_eq!(
            read_wav(&wav(3, 1, 48000, 32, &float)).unwrap().0,
            [0.25, 0.]
        );
        assert_eq!(
            read_wav(&wav(1, 1, 8000, 24, &[0, 0, 64])).unwrap().0,
            [0.5]
        );
        assert!(read_wav(&wav(6, 1, 8000, 8, &pcm)).is_none());
        assert!(read_wav(&wav(1, 0, 8000, 16, &pcm)).is_none());
        let whole = wav(1, 1, 24000, 16, &pcm);
        for n in 0..whole.len() - pcm.len() - 1 {
            assert!(read_wav(&whole[..n]).is_none(), "{n}");
        }
    }

    fn word(text: &str, start: f32, end: f32, join: bool) -> Word {
        Word {
            text: text.into(),
            start,
            end,
            join,
        }
    }
    #[test]
    fn finds_speech_without_words() {
        // Ten seconds of speech with a silent sixth second.
        let speech: Vec<bool> = (0..10 * RATE / CHUNK)
            .map(|i| !(5 * RATE..6 * RATE).contains(&(i * CHUNK)))
            .collect();
        let len = 10 * RATE;
        let spoken = |a, b| vec![word("a", 0., a, false), word("b", b, 10., false)];
        assert!(gaps(&spoken(4., 5.), &speech, len).is_empty());
        assert!(gaps(&spoken(5., 6.5), &speech, len).is_empty());
        let middle = gaps(&spoken(2., 5.), &speech, len);
        assert!(middle.len() == 1 && middle[0] == (2 * RATE..5 * RATE));
        let tail = gaps(&[word("a", 0., 9., false)], &speech, len);
        assert!(tail.len() == 1 && tail[0] == (9 * RATE..len));
        assert_eq!(gaps(&[], &speech, len).len(), 1);
        assert!(gaps(&[], &vec![false; speech.len()], len).is_empty());
    }
    #[test]
    fn loud_sound_counts_as_speech_only_in_a_quiet_place() {
        let voice = vec![true, true, false, false, false];
        let quiet = loud_as_speech(voice.clone(), &[0.2, 0.2, 0.15, 0.01, 0.01]);
        assert_eq!(quiet, [true, true, true, false, false]);
        let noisy = loud_as_speech(voice.clone(), &[0.2, 0.2, 0.15, 0.1, 0.1]);
        assert_eq!(noisy, voice);
        assert_eq!(loud_as_speech(vec![false; 2], &[0.5, 0.]), [false; 2]);
    }
    #[test]
    fn joins_words_and_syllables() {
        let words = [("你", false), ("好", true), ("ok", false)].map(|(t, j)| word(t, 0., 0., j));
        assert_eq!(join(&words), "你好 ok");
    }
}
