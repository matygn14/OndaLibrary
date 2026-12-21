use crate::audio::types::{AudioConfig, AudioDevice, DecodedTrack, PreviewHandle};
use crate::utils::error::{AppError, AudioError};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use std::sync::{Arc, Mutex};

/// Simple preview player using CPAL
pub struct PreviewPlayer {
    config: Mutex<AudioConfig>,
    current: Mutex<Option<PreviewState>>,
    host: cpal::Host,
}

struct PreviewState {
    handle: Arc<PreviewHandle>,
    stream: cpal::Stream,
    _decoded: DecodedTrack, // Keep decoded data alive
}

/// Safety: PreviewState contains a cpal::Stream which has PhantomData<*mut ()> making it !Send.
/// However, we only access the stream through the Mutex in PreviewPlayer, ensuring single-threaded access.
/// The stream is only used for preview playback (not real-time critical), and all operations
/// (play/pause/seek/stop) are serialized through the Mutex.
unsafe impl Send for PreviewState {}
unsafe impl Sync for PreviewState {}

/// Safety: PreviewPlayer contains a Mutex<Option<PreviewState>>. Since PreviewState is now Send+Sync
/// and all access is through the Mutex, PreviewPlayer is safe to send between threads.
unsafe impl Send for PreviewPlayer {}
unsafe impl Sync for PreviewPlayer {}

impl PreviewPlayer {
    /// Create a new preview player
    pub fn new(config: AudioConfig) -> Result<Self, AppError> {
        let host = cpal::default_host();
        Ok(Self {
            config: Mutex::new(config),
            current: Mutex::new(None),
            host,
        })
    }

    /// Get the configured sample rate
    pub fn sample_rate(&self) -> u32 {
        self.config.lock().unwrap().sample_rate
    }

    /// Get the configured buffer size in frames
    pub fn buffer_size(&self) -> u32 {
        self.config.lock().unwrap().buffer_size
    }

    /// Set the output device to use for playback (by name)
    pub fn set_device(&self, device_name: String) -> Result<(), AppError> {
        self.config.lock().unwrap().device_name = Some(device_name);
        Ok(())
    }

    /// Get the name of the configured output device, if any
    pub fn device_name(&self) -> Option<String> {
        self.config.lock().unwrap().device_name.clone()
    }

    /// Get available audio output devices
    pub fn get_devices(&self) -> Result<Vec<AudioDevice>, AppError> {
        let devices = self
            .host
            .output_devices()
            .map_err(|e| AudioError::DeviceNotFound(e.to_string()))?;

        let mut result = Vec::new();
        for device in devices {
            let name = device.name().unwrap_or_default();
            let is_default = self
                .host
                .default_output_device()
                .map(|d| d.name().unwrap_or_default() == name)
                .unwrap_or(false);

            let mut sample_rates = Vec::new();
            let mut max_channels = 2;

            if let Ok(configs) = device.supported_output_configs() {
                for config in configs {
                    sample_rates.extend(config.min_sample_rate().0..=config.max_sample_rate().0);
                    max_channels = max_channels.max(config.channels());
                }
            }

            sample_rates.sort();
            sample_rates.dedup();

            result.push(AudioDevice {
                name,
                is_default,
                sample_rates,
                max_channels,
            });
        }

        Ok(result)
    }

    /// Get the default output device
    fn get_output_device(&self, device_name: Option<&str>) -> Result<cpal::Device, AppError> {
        let err = |msg| AudioError::DeviceNotFound(msg).into();
        if let Some(name) = device_name {
            self.host
                .output_devices()
                .map_err(|e| AudioError::DeviceNotFound(e.to_string()))?
                .find(|d| d.name().map(|n| n == name).unwrap_or(false))
                .ok_or_else(|| err(name.to_string()))
        } else {
            self.host
                .default_output_device()
                .ok_or_else(|| err("No default output device".to_string()))
        }
    }

    /// Start playing a decoded track
    pub fn play(
        &self,
        track_id: i64,
        decoded: DecodedTrack,
        start_ms: u64,
    ) -> Result<(), AppError> {
        // Stop any existing playback
        self.stop();

        // Get output device
        let device_name = self.config.lock().unwrap().device_name.clone();
        let device = self.get_output_device(device_name.as_deref())?;

        // Build stream config
        let (stream_config, sample_format) = self.build_stream_config(&device)?;

        // The stream may run at a different sample rate than the decoded
        // data (e.g. the device default 44.1kHz vs the configured 48kHz):
        // resample so playback stays at the correct speed. Resampling
        // preserves total duration, so duration_ms is unchanged.
        let stream_rate = stream_config.sample_rate.0;
        let mut decoded = decoded;
        if decoded.sample_rate != stream_rate {
            use crate::audio::utils::resample_audio;
            let resampled = resample_audio(
                decoded.data,
                decoded.sample_rate,
                stream_rate,
                decoded.channels,
            )?;
            let ch = decoded.channels.max(1) as usize;
            decoded.data = resampled;
            decoded.sample_rate = stream_rate;
            decoded.duration_frames = (decoded.data.len() / ch) as u64;
        }

        // Create preview handle
        let handle = PreviewHandle::new(track_id, &decoded);
        if start_ms > 0 {
            handle.set_position_ms(start_ms);
        }

        // Mark as playing BEFORE starting the stream so the callback
        // actually produces audio and advances the position.
        handle.set_playing(true);

        // Clone data for the stream callback
        let decoded_data = Arc::new(decoded.data.clone());
        let handle_arc = Arc::new(handle);
        let handle_for_stream = handle_arc.clone();

        // Build the stream
        let stream = match sample_format {
            SampleFormat::F32 => {
                self.build_stream_f32(&device, &stream_config, decoded_data, handle_for_stream)?
            }
            SampleFormat::I16 => {
                self.build_stream_i16(&device, &stream_config, decoded_data, handle_for_stream)?
            }
            SampleFormat::U16 => {
                self.build_stream_u16(&device, &stream_config, decoded_data, handle_for_stream)?
            }
            f => {
                return Err(
                    AudioError::StreamError(format!("Unsupported sample format: {:?}", f)).into(),
                );
            }
        };

        // Start playback
        stream
            .play()
            .map_err(|e| AudioError::StreamError(e.to_string()))?;

        // Store state - no need to unwrap, handle is already Arc<PreviewHandle>
        let state = PreviewState {
            handle: handle_arc,
            stream,
            _decoded: decoded,
        };

        *self.current.lock().unwrap() = Some(state);
        Ok(())
    }

    /// Build the concrete stream config to use, preferring a supported config
    /// that matches the desired sample rate/channels and falling back to the
    /// device's default. Returns the config plus its sample format so the
    /// matching stream builder can be selected.
    fn build_stream_config(
        &self,
        device: &cpal::Device,
    ) -> Result<(StreamConfig, SampleFormat), AppError> {
        let cfg = self.config.lock().unwrap();
        let configs = device
            .supported_output_configs()
            .map_err(|e| AudioError::StreamError(e.to_string()))?;

        for config in configs {
            if config.channels() >= cfg.channels
                && config.min_sample_rate().0 <= cfg.sample_rate
                && config.max_sample_rate().0 >= cfg.sample_rate
            {
                let stream_config = StreamConfig {
                    channels: config.channels(),
                    sample_rate: cpal::SampleRate(cfg.sample_rate),
                    buffer_size: cpal::BufferSize::Fixed(cfg.buffer_size),
                };
                return Ok((stream_config, config.sample_format()));
            }
        }

        // Fallback to the device's default configuration
        let default_cfg = device
            .default_output_config()
            .map_err(|e| AudioError::StreamError(e.to_string()))?;
        let sample_format = default_cfg.sample_format();
        Ok((default_cfg.into(), sample_format))
    }

    /// Build stream for f32 format
    fn build_stream_f32(
        &self,
        device: &cpal::Device,
        config: &StreamConfig,
        data: Arc<Vec<f32>>,
        handle: Arc<PreviewHandle>,
    ) -> Result<cpal::Stream, AppError> {
        let channels = config.channels as usize;
        let stream_config = config.clone();

        let stream = device
            .build_output_stream(
                &stream_config,
                move |output: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    if !handle.is_playing() {
                        output.fill(0.0);
                        return;
                    }

                    // Position is tracked as a frame index (matches
                    // PreviewHandle::set_position_ms / get_position_ms).
                    let mut pos = handle.position.load(std::sync::atomic::Ordering::Relaxed)
                        as usize
                        * channels;
                    let len = data.len();

                    for frame in output.chunks_mut(channels) {
                        if pos >= len {
                            // End of track - stop playback but don't reset position to 0
                            handle.set_playing(false);
                            frame.fill(0.0);
                            // Keep position as-is so Player can detect end-of-track
                            continue;
                        }

                        // Copy sample(s)
                        for (i, ch) in frame.iter_mut().enumerate() {
                            if pos + i < len {
                                *ch = data[pos + i];
                            } else {
                                *ch = 0.0;
                            }
                        }
                        pos += channels;
                    }

                    handle.position.store(
                        (pos / channels) as u64,
                        std::sync::atomic::Ordering::Relaxed,
                    );
                },
                |e| tracing::error!("CPAL stream error: {}", e),
                None,
            )
            .map_err(|e| AudioError::StreamError(e.to_string()))?;

        Ok(stream)
    }

    /// Build stream for i16 format
    fn build_stream_i16(
        &self,
        device: &cpal::Device,
        config: &StreamConfig,
        data: Arc<Vec<f32>>,
        handle: Arc<PreviewHandle>,
    ) -> Result<cpal::Stream, AppError> {
        let channels = config.channels as usize;
        let stream_config = config.clone();

        let stream = device
            .build_output_stream(
                &stream_config,
                move |output: &mut [i16], _: &cpal::OutputCallbackInfo| {
                    if !handle.is_playing() {
                        output.fill(0);
                        return;
                    }

                    // Position is tracked as a frame index (matches
                    // PreviewHandle::set_position_ms / get_position_ms).
                    let mut pos = handle.position.load(std::sync::atomic::Ordering::Relaxed)
                        as usize
                        * channels;
                    let len = data.len();

                    for frame in output.chunks_mut(channels) {
                        if pos >= len {
                            handle.set_playing(false);
                            frame.fill(0);
                            continue;
                        }

                        for (i, ch) in frame.iter_mut().enumerate() {
                            if pos + i < len {
                                let sample = (data[pos + i].clamp(-1.0, 1.0) * 32767.0) as i16;
                                *ch = sample;
                            } else {
                                *ch = 0;
                            }
                        }
                        pos += channels;
                    }

                    handle.position.store(
                        (pos / channels) as u64,
                        std::sync::atomic::Ordering::Relaxed,
                    );
                },
                |e| tracing::error!("CPAL stream error: {}", e),
                None,
            )
            .map_err(|e| AudioError::StreamError(e.to_string()))?;

        Ok(stream)
    }

    /// Build stream for u16 format
    fn build_stream_u16(
        &self,
        device: &cpal::Device,
        config: &StreamConfig,
        data: Arc<Vec<f32>>,
        handle: Arc<PreviewHandle>,
    ) -> Result<cpal::Stream, AppError> {
        let channels = config.channels as usize;
        let stream_config = config.clone();

        let stream = device
            .build_output_stream(
                &stream_config,
                move |output: &mut [u16], _: &cpal::OutputCallbackInfo| {
                    if !handle.is_playing() {
                        output.fill(0);
                        return;
                    }

                    // Position is tracked as a frame index (matches
                    // PreviewHandle::set_position_ms / get_position_ms).
                    let mut pos = handle.position.load(std::sync::atomic::Ordering::Relaxed)
                        as usize
                        * channels;
                    let len = data.len();

                    for frame in output.chunks_mut(channels) {
                        if pos >= len {
                            handle.set_playing(false);
                            frame.fill(0);
                            continue;
                        }

                        for (i, ch) in frame.iter_mut().enumerate() {
                            if pos + i < len {
                                let sample =
                                    ((data[pos + i].clamp(-1.0, 1.0) + 1.0) * 32767.0) as u16;
                                *ch = sample;
                            } else {
                                *ch = 0;
                            }
                        }
                        pos += channels;
                    }

                    handle.position.store(
                        (pos / channels) as u64,
                        std::sync::atomic::Ordering::Relaxed,
                    );
                },
                |e| tracing::error!("CPAL stream error: {}", e),
                None,
            )
            .map_err(|e| AudioError::StreamError(e.to_string()))?;

        Ok(stream)
    }

    /// Pause playback
    pub fn pause(&self) {
        if let Some(state) = self.current.lock().unwrap().as_ref() {
            state.handle.set_playing(false);
        }
    }

    /// Resume playback
    pub fn resume(&self) {
        if let Some(state) = self.current.lock().unwrap().as_ref() {
            state.handle.set_playing(true);
        }
    }

    /// Seek to position in milliseconds
    pub fn seek(&self, position_ms: u64) {
        if let Some(state) = self.current.lock().unwrap().as_ref() {
            state.handle.set_position_ms(position_ms);
        }
    }

    /// Stop playback and clean up
    pub fn stop(&self) {
        if let Some(state) = self.current.lock().unwrap().take() {
            state.handle.set_playing(false);
            // Drop the stream to stop it
            drop(state.stream);
        }
    }

    /// Get current playback position in milliseconds
    pub fn get_position(&self) -> Option<u64> {
        self.current
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| s.handle.get_position_ms())
    }

    /// Get current playback progress (0.0 to 1.0)
    pub fn get_progress(&self) -> Option<f32> {
        self.current
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| s.handle.get_progress())
    }

    /// Check if currently playing
    pub fn is_playing(&self) -> bool {
        self.current
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| s.handle.is_playing())
            .unwrap_or(false)
    }

    /// Get current track ID if playing
    pub fn current_track_id(&self) -> Option<i64> {
        self.current
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| s.handle.track_id)
    }
}
