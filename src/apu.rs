use std::sync::{Arc, Mutex};

use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, SizedSample,
};

const CHANNEL_GAIN: f32 = 0.08;

#[derive(Debug, Clone, Copy, Default)]
pub struct ChannelState {
    pub freq_hz: u32,
    pub frames_left: u32,
    phase: f32,
}

impl ChannelState {
    #[inline]
    fn next_sample(&mut self, sample_rate: f32) -> f32 {
        if self.frames_left == 0 || self.freq_hz == 0 {
            return 0.0;
        }
        let step = self.freq_hz as f32 / sample_rate;
        self.phase = (self.phase + step) % 1.0;
        if self.phase < 0.5 {
            CHANNEL_GAIN
        } else {
            -CHANNEL_GAIN
        }
    }
}

#[derive(Debug, Default)]
pub struct ApuState {
    pub ch0: ChannelState,
    pub ch1: ChannelState,
    pub bgm_mode: u32,
    bgm_tick: u32,
    ch1_sfx_frames: u32,
    sfx_id: u32,
    sfx_tick: u32,
}

// Note frequencies in Hz (0 = rest)
const N_C4: u32 = 262;
const N_D4: u32 = 294;
const N_EB4: u32 = 311;
const N_E4: u32 = 330;
const N_F4: u32 = 349;
const N_FS4: u32 = 370;
const N_G4: u32 = 392;
const N_GS4: u32 = 415;
const N_A4: u32 = 440;
const N_BB4: u32 = 466;
const N_B4: u32 = 494;
const N_C5: u32 = 523;
const N_CS5: u32 = 554;
const N_D5: u32 = 587;
const N_E5: u32 = 659;
const N_F5: u32 = 698;
const N_G5: u32 = 784;
const N_A5: u32 = 880;
const N_C6: u32 = 1047;

const BGM_CASTLE: &[u32] = &[
    N_A4, N_C5, N_E5, N_A5, N_G5, N_E5, N_F5, N_D5,
    N_E5, N_C5, N_D5, N_B4, N_C5, N_A4, N_GS4, N_E4,
];

const BGM_BOSS: &[u32] = &[
    N_D4, N_D5, N_A4, N_F4, N_D4, N_BB4, N_A4, N_G4,
    N_D4, N_CS5, N_A4, N_E4, N_F4, N_G4, N_A4, N_D5,
];

const BGM_VICTORY: &[u32] = &[
    N_C5, N_E5, N_G5, N_C6, N_G5, N_E5, N_F5, N_A5,
    N_G5, N_E5, N_D5, N_G5, N_C5, N_E5, N_G5, 0,
];

const BGM_MERETERICA: &[u32] = &[
    N_G4, N_G4, N_B4, N_D5, N_C5, N_B4, N_A4, N_G4,
    N_FS4, N_A4, N_D5, N_C5, N_B4, N_A4, N_G4, 0,
];

fn bgm_pattern(mode: u32) -> (&'static [u32], u32) {
    match mode {
        1 => (BGM_CASTLE, 10),
        2 => (BGM_BOSS, 7),
        3 => (BGM_VICTORY, 9),
        4 => (BGM_MERETERICA, 8),
        _ => (&[], 1),
    }
}

fn sfx_ch0_freq(id: u32, tick: u32) -> Option<u32> {
    let freqs: &[u32] = match id {
        // 1: whip/guantazo
        1 => &[820, 620, 440, 290, 210, 160],
        // 2: jump
        2 => &[260, 330, 415, 520, 640, 760],
        // 3: hit
        3 => &[240, 175, 130, 95],
        // 4: hurt
        4 => &[340, 280, 210, 160, 120, 95],
        // 5: fire
        5 => &[520, 680, 460, 600, 390, 500, 320],
        // 6: teleport
        6 => &[440, 660, 880, 1100, 880, 1320, 1560],
        // 7: heal
        7 => &[N_C5, N_C5, N_E5, N_E5, N_G5, N_G5, N_C6, N_C6],
        // 8: jarl
        8 => &[N_G4, N_B4, N_D5, N_G5, N_D5, N_G5, N_A5],
        // 9: victory
        9 => &[N_C5, N_C5, N_E5, N_E5, N_G5, N_G5, N_C6, N_C6, N_C6, N_C6],
        // 10: gameover
        10 => &[N_E4, N_E4, N_EB4, N_EB4, N_D4, N_D4, N_C4, N_C4, N_C4, N_C4],
        _ => return None,
    };
    let step = (tick / 2) as usize;
    freqs.get(step).copied()
}

fn sfx_ch1_chord_freq(id: u32, tick: u32) -> Option<u32> {
    let freqs: &[u32] = match id {
        7 => &[N_G4, N_G4, N_C5, N_C5, N_E5, N_E5, N_G5, N_G5],
        8 => &[N_D4, N_G4, N_B4, N_D5, N_B4, N_D5, N_E5],
        9 => &[N_G4, N_G4, N_C5, N_C5, N_E5, N_E5, N_G5, N_G5, N_G5, N_G5],
        10 => &[N_C4, N_C4, N_B4 / 2, N_B4 / 2, N_A4 / 2, N_A4 / 2, N_G4 / 2, N_G4 / 2, N_G4 / 2, N_G4 / 2],
        _ => return None,
    };
    let step = (tick / 2) as usize;
    freqs.get(step).copied()
}

impl ApuState {
    fn channel(&self, ch: usize) -> Option<&ChannelState> {
        match ch {
            0 => Some(&self.ch0),
            1 => Some(&self.ch1),
            _ => None,
        }
    }

    fn channel_mut(&mut self, ch: usize) -> Option<&mut ChannelState> {
        match ch {
            0 => Some(&mut self.ch0),
            1 => Some(&mut self.ch1),
            _ => None,
        }
    }

    fn mix_sample(&mut self, sample_rate: f32) -> f32 {
        self.ch0.next_sample(sample_rate) + self.ch1.next_sample(sample_rate)
    }
}

pub struct Apu {
    state: Arc<Mutex<ApuState>>,
    _stream: Option<cpal::Stream>,
}

impl Apu {
    /// Creates a new 2-channel square-wave APU.
    ///
    /// When `enable_audio` is `false` or no audio output device can be opened,
    /// the APU silently operates in headless mode without panicking.
    pub fn new(enable_audio: bool) -> Self {
        let state = Arc::new(Mutex::new(ApuState::default()));
        let stream = if enable_audio {
            try_open_stream(Arc::clone(&state))
        } else {
            None
        };
        Self {
            state,
            _stream: stream,
        }
    }

    /// Returns the configured frequency in Hz for channel `ch` (`0` or `1`).
    pub fn freq(&self, ch: usize) -> u32 {
        self.state
            .lock()
            .ok()
            .and_then(|s| s.channel(ch).map(|c| c.freq_hz))
            .unwrap_or(0)
    }

    /// Returns the remaining duration in 60 Hz frames for channel `ch` (`0` or `1`).
    pub fn frames_left(&self, ch: usize) -> u32 {
        self.state
            .lock()
            .ok()
            .and_then(|s| s.channel(ch).map(|c| c.frames_left))
            .unwrap_or(0)
    }

    /// Sets the frequency in Hz for channel `ch` (`0` = silence).
    pub fn set_freq(&mut self, ch: usize, freq_hz: u32) {
        if let Ok(mut st) = self.state.lock() {
            if let Some(c) = st.channel_mut(ch) {
                c.freq_hz = freq_hz;
            }
        }
    }

    /// Triggers channel `ch` to play for `duration_frames` at 60 Hz.
    pub fn trigger(&mut self, ch: usize, duration_frames: u32) {
        if let Ok(mut st) = self.state.lock() {
            if ch == 0 {
                st.sfx_id = 0;
            } else if ch == 1 {
                st.ch1_sfx_frames = duration_frames;
            }
            if let Some(c) = st.channel_mut(ch) {
                c.frames_left = duration_frames;
                c.phase = 0.0;
            }
        }
    }

    /// Plays one of the ChiquitoVania chiptune SFX presets (`1..=10`).
    pub fn play_sfx_preset(&mut self, id: u32) {
        if let Ok(mut st) = self.state.lock() {
            let (dur, uses_ch1) = match id {
                1 => (12, false), // whip/guantazo
                2 => (12, false), // jump
                3 => (8, false),  // hit
                4 => (12, false), // hurt
                5 => (14, false), // fire
                6 => (14, false), // teleport
                7 => (16, true),  // heal
                8 => (14, true),  // jarl
                9 => (20, true),  // victory
                10 => (20, true), // gameover
                _ => return,
            };
            st.sfx_id = id;
            st.sfx_tick = 0;
            st.ch0.frames_left = dur;
            st.ch0.phase = 0.0;
            st.ch0.freq_hz = sfx_ch0_freq(id, 0).unwrap_or(0);
            if uses_ch1 {
                st.ch1_sfx_frames = dur;
                st.ch1.frames_left = dur;
                st.ch1.phase = 0.0;
                st.ch1.freq_hz = sfx_ch1_chord_freq(id, 0).unwrap_or(0);
            }
        }
    }

    /// Sets the chiptune BGM mode (`0=off, 1=castle, 2=boss, 3=victory, 4=mereterica`).
    pub fn set_bgm_mode(&mut self, mode: u32) {
        if let Ok(mut st) = self.state.lock() {
            if st.bgm_mode != mode {
                st.bgm_mode = mode;
                st.bgm_tick = 0;
            }
            if mode == 0 && st.ch1_sfx_frames == 0 {
                st.ch1.freq_hz = 0;
                st.ch1.frames_left = 0;
            }
        }
    }

    /// Advances the APU by one 60 Hz frame, decrementing active channel durations
    /// and stepping SFX envelopes / BGM melodies.
    pub fn tick_frame(&mut self) {
        if let Ok(mut st) = self.state.lock() {
            st.ch0.frames_left = st.ch0.frames_left.saturating_sub(1);
            st.ch1.frames_left = st.ch1.frames_left.saturating_sub(1);
            st.ch1_sfx_frames = st.ch1_sfx_frames.saturating_sub(1);

            if st.ch0.frames_left > 0 && st.sfx_id != 0 {
                st.sfx_tick = st.sfx_tick.saturating_add(1);
                if let Some(f0) = sfx_ch0_freq(st.sfx_id, st.sfx_tick) {
                    st.ch0.freq_hz = f0;
                }
                if st.ch1_sfx_frames > 0 {
                    if let Some(f1) = sfx_ch1_chord_freq(st.sfx_id, st.sfx_tick) {
                        st.ch1.freq_hz = f1;
                    }
                }
            } else if st.ch0.frames_left == 0 {
                st.sfx_id = 0;
            }

            if st.bgm_mode != 0 {
                let (pattern, step_frames) = bgm_pattern(st.bgm_mode);
                if !pattern.is_empty() {
                    if st.ch1_sfx_frames == 0 {
                        let note_idx = (st.bgm_tick / step_frames) as usize % pattern.len();
                        let sub = st.bgm_tick % step_frames;
                        let freq = pattern[note_idx];
                        if freq == 0 || sub + 1 == step_frames {
                            st.ch1.freq_hz = 0;
                            st.ch1.frames_left = 0;
                        } else {
                            st.ch1.freq_hz = freq;
                            st.ch1.frames_left = 2;
                        }
                    }
                    st.bgm_tick = st.bgm_tick.wrapping_add(1);
                }
            }
        }
    }
}

fn try_open_stream(state: Arc<Mutex<ApuState>>) -> Option<cpal::Stream> {
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let stream = match sample_format {
        cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, state),
        cpal::SampleFormat::F64 => build_stream::<f64>(&device, &config, state),
        cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, state),
        cpal::SampleFormat::I32 => build_stream::<i32>(&device, &config, state),
        cpal::SampleFormat::I8 => build_stream::<i8>(&device, &config, state),
        cpal::SampleFormat::U8 => build_stream::<u8>(&device, &config, state),
        cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, state),
        cpal::SampleFormat::U32 => build_stream::<u32>(&device, &config, state),
        _ => None,
    }?;

    stream.play().ok()?;
    Some(stream)
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    state: Arc<Mutex<ApuState>>,
) -> Option<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let sample_rate = config.sample_rate.0.max(1) as f32;
    let channels = (config.channels as usize).max(1);

    device
        .build_output_stream(
            config,
            move |output: &mut [T], _: &cpal::OutputCallbackInfo| {
                let mut guard = match state.lock() {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
                for frame in output.chunks_mut(channels) {
                    let sample = T::from_sample(guard.mix_sample(sample_rate));
                    for slot in frame.iter_mut() {
                        *slot = sample;
                    }
                }
            },
            |_err| {},
            None,
        )
        .ok()
}
