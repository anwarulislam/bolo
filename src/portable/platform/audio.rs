use cpal::{
    Sample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use hound::{WavSpec, WavWriter};
use std::{
    fs::File,
    io::BufWriter,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

const RATE: u32 = 24_000;
const LIMIT: u32 = 300 * RATE;

pub struct AudioFile {
    pub path: PathBuf,
    _dir: Option<tempfile::TempDir>,
}
impl AudioFile {
    pub fn supplied(path: PathBuf) -> Self {
        Self { path, _dir: None }
    }
}
struct Capture {
    writer: Mutex<Option<WavWriter<BufWriter<File>>>>,
    samples: AtomicU32,
    level: AtomicU32,
    active: AtomicBool,
}
pub struct Recording {
    stream: Stream,
    state: Arc<Capture>,
    file: AudioFile,
}
impl Recording {
    pub fn start() -> Result<Self, String> {
        let mut temp = tempfile::Builder::new();
        temp.prefix("Bolo-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            temp.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let dir = temp.tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("dictation.wav");
        let writer = WavWriter::create(
            &path,
            WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .map_err(|e| e.to_string())?;
        let state = Arc::new(Capture {
            writer: Mutex::new(Some(writer)),
            samples: 0.into(),
            level: 0.into(),
            active: true.into(),
        });
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("No input device. Check your microphone settings.")?;
        let supported = device.default_input_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        macro_rules! stream {
            ($t:ty) => {
                build::<$t>(&device, &config, state.clone())
            };
        }
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream!(f32),
            SampleFormat::F64 => stream!(f64),
            SampleFormat::I8 => stream!(i8),
            SampleFormat::U8 => stream!(u8),
            SampleFormat::I16 => stream!(i16),
            SampleFormat::U16 => stream!(u16),
            SampleFormat::I32 => stream!(i32),
            SampleFormat::U32 => stream!(u32),
            SampleFormat::I64 => stream!(i64),
            SampleFormat::U64 => stream!(u64),
            _ => return Err("The microphone uses an unsupported sample format.".into()),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            stream,
            state,
            file: AudioFile {
                path,
                _dir: Some(dir),
            },
        })
    }
    pub fn meter(&self) -> (f64, f32, bool) {
        (
            self.state.samples.load(Ordering::Relaxed) as f64 / RATE as f64,
            f32::from_bits(self.state.level.load(Ordering::Relaxed)),
            self.state.active.load(Ordering::Relaxed),
        )
    }
    pub fn stop(self) -> AudioFile {
        drop(self.stream);
        if let Some(writer) = self.state.writer.lock().unwrap().take()
            && let Err(e) = writer.finalize()
        {
            eprintln!("Could not finish writing the recording: {e}");
        }
        self.file
    }
}
fn build<T: SizedSample + Sample>(
    device: &cpal::Device,
    config: &StreamConfig,
    state: Arc<Capture>,
) -> Result<Stream, cpal::BuildStreamError>
where
    f32: cpal::FromSample<T>,
{
    let channels = config.channels as usize;
    let input_rate = config.sample_rate.0;
    let failure = state.clone();
    let mut phase = 0;
    let mut total = 0;
    let mut sum = 0.;
    let mut count = 0u32;
    device.build_input_stream(
        config,
        move |data: &[T], _| {
            let mut lock = state.writer.lock().unwrap();
            let Some(writer) = lock.as_mut() else { return };
            let mut peak = 0.0_f32;
            for frame in data.chunks_exact(channels) {
                if total >= LIMIT {
                    state.active.store(false, Ordering::Relaxed);
                    break;
                }
                let mono =
                    frame.iter().map(|v| v.to_sample::<f32>()).sum::<f32>() / channels as f32;
                sum += mono;
                count += 1;
                phase += RATE;
                if phase >= input_rate {
                    let sample = (sum / count as f32).clamp(-1., 1.);
                    peak = peak.max(sample.abs());
                    while phase >= input_rate && total < LIMIT {
                        if writer
                            .write_sample((sample * i16::MAX as f32) as i16)
                            .is_err()
                        {
                            state.active.store(false, Ordering::Relaxed);
                            return;
                        }
                        phase -= input_rate;
                        total += 1;
                    }
                    sum = 0.;
                    count = 0;
                }
            }
            state.samples.store(total, Ordering::Relaxed);
            state.level.store(
                ((20. * peak.max(0.001).log10() + 50.) / 50.)
                    .clamp(0., 1.)
                    .to_bits(),
                Ordering::Relaxed,
            );
        },
        move |_| failure.active.store(false, Ordering::Relaxed),
        None,
    )
}
