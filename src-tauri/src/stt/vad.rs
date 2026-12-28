use crate::platform::traits::AudioSourceKind;
use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;
use whisper_rs::{WhisperVadContext, WhisperVadContextParams};

pub const SILERO_VAD_MODEL_URL: &str =
    "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v5.1.2.bin";

const HALLUCINATION_PHRASES: &[&str] = &[
    "thank you.",
    "thank you",
    "thanks for watching.",
    "thanks for watching",
    "thank you for watching.",
    "thank you for watching",
    "please subscribe",
    "please subscribe.",
    "bye.",
    "bye",
    "you",
    ".",
    "...",
    "subtitles by the amara.org community",
    "[blank_audio]",
    "(music)",
];

#[derive(Debug, Clone, PartialEq)]
pub enum TurnAction {
    None,
    EmitPartial {
        source: AudioSourceKind,
        samples: Vec<f32>,
    },
    FinalizeTurn {
        source: AudioSourceKind,
        samples: Vec<f32>,
    },
}

/// Pluggable speech-probability scorer (Silero VAD ONNX v5 in runtime, adaptive RMS fallback).
pub trait VadScorer: Send + Sync {
    fn speech_probability(&mut self, frame_16khz: &[f32]) -> f32;
    fn reset(&mut self);
}

/// Lightweight adaptive noise-floor RMS scorer used when ONNX Silero weights are not present yet.
pub struct AdaptiveRmsVad {
    noise_floor: f32,
}

impl Default for AdaptiveRmsVad {
    fn default() -> Self {
        Self { noise_floor: 0.008 }
    }
}

impl VadScorer for AdaptiveRmsVad {
    fn speech_probability(&mut self, frame: &[f32]) -> f32 {
        if frame.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = frame.iter().map(|&s| s * s).sum();
        let rms = (sum_sq / frame.len() as f32).sqrt();
        let threshold = (self.noise_floor * 2.6).max(0.012);
        if rms <= threshold {
            self.noise_floor = self.noise_floor * 0.96 + rms * 0.04;
            (rms / threshold) * 0.35
        } else {
            ((rms - threshold) / (threshold * 2.0) + 0.65).min(1.0)
        }
    }

    fn reset(&mut self) {
        self.noise_floor = 0.008;
    }
}

/// Native `whisper.cpp` GGML Silero VAD v5 scorer (~1.8 MB, zero external ONNX runtime).
pub struct SileroVadGgml {
    ctx: WhisperVadContext,
    context: [f32; 512],
    mic_noise_floor: Option<f32>,
}

const INITIAL_MIC_NOISE_FLOOR: f32 = 0.003;

impl SileroVadGgml {
    pub fn try_load(model_path: &Path, source: AudioSourceKind) -> Result<Self, String> {
        if !model_path.is_file() {
            return Err("ggml-silero-v5.1.2.bin not downloaded".to_string());
        }
        let path_str = model_path
            .to_str()
            .ok_or_else(|| "invalid UTF-8 VAD model path".to_string())?;
        let mut params = WhisperVadContextParams::new();
        params.set_n_threads(2);
        params.set_use_gpu(false);
        let ctx = WhisperVadContext::new(path_str, params)
            .map_err(|e| format!("failed loading GGML Silero VAD model: {e}"))?;

        Ok(Self {
            ctx,
            context: [0.0f32; 512],
            mic_noise_floor: (source == AudioSourceKind::Microphone)
                .then_some(INITIAL_MIC_NOISE_FLOOR),
        })
    }
}

impl VadScorer for SileroVadGgml {
    fn speech_probability(&mut self, frame_16khz: &[f32]) -> f32 {
        if frame_16khz.is_empty() {
            return 0.0;
        }

        // Feed overlapping 1024-sample window (64ms) for stable Silero neural state detection.
        let mut window = Vec::with_capacity(self.context.len() + frame_16khz.len());
        window.extend_from_slice(&self.context);
        window.extend_from_slice(frame_16khz);
        if self.mic_noise_floor.is_some() {
            lift_quiet_mic(&mut window[self.context.len()..]);
        }

        let copy_len = frame_16khz.len().min(self.context.len());
        if copy_len > 0 {
            self.context.copy_within(copy_len.., 0);
            self.context[512 - copy_len..].copy_from_slice(&window[window.len() - copy_len..]);
        }

        if self.ctx.detect_speech(&window).is_err() {
            return 0.0;
        }
        let probability = self
            .ctx
            .probabilities()
            .iter()
            .copied()
            .fold(0.0f32, f32::max)
            .clamp(0.0, 1.0);
        if let Some(noise_floor) = &mut self.mic_noise_floor {
            // Compare levels before gain so boosting quiet speech does not turn
            // steady room noise into a continuous utterance.
            let mean_power =
                frame_16khz.iter().map(|s| s * s).sum::<f32>() / frame_16khz.len() as f32;
            let rms = mean_power.sqrt();
            if !rms.is_finite() {
                return 0.0;
            }
            let above_noise = rms >= *noise_floor * 2.5;
            if !above_noise || probability < 0.2 {
                *noise_floor = (*noise_floor * 0.96 + rms * 0.04).clamp(0.0003, 0.08);
            }
            if !above_noise {
                return 0.0;
            }
        }
        probability
    }

    fn reset(&mut self) {
        self.context.fill(0.0);
        if let Some(noise_floor) = &mut self.mic_noise_floor {
            *noise_floor = INITIAL_MIC_NOISE_FLOOR;
        }
    }
}

pub(crate) fn lift_quiet_mic(samples: &mut [f32]) {
    let peak = samples
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    // Raise quiet speech conservatively, preserving relative levels and headroom.
    if (0.005..0.18).contains(&peak) {
        let gain = (0.18 / peak).min(3.0);
        for sample in samples {
            *sample *= gain;
        }
    }
}

/// Acoustic turn detector preventing mid-pause question splitting and providing a drain barrier.
pub struct TurnDetector {
    sample_rate: u32,
    silence_hangover_ms: u32,
    min_speech_ms: u32,
    max_segment_ms: u32,
    partial_interval_samples: usize,
    pre_roll_samples: usize,
    active: bool,
    onset_samples: usize,
    silence_accum_ms: u32,
    voiced_samples: usize,
    samples_since_partial: usize,
    pre_roll: VecDeque<f32>,
    utterance: Vec<f32>,
    active_source: AudioSourceKind,
}

impl TurnDetector {
    pub fn new(sample_rate: u32, silence_hangover_ms: u32) -> Self {
        let rate = sample_rate.max(8000);
        let pre_roll_samples = ((rate as usize) * 420) / 1000;
        let partial_interval_samples = ((rate as usize) * 900) / 1000;
        Self {
            sample_rate: rate,
            silence_hangover_ms: silence_hangover_ms.clamp(400, 5000),
            min_speech_ms: 280,
            max_segment_ms: 20_000,
            partial_interval_samples,
            pre_roll_samples,
            active: false,
            onset_samples: 0,
            silence_accum_ms: 0,
            voiced_samples: 0,
            samples_since_partial: 0,
            pre_roll: VecDeque::with_capacity(pre_roll_samples + 1024),
            utterance: Vec::new(),
            active_source: AudioSourceKind::Microphone,
        }
    }

    pub fn set_silence_hangover_ms(&mut self, hangover_ms: u32) {
        self.silence_hangover_ms = hangover_ms.clamp(400, 5000);
    }

    /// Feeds one PCM frame (`~32ms` recommended) and returns a live partial or finalized turn.
    pub fn push_frame(
        &mut self,
        source: AudioSourceKind,
        samples: &[f32],
        speech_prob: f32,
    ) -> TurnAction {
        if samples.is_empty() {
            return TurnAction::None;
        }
        let frame_ms = ((samples.len() as u64 * 1000) / u64::from(self.sample_rate)).max(1) as u32;
        // Starting a turn needs stronger evidence than continuing one. Microphone
        // speech can be quieter, especially when the mic picks up a distant speaker.
        let speech_threshold = match (source, self.active || self.onset_samples > 0) {
            (AudioSourceKind::Microphone, false) => 0.42,
            (AudioSourceKind::Microphone, true) => 0.30,
            (AudioSourceKind::Loopback, false) => 0.48,
            (AudioSourceKind::Loopback, true) => 0.36,
        };
        let is_speech = speech_prob >= speech_threshold;

        if !self.active {
            let roll_limit = self.pre_roll_samples + self.onset_samples;
            for &s in samples {
                while self.pre_roll.len() >= roll_limit {
                    self.pre_roll.pop_front();
                }
                self.pre_roll.push_back(s);
            }

            self.onset_samples = if is_speech {
                self.onset_samples + samples.len()
            } else {
                0
            };
            // Confirm continuous microphone speech before opening a turn. Pre-roll keeps
            // the start of the word while the detector rejects short background spikes.
            let onset_required = match source {
                AudioSourceKind::Microphone => self.sample_rate as usize * 120 / 1000,
                AudioSourceKind::Loopback => 1,
            };
            if self.onset_samples >= onset_required {
                self.active = true;
                self.active_source = source;
                self.silence_accum_ms = 0;
                self.voiced_samples = std::mem::take(&mut self.onset_samples);
                self.samples_since_partial = self.voiced_samples;
                self.utterance.clear();
                self.utterance.extend(self.pre_roll.iter().copied());
                self.pre_roll.clear();
            }
            return TurnAction::None;
        }

        if source != self.active_source && !is_speech {
            return TurnAction::None;
        }

        self.utterance.extend_from_slice(samples);
        self.samples_since_partial += samples.len();
        if is_speech {
            self.voiced_samples += samples.len();
        }

        let total_ms = ((self.utterance.len() as u64 * 1000) / u64::from(self.sample_rate)) as u32;
        if total_ms >= self.max_segment_ms {
            return self.finalize_internal(&[]);
        }

        if is_speech {
            self.silence_accum_ms = 0;
            if self.samples_since_partial >= self.partial_interval_samples
                && self.voiced_samples >= self.sample_rate as usize / 10
            {
                self.samples_since_partial = 0;
                return TurnAction::EmitPartial {
                    source: self.active_source,
                    samples: self.utterance.clone(),
                };
            }
            return TurnAction::None;
        }

        self.silence_accum_ms += frame_ms;
        if self.silence_accum_ms >= self.silence_hangover_ms {
            return self.finalize_internal(&[]);
        }

        TurnAction::None
    }

    /// Loopback devices may stop delivering packets entirely when playback goes quiet.
    pub fn finish_after_packet_gap(
        &mut self,
        gap: Duration,
        remaining_pcm: &[f32],
    ) -> (bool, TurnAction) {
        if gap >= self.remaining_packet_gap() {
            let action = self.drain_with_tail(remaining_pcm);
            self.pre_roll.clear();
            self.onset_samples = 0;
            return (true, action);
        }
        (false, TurnAction::None)
    }

    pub(crate) fn remaining_packet_gap(&self) -> Duration {
        Duration::from_millis(u64::from(
            self.silence_hangover_ms
                .saturating_sub(self.silence_accum_ms),
        ))
    }

    /// Drains any active buffered speech immediately (called on manual stop / hotkey trigger).
    pub fn drain_with_tail(&mut self, remaining_pcm: &[f32]) -> TurnAction {
        if !self.active {
            return TurnAction::None;
        }
        self.finalize_internal(remaining_pcm)
    }

    fn finalize_internal(&mut self, remaining_pcm: &[f32]) -> TurnAction {
        let total_samples = self.utterance.len() + remaining_pcm.len();
        let total_ms = ((total_samples as u64 * 1000) / u64::from(self.sample_rate)) as u32;
        let mut out = std::mem::take(&mut self.utterance);
        // Wait for the configured pause, but keep only its first 450ms in
        // the recognition input to preserve quiet endings without long silence.
        let trim_ms = self.silence_accum_ms.saturating_sub(450);
        let trim_samples = self.sample_rate as usize * trim_ms as usize / 1000;
        out.truncate(out.len().saturating_sub(trim_samples));
        out.extend_from_slice(remaining_pcm);
        let source = self.active_source;
        let voiced_samples = std::mem::take(&mut self.voiced_samples);
        self.active = false;
        self.silence_accum_ms = 0;
        self.samples_since_partial = 0;
        self.pre_roll.clear();

        // A click followed by silence can fill the buffer but cannot make a question.
        let min_voiced_samples = self.sample_rate as usize / 10;
        if total_ms < self.min_speech_ms || voiced_samples < min_voiced_samples || out.is_empty() {
            return TurnAction::None;
        }
        TurnAction::FinalizeTurn {
            source,
            samples: out,
        }
    }
}

/// Drops common Whisper hallucination strings generated on quiet background audio.
pub fn is_whisper_hallucination(transcript: &str) -> bool {
    let trimmed = transcript.trim();
    if trimmed.is_empty() {
        return true;
    }
    let normalized = trimmed.to_lowercase();
    HALLUCINATION_PHRASES.contains(&normalized.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(samples: usize, amplitude: f32) -> Vec<f32> {
        vec![amplitude; samples]
    }

    #[test]
    fn turn_detector_tolerates_short_pause_then_finalizes_on_hangover() {
        let mut detector = TurnDetector::new(16_000, 800);
        let chunk_50ms = frame(800, 0.2);
        let silent_50ms = frame(800, 0.0);

        for _ in 0..8 {
            let _ = detector.push_frame(AudioSourceKind::Loopback, &chunk_50ms, 0.9);
        }
        for _ in 0..6 {
            let act = detector.push_frame(AudioSourceKind::Loopback, &silent_50ms, 0.05);
            assert!(!matches!(act, TurnAction::FinalizeTurn { .. }));
        }
        for _ in 0..3 {
            let _ = detector.push_frame(AudioSourceKind::Loopback, &chunk_50ms, 0.95);
        }
        let mut finalized = None;
        for _ in 0..17 {
            if let TurnAction::FinalizeTurn { source, samples } =
                detector.push_frame(AudioSourceKind::Loopback, &silent_50ms, 0.05)
            {
                finalized = Some((source, samples.len()));
                break;
            }
        }
        let (src, len) = finalized.expect("expected finalized turn after silence hangover");
        assert_eq!(src, AudioSourceKind::Loopback);
        assert!(len >= 16_000);
    }

    #[test]
    fn turn_detector_drain_flushes_manual_stop() {
        let mut detector = TurnDetector::new(16_000, 1800);
        let chunk_100ms = frame(1600, 0.25);
        for _ in 0..5 {
            let _ = detector.push_frame(AudioSourceKind::Microphone, &chunk_100ms, 0.9);
        }
        let tail = frame(321, 0.12);
        match detector.drain_with_tail(&tail) {
            TurnAction::FinalizeTurn { source, samples } => {
                assert_eq!(source, AudioSourceKind::Microphone);
                assert_eq!(samples.len(), 1600 * 5 + tail.len());
                assert!(samples.ends_with(&tail));
            }
            other => panic!("expected FinalizeTurn, got {other:?}"),
        }
    }

    #[test]
    fn hallucination_filter_catches_common_artifacts_but_keeps_real_text() {
        assert!(is_whisper_hallucination("  Thanks for watching.  "));
        assert!(is_whisper_hallucination("[BLANK_AUDIO]"));
        assert!(!is_whisper_hallucination(
            "How does a B-tree handle page splits?"
        ));
    }

    #[test]
    fn brief_spike_followed_by_silence_does_not_become_a_transcript() {
        let mut detector = TurnDetector::new(16_000, 400);
        let noise = frame(512, 0.2);
        let silence = frame(512, 0.0);
        let source = AudioSourceKind::Microphone;
        for _ in 0..3 {
            assert_eq!(detector.push_frame(source, &noise, 0.9), TurnAction::None);
        }
        for _ in 0..14 {
            assert_eq!(detector.push_frame(source, &silence, 0.0), TurnAction::None);
        }
        assert_eq!(detector.drain_with_tail(&[]), TurnAction::None);
    }

    #[test]
    fn quiet_mic_syllables_keep_a_turn_open_and_preserve_its_start() {
        let mut detector = TurnDetector::new(16_000, 400);
        let onset = frame(800, 0.1);
        let syllable = frame(800, 0.2);
        for _ in 0..7 {
            detector.push_frame(AudioSourceKind::Microphone, &onset, 0.22);
        }
        detector.push_frame(AudioSourceKind::Microphone, &syllable, 0.44);
        for _ in 0..9 {
            assert!(!matches!(
                detector.push_frame(AudioSourceKind::Microphone, &syllable, 0.34),
                TurnAction::FinalizeTurn { .. }
            ));
        }
        let TurnAction::FinalizeTurn { samples, .. } = detector.drain_with_tail(&[]) else {
            panic!("microphone turn was lost");
        };
        assert_eq!(&samples[..onset.len() * 7], onset.repeat(7));
        assert_eq!(samples.len(), 17 * 800);
    }
}
