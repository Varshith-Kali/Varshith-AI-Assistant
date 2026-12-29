pub use crate::platform::audio_common::{TARGET_SAMPLE_RATE, normalize_pcm_to_16khz_mono};
use crate::platform::traits::{AudioCapture, AudioChunk, AudioSourceKind};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{info, warn};
use wasapi::{
    Device, DeviceEnumerator, DeviceEventCallbacks, Direction, Role, SampleType, StreamMode,
    WaveFormat, deinitialize, initialize_mta,
};

const RETRY_INTERVAL: Duration = Duration::from_millis(250);
const RECOVERY_WINDOW: Duration = Duration::from_secs(10);
const ENDPOINT_CHECK_INTERVAL: Duration = Duration::from_secs(1);

struct RunningWorkers {
    stop: Arc<AtomicBool>,
    handles: Vec<JoinHandle<()>>,
}

/// Real Win32 WASAPI dual-channel capture (`You` microphone + `Interviewer` system loopback).
pub struct WindowsAudioCapture {
    tx: UnboundedSender<AudioChunk>,
    err_tx: Option<UnboundedSender<(AudioSourceKind, String)>>,
    workers: Mutex<Option<RunningWorkers>>,
    use_communications_output: bool,
}

impl WindowsAudioCapture {
    pub fn new(tx: UnboundedSender<AudioChunk>) -> Self {
        Self {
            tx,
            err_tx: None,
            use_communications_output: false,
            workers: Mutex::new(None),
        }
    }

    pub fn with_error_channel(
        tx: UnboundedSender<AudioChunk>,
        err_tx: UnboundedSender<(AudioSourceKind, String)>,
        use_communications_output: bool,
    ) -> Self {
        Self {
            tx,
            err_tx: Some(err_tx),
            use_communications_output,
            workers: Mutex::new(None),
        }
    }

    fn spawn_stream(
        source: AudioSourceKind,
        role: Role,
        stop: Arc<AtomicBool>,
        tx: UnboundedSender<AudioChunk>,
        err_tx: Option<UnboundedSender<(AudioSourceKind, String)>>,
    ) -> JoinHandle<()> {
        thread::spawn(move || {
            let result = match initialize_mta().ok() {
                Ok(()) => {
                    let result = follow_default_endpoint(source, role, &stop, &tx);
                    deinitialize();
                    result
                }
                Err(err) => Err(format!("could not initialize Windows audio: {err}")),
            };
            if let Err(err) = result
                && !stop.load(Ordering::Acquire)
            {
                warn!(?source, error = %err, "WASAPI audio stream stopped");
                if let Some(ref etx) = err_tx {
                    let _ = etx.send((source, err));
                }
            }
        })
    }
}

fn wave_format_is_float(fmt: &WaveFormat) -> bool {
    matches!(fmt.get_subformat(), Ok(SampleType::Float))
}

fn follow_default_endpoint(
    source: AudioSourceKind,
    role: Role,
    stop: &AtomicBool,
    tx: &UnboundedSender<AudioChunk>,
) -> Result<(), String> {
    let enumerator = DeviceEnumerator::new().map_err(|e| e.to_string())?;
    let device_dir = match source {
        AudioSourceKind::Microphone => Direction::Capture,
        AudioSourceKind::Loopback => Direction::Render,
    };
    let route_changed = Arc::new(AtomicBool::new(false));
    let mut callbacks = DeviceEventCallbacks::new();
    let changed = Arc::clone(&route_changed);
    callbacks.set_default_device_callback(move |direction, changed_role, _| {
        if direction == device_dir && changed_role == role {
            changed.store(true, Ordering::Release);
        }
    });
    // Keep the registration for the lifetime of this worker. Periodic checks also
    // cover an unavailable callback or a change while opening the stream.
    let _registration = enumerator
        .register_notification_callback(callbacks)
        .inspect_err(|err| warn!(?source, error = %err, "using periodic audio endpoint checks"))
        .ok();

    supervise_capture(stop, RECOVERY_WINDOW, |stream_started| {
        let device = enumerator
            .get_default_device_for_role(device_dir, role)
            .map_err(|e| format!("no default {device_dir} audio endpoint: {e}"))?;
        let endpoint_id = device.get_id().map_err(|e| e.to_string())?;
        let mut last_check = Instant::now();
        let default_changed = || {
            let notified = route_changed.swap(false, Ordering::AcqRel);
            if !notified && last_check.elapsed() < ENDPOINT_CHECK_INTERVAL {
                return false;
            }
            last_check = Instant::now();
            enumerator
                .get_default_device_for_role(device_dir, role)
                .and_then(|device| device.get_id())
                .as_deref()
                .ok()
                != Some(endpoint_id.as_str())
        };
        capture_endpoint(source, stop, tx, &device, default_changed, stream_started)
    })
}

/// Each source reconnects independently so changing output leaves microphone capture alone.
fn supervise_capture(
    stop: &AtomicBool,
    recovery_window: Duration,
    mut capture: impl FnMut(&mut Option<Instant>) -> Result<(), String>,
) -> Result<(), String> {
    let mut first_failure = None;
    let mut reported_outage = false;
    while !stop.load(Ordering::Acquire) {
        let mut stream_started = None;
        let result = capture(&mut stream_started);
        match result {
            // A clean exit is either an endpoint change or the user stopping.
            Ok(()) => {
                first_failure = None;
                reported_outage = false;
            }
            Err(err) => {
                let now = Instant::now();
                if stream_started.is_some_and(|time| time.elapsed() >= ENDPOINT_CHECK_INTERVAL) {
                    first_failure = None;
                    reported_outage = false;
                }
                let since = *first_failure.get_or_insert(now);
                if now.duration_since(since) >= recovery_window {
                    if !reported_outage {
                        warn!(error = %err, "WASAPI endpoint unavailable; continuing to reconnect");
                        reported_outage = true;
                    }
                }
                thread::sleep(if reported_outage {
                    ENDPOINT_CHECK_INTERVAL
                } else {
                    RETRY_INTERVAL
                });
            }
        }
    }
    Ok(())
}

fn capture_endpoint(
    source: AudioSourceKind,
    stop: &AtomicBool,
    tx: &UnboundedSender<AudioChunk>,
    device: &Device,
    mut default_changed: impl FnMut() -> bool,
    stream_started: &mut Option<Instant>,
) -> Result<(), String> {
    let mut audio_client = device.get_iaudioclient().map_err(|e| e.to_string())?;
    let (def_period, _min_period) = audio_client
        .get_device_period()
        .map_err(|e| e.to_string())?;

    let desired_16k = WaveFormat::new(32, 32, SampleType::Float, TARGET_SAMPLE_RATE, 1, None);
    let mix_fmt = audio_client.get_mixformat().map_err(|e| e.to_string())?;

    let (active_channels, active_bits, active_is_float, active_rate) = if audio_client
        .initialize_client(
            &desired_16k,
            Direction::Capture,
            StreamMode::EventsShared {
                autoconvert: true,
                buffer_duration_hns: def_period.max(200_000),
            },
            None,
        )
        .is_ok()
    {
        (1usize, 32usize, true, TARGET_SAMPLE_RATE)
    } else {
        // Fallback to native endpoint format and linear resample in Rust.
        audio_client = device.get_iaudioclient().map_err(|e| e.to_string())?;
        audio_client
            .initialize_client(
                &mix_fmt,
                Direction::Capture,
                StreamMode::EventsShared {
                    autoconvert: false,
                    buffer_duration_hns: def_period.max(200_000),
                },
                None,
            )
            .map_err(|e| format!("WASAPI fallback init failed: {e}"))?;
        let is_float = wave_format_is_float(&mix_fmt);
        (
            mix_fmt.get_nchannels() as usize,
            mix_fmt.get_bitspersample() as usize,
            is_float,
            mix_fmt.get_samplespersec() as usize,
        )
    };

    let event_handle = audio_client
        .set_get_eventhandle()
        .map_err(|e| e.to_string())?;
    let capture_client = audio_client
        .get_audiocaptureclient()
        .map_err(|e| e.to_string())?;
    audio_client.start_stream().map_err(|e| e.to_string())?;
    *stream_started = Some(Instant::now());
    info!(
        ?source,
        rate = active_rate,
        channels = active_channels,
        "WASAPI stream started"
    );

    let mut queue = VecDeque::<u8>::with_capacity(16_384);
    while !stop.load(Ordering::Acquire) {
        // A timeout is normal (loopback sends no events while nothing plays), but a lost device
        // also sends none, so check the stream after every wake-up, timeout or not.
        let _ = event_handle.wait_for_event(250);
        if let Err(err) = read_waiting_packets(
            || {
                capture_client
                    .get_next_packet_size()
                    .map(|frames| frames.unwrap_or(0))
                    .map_err(|e| e.to_string())
            },
            || {
                capture_client
                    .read_from_device_to_deque(&mut queue)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            },
        ) {
            let _ = audio_client.stop_stream();
            return Err(format!("audio device stopped ({err})"));
        }
        if !queue.is_empty() {
            let raw: Vec<u8> = queue.drain(..).collect();
            let samples = normalize_pcm_to_16khz_mono(
                &raw,
                active_channels,
                active_bits,
                active_is_float,
                active_rate,
            );
            if !samples.is_empty() {
                let _ = tx.send(AudioChunk {
                    source,
                    sample_rate: TARGET_SAMPLE_RATE as u32,
                    samples,
                });
            }
        }
        if default_changed() {
            info!(
                ?source,
                "Windows default audio endpoint changed; reopening capture"
            );
            break;
        }
    }

    let _ = audio_client.stop_stream();
    Ok(())
}

/// Read every queued packet. Propagate errors such as device invalidation so the worker
/// can reopen capture on the current Windows default endpoint.
fn read_waiting_packets(
    mut next_packet_frames: impl FnMut() -> Result<u32, String>,
    mut read_packet: impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    while next_packet_frames()? > 0 {
        read_packet()?;
    }
    Ok(())
}

impl AudioCapture for WindowsAudioCapture {
    fn start(&self, enable_mic: bool, enable_loopback: bool) -> Result<(), String> {
        self.stop()?;
        if !enable_mic && !enable_loopback {
            return Ok(());
        }

        let stop = Arc::new(AtomicBool::new(false));
        let mut handles = Vec::new();
        if enable_mic {
            handles.push(Self::spawn_stream(
                AudioSourceKind::Microphone,
                Role::Console,
                Arc::clone(&stop),
                self.tx.clone(),
                self.err_tx.clone(),
            ));
        }
        if enable_loopback {
            handles.push(Self::spawn_stream(
                AudioSourceKind::Loopback,
                if self.use_communications_output {
                    Role::Communications
                } else {
                    Role::Console
                },
                Arc::clone(&stop),
                self.tx.clone(),
                self.err_tx.clone(),
            ));
        }

        let mut guard = self
            .workers
            .lock()
            .map_err(|_| "audio workers lock poisoned".to_string())?;
        *guard = Some(RunningWorkers { stop, handles });
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        let taken = self
            .workers
            .lock()
            .map_err(|_| "audio workers lock poisoned".to_string())?
            .take();
        if let Some(workers) = taken {
            workers.stop.store(true, Ordering::SeqCst);
            for handle in workers.handles {
                let _ = handle.join();
            }
        }
        Ok(())
    }
}

impl Drop for WindowsAudioCapture {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_change_reopens_and_retries_a_temporarily_unavailable_endpoint() {
        let stop = AtomicBool::new(false);
        let mut attempts = 0;
        supervise_capture(&stop, Duration::from_secs(2), |_| {
            attempts += 1;
            match attempts {
                1 => Ok(()), // The previous endpoint is still valid, but the default changed.
                2 => Err("Bluetooth endpoint is still opening".into()),
                3 => {
                    stop.store(true, Ordering::Release);
                    Ok(())
                }
                _ => panic!("capture reopened after Stop"),
            }
        })
        .expect("the new endpoint should resume capture in the same listener");
        assert_eq!(attempts, 3);
    }

    #[test]
    fn initial_endpoint_can_arrive_after_the_recovery_window() {
        let stop = AtomicBool::new(false);
        let mut attempts = 0;
        supervise_capture(&stop, Duration::ZERO, |started| {
            attempts += 1;
            if attempts == 1 {
                return Err("no output device".into());
            }
            *started = Some(Instant::now());
            stop.store(true, Ordering::Release);
            Ok(())
        })
        .expect("capture must keep waiting for the first endpoint");
        assert_eq!(attempts, 2);
    }

    #[test]
    fn an_established_listener_recovers_after_its_initial_retry_window() {
        let stop = AtomicBool::new(false);
        let mut attempts = 0;
        supervise_capture(&stop, Duration::ZERO, |started| {
            attempts += 1;
            match attempts {
                1 => {
                    *started = Some(Instant::now());
                    Err("device disconnected".into())
                }
                2 => Err("no default device yet".into()),
                3 => {
                    *started = Some(Instant::now());
                    stop.store(true, Ordering::Release);
                    Ok(())
                }
                _ => panic!("capture restarted after Stop"),
            }
        })
        .expect("capture should resume without toggling the listener");
        assert_eq!(attempts, 3);
    }

    #[test]
    fn a_lost_device_ends_the_stream_with_an_error() {
        let invalidated = "AUDCLNT_E_DEVICE_INVALIDATED (0x88890004)".to_string();

        // Packet size fails after the device is unplugged.
        let err = read_waiting_packets(|| Err(invalidated.clone()), || Ok(()))
            .expect_err("a packet size error must stop the stream");
        assert!(err.contains("DEVICE_INVALIDATED"));

        // A read that fails part way also stops it.
        let mut waiting = vec![0u32, 160, 160];
        let mut reads = 0;
        let err = read_waiting_packets(
            || Ok(waiting.pop().unwrap_or(0)),
            || {
                reads += 1;
                if reads == 2 {
                    Err(invalidated.clone())
                } else {
                    Ok(())
                }
            },
        )
        .expect_err("a read error must stop the stream");
        assert!(err.contains("DEVICE_INVALIDATED"));
    }

    #[test]
    fn waiting_packets_are_all_read() {
        let mut waiting = vec![0u32, 160, 160, 160];
        let mut reads = 0;
        read_waiting_packets(
            || Ok(waiting.pop().unwrap_or(0)),
            || {
                reads += 1;
                Ok(())
            },
        )
        .expect("healthy stream");
        assert_eq!(reads, 3);
    }

    #[test]
    fn fallback_format_distinguishes_32bit_float_from_32bit_int_pcm() {
        let float_32 = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
        let int_32 = WaveFormat::new(32, 32, SampleType::Int, 48_000, 2, None);
        let int_24_in_32 = WaveFormat::new(32, 24, SampleType::Int, 48_000, 2, None);
        let int_16 = WaveFormat::new(16, 16, SampleType::Int, 48_000, 2, None);

        assert!(wave_format_is_float(&float_32));
        assert!(!wave_format_is_float(&int_32));
        assert!(!wave_format_is_float(&int_24_in_32));
        assert!(!wave_format_is_float(&int_16));
    }
}
