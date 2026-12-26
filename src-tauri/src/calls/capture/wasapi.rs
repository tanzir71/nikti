//! Windows shared-mode render loopback. COM interfaces and packet memory
//! stay on one dedicated thread. There is no screen or microphone stream.
use super::Action;
use crate::voice::SAMPLE_RATE;
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Media::Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient,
        IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX,
        eConsole, eRender,
    },
    System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    },
};

const STALLED: &str =
    "Windows audio stopped because the recorder fell behind. Save the session and start again.";
const ENDED: &str = "Windows audio stopped. Check your playback device or use the system picker.";
const MAX_FRAMES: usize = SAMPLE_RATE * 4;
type Reply = Result<Vec<i16>, String>;

pub(in crate::calls) struct Loopback {
    commands: Sender<Action>,
    results: Receiver<Reply>,
}

impl Loopback {
    pub(in crate::calls) fn prepare(page: u64) -> Result<Self, String> {
        let (commands, receiver) = mpsc::channel();
        let (sender, results) = mpsc::channel();
        thread::Builder::new()
            .name("playback-capture".into())
            .spawn(move || {
                if let Err(reason) = capture(page, receiver, &sender) {
                    let _ = sender.send(Err(reason));
                }
            })
            .map_err(|e| e.to_string())?;
        results
            .recv_timeout(Duration::from_secs(8))
            .map_err(|_| ENDED)??;
        Ok(Self { commands, results })
    }

    pub(in crate::calls) fn step(&mut self, action: Action) -> Reply {
        if self.commands.send(action).is_err() {
            return self
                .results
                .try_recv()
                .unwrap_or_else(|_| Err(ENDED.into()));
        }
        self.results
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| ENDED)?
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: created only after a successful CoInitializeEx on this thread.
        unsafe { CoUninitialize() }
    }
}

struct Stream {
    client: IAudioClient,
    packets: IAudioCaptureClient,
    started: Option<Instant>,
    // Number of samples already delivered since the most recent Resume.
    delivered: usize,
    pending: Vec<i16>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        if self.started.is_some() {
            // SAFETY: this thread owns the initialized shared stream.
            unsafe {
                let _ = self.client.Stop();
            }
        }
    }
}

fn audio_error(e: windows::core::Error) -> String {
    format!("{ENDED} ({:?})", e.code())
}

impl Stream {
    fn open() -> Result<Self, String> {
        // Ask the shared engine to convert its mix to the recorder's PCM
        // format. If the endpoint refuses, don't silently capture another one.
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: SAMPLE_RATE as u32,
            nAvgBytesPerSec: 2 * SAMPLE_RATE as u32,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: COM is initialized on this thread. The format lives for
        // Initialize and the capture client never leaves this apartment.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(audio_error)?;
            let endpoint = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(audio_error)?;
            let client: IAudioClient = endpoint.Activate(CLSCTX_ALL, None).map_err(audio_error)?;
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK
                        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    2_000_000,
                    0,
                    &format,
                    None,
                )
                .map_err(audio_error)?;
            let packets: IAudioCaptureClient = client.GetService().map_err(audio_error)?;
            Ok(Self {
                client,
                packets,
                started: None,
                delivered: 0,
                pending: Vec::new(),
            })
        }
    }
    fn resume(&mut self) -> Result<(), String> {
        if self.started.is_none() {
            // SAFETY: the stream is initialized and stopped.
            unsafe {
                self.client.Start().map_err(audio_error)?;
            }
            self.started = Some(Instant::now());
            self.delivered = 0;
        }
        Ok(())
    }

    fn collect(&mut self) -> Result<(), String> {
        if self.started.is_none() {
            return Ok(());
        }
        // SAFETY: one GetBuffer/ReleaseBuffer pair per nonempty packet on
        // this thread. Copy PCM before releasing, never dereference silent data.
        unsafe {
            while self.packets.GetNextPacketSize().map_err(audio_error)? != 0 {
                let mut data = std::ptr::null_mut();
                let mut frames = 0;
                let mut flags = 0;
                self.packets
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                    .map_err(audio_error)?;
                if frames == 0 {
                    break;
                }
                let length = self.pending.len() + frames as usize;
                let problem = if length > MAX_FRAMES {
                    Some(STALLED)
                } else if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    self.pending.resize(length, 0);
                    None
                } else if data.is_null() {
                    Some(ENDED)
                } else {
                    let bytes = std::slice::from_raw_parts(data as *const u8, frames as usize * 2);
                    self.pending.extend(
                        bytes
                            .chunks_exact(2)
                            .map(|p| i16::from_le_bytes([p[0], p[1]])),
                    );
                    None
                };
                self.packets.ReleaseBuffer(frames).map_err(audio_error)?;
                if let Some(reason) = problem {
                    return Err(reason.into());
                }
            }
        }
        Ok(())
    }

    fn read(&mut self, pause: bool) -> Reply {
        let Some(since) = self.started else {
            return Ok(Vec::new());
        };
        if pause {
            // SAFETY: Stop preserves unread data. Reset only after draining.
            unsafe {
                self.client.Stop().map_err(audio_error)?;
            }
        }
        self.collect()?;
        // Some drivers return no packets at all while the device is silent.
        // Preserve a continuous time axis, allowing a little packet latency.
        let elapsed = since
            .elapsed()
            .saturating_sub(Duration::from_millis(if pause { 0 } else { 60 }));
        let expected = (elapsed.as_micros() * SAMPLE_RATE as u128 / 1_000_000) as usize;
        let missing = expected.saturating_sub(self.delivered + self.pending.len());
        if self.pending.len() + missing > MAX_FRAMES {
            return Err(STALLED.into());
        }
        if missing > 0 {
            let len = self.pending.len();
            self.pending.resize(len + missing, 0);
            self.pending.rotate_right(missing);
        }
        self.delivered += self.pending.len();
        if pause {
            self.started = None;
            // SAFETY: there is no outstanding packet and the stream has stopped.
            unsafe {
                self.client.Reset().map_err(audio_error)?;
            }
        }
        Ok(std::mem::take(&mut self.pending))
    }
}

fn capture(page: u64, commands: Receiver<Action>, results: &Sender<Reply>) -> Result<(), String> {
    // SAFETY: newly spawned thread. Apartment drops after all COM objects.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(audio_error)?;
    }
    let _apartment = Apartment;
    let mut stream = Stream::open()?;
    if results.send(Ok(Vec::new())).is_err() {
        return Ok(());
    }
    let mut last = Instant::now();
    loop {
        let timeout = if stream.started.is_some() {
            Duration::from_millis(12)
        } else {
            Duration::from_millis(250)
        };
        let command = commands.recv_timeout(timeout);
        if super::page() != page {
            return Ok(());
        }
        if stream.started.is_some() && last.elapsed() > Duration::from_secs(4) {
            return Err(STALLED.into());
        }
        match command {
            Ok(action) => {
                last = Instant::now();
                let block = match action {
                    Action::Resume => {
                        stream.resume()?;
                        Vec::new()
                    }
                    Action::Read => stream.read(false)?,
                    Action::Pause => stream.read(true)?,
                };
                if results.send(Ok(block)).is_err() {
                    return Ok(());
                }
            }
            Err(RecvTimeoutError::Timeout) => stream.collect()?,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}
