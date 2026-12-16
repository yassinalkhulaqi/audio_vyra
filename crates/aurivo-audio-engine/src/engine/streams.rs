use super::*;

/// Frames of scratch space preallocated for one audio callback. Blocks larger
/// than this are processed in chunks so a callback never resizes a buffer.
const CALLBACK_SCRATCH_FRAMES: usize = 8192;

impl AudioEngine {
    pub fn list_input_devices(&self) -> Vec<String> {
        self.host
            .input_devices()
            .map(|d| {
                d.map(|dev| {
                    dev.description()
                        .map(|d| d.name().to_string())
                        .unwrap_or_default()
                })
                .collect()
            })
            .unwrap_or_default()
    }
    pub fn list_output_devices(&self) -> Vec<String> {
        self.host
            .output_devices()
            .map(|d| {
                d.map(|dev| {
                    dev.description()
                        .map(|d| d.name().to_string())
                        .unwrap_or_default()
                })
                .collect()
            })
            .unwrap_or_default()
    }

    pub fn start(&mut self, input_name: Option<String>, output_name: Option<String>) -> Result<()> {
        if self.running {
            self.stop();
        }
        let input_dev = match input_name {
            Some(n) => self.host.input_devices().ok().and_then(|mut it| {
                it.find(|d| d.description().ok().map(|x| x.name().to_string()) == Some(n.clone()))
            }),
            None => self.host.default_input_device(),
        }
        .ok_or_else(|| AurivoError::DeviceNotFound("input".into()))?;
        let output_dev = match output_name {
            Some(n) => self.host.output_devices().ok().and_then(|mut it| {
                it.find(|d| d.description().ok().map(|x| x.name().to_string()) == Some(n.clone()))
            }),
            None => self.host.default_output_device(),
        }
        .ok_or_else(|| AurivoError::DeviceNotFound("output".into()))?;

        let in_cfg = input_dev
            .default_input_config()
            .map_err(|e| AurivoError::Stream(e.to_string()))?;
        if in_cfg.sample_format() != cpal::SampleFormat::F32 {
            return Err(AurivoError::Stream(
                "input device does not support f32".into(),
            ));
        }
        let sr = in_cfg.sample_rate();
        let ch = in_cfg.channels();

        let out_cfg = output_dev
            .default_output_config()
            .map_err(|e| AurivoError::Stream(e.to_string()))?;
        if out_cfg.sample_format() != cpal::SampleFormat::F32 {
            return Err(AurivoError::Stream(
                "output device does not support f32".into(),
            ));
        }
        let out_sr = out_cfg.sample_rate();
        let out_ch = out_cfg.channels();
        let resample = sr != out_sr;
        if let Ok(mut r) = self.resampler.lock() {
            r.set_rates(sr, out_sr);
            r.set_anti_alias(sr > out_sr);
        }
        self.rebuild_chain_for_rate(sr);

        let ring = HeapRb::<f32>::new(mono_ring_capacity(sr, 4));
        let (mut prod, mut cons) = ring.split();

        let chain = self.chain.clone();
        let meter = self.meter.clone();
        let overruns = self.overruns.clone();
        let underruns = self.underruns.clone();
        let analyzer = self.analyzer.clone();
        let recorder = self.recorder.clone();
        let rt_stats = self.rt_stats.clone();
        let buffered_samples = self.buffered_samples.clone();
        let mut mono_scratch = vec![0.0f32; CALLBACK_SCRATCH_FRAMES];
        let in_stream = input_dev
            .build_input_stream(
                in_cfg.into(),
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    let channels = ch.max(1) as usize;
                    let frames = data.len() / channels;
                    let mut offset = 0;
                    while offset < frames {
                        let n = (frames - offset).min(mono_scratch.len());
                        let start = offset * channels;
                        let end = start + n * channels;
                        let written = downmix_into(&data[start..end], ch, &mut mono_scratch[..n]);
                        let buf = &mut mono_scratch[..written];
                        if let Ok(mut c) = chain.try_lock() {
                            c.process(buf);
                        } else {
                            rt_stats.bump_chain();
                        }
                        meter.process(buf);
                        if let Ok(mut a) = analyzer.try_lock() {
                            a.push(buf);
                        } else {
                            rt_stats.bump_analyzer();
                        }
                        match recorder.try_lock() {
                            Ok(mut rec) => rec.push(buf),
                            Err(_) => rt_stats.bump_recorder(),
                        }
                        let pushed = prod.push_slice(buf);
                        buffered_samples.fetch_add(pushed as u32, Ordering::Relaxed);
                        if pushed < buf.len() {
                            overruns.fetch_add((buf.len() - pushed) as u64, Ordering::Relaxed);
                        }
                        offset += n;
                    }
                },
                |err| eprintln!("input stream error: {err}"),
                None,
            )
            .map_err(|e| AurivoError::Stream(e.to_string()))?;

        let output_gain = self.output_gain.clone();
        let output_muted = self.output_muted.clone();
        let resampler = self.resampler.clone();
        let rt_stats = self.rt_stats.clone();
        let latency = self.latency.clone();
        let stereo_widener = self.stereo_widener.clone();
        let buffered_samples = self.buffered_samples.clone();
        let mut mono_in = vec![0.0f32; CALLBACK_SCRATCH_FRAMES];
        let mut resampled = vec![0.0f32; CALLBACK_SCRATCH_FRAMES * 2 + 8];
        let out_stream = output_dev
            .build_output_stream(
                out_cfg.into(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    let channels = out_ch.max(1) as usize;
                    let frames = data.len() / channels;
                    let mut offset = 0;
                    while offset < frames {
                        let (n, needed) =
                            input_frames_for_output(frames - offset, sr, out_sr, mono_in.len());
                        if n == 0 {
                            let rest = &mut data[offset * channels..];
                            underruns.fetch_add(rest.len() as u64, Ordering::Relaxed);
                            rest.fill(0.0);
                            break;
                        }
                        let chunk = &mut data[offset * channels..(offset + n) * channels];
                        let written = match resampler.try_lock() {
                            Ok(mut r) => {
                                let to_pop = needed.saturating_sub(r.pending_len());
                                let got = cons.pop_slice(&mut mono_in[..to_pop]);
                                let _ = buffered_samples.try_update(
                                    Ordering::Relaxed,
                                    Ordering::Relaxed,
                                    |v| Some(v.saturating_sub(got as u32)),
                                );
                                latency.report(
                                    buffered_samples.load(Ordering::Relaxed) as usize,
                                    sr,
                                );
                                prepare_output_frames(
                                    &mono_in[..got],
                                    &mut r,
                                    &mut [],
                                    &mut resampled,
                                    chunk,
                                    resample,
                                    out_ch,
                                )
                            }
                            Err(_) => {
                                rt_stats.bump_resampler();
                                0
                            }
                        };
                        if out_ch == 2 {
                            if let Ok(mut widener) = stereo_widener.try_lock() {
                                if widener.width() > 0.0 {
                                    for frame in chunk.as_chunks_mut::<2>().0 {
                                        let mono = 0.5 * (frame[0] + frame[1]);
                                        widener.process_frame(mono, frame);
                                    }
                                }
                            } else {
                                rt_stats.bump_resampler();
                            }
                        }
                        if written < chunk.len() {
                            underruns.fetch_add((chunk.len() - written) as u64, Ordering::Relaxed);
                            chunk[written..].fill(0.0);
                        }
                        let muted = output_muted.load(Ordering::Relaxed);
                        let gain = f32::from_bits(output_gain.load(Ordering::Relaxed));
                        for s in chunk.iter_mut() {
                            if muted {
                                *s = 0.0;
                            } else {
                                *s *= gain;
                            }
                        }
                        offset += n;
                    }
                },
                |err| eprintln!("output stream error: {err}"),
                None,
            )
            .map_err(|e| AurivoError::Stream(e.to_string()))?;

        in_stream
            .play()
            .map_err(|e| AurivoError::Stream(e.to_string()))?;
        out_stream
            .play()
            .map_err(|e| AurivoError::Stream(e.to_string()))?;

        self.input_stream = Some(in_stream);
        self.output_stream = Some(out_stream);
        self.running = true;
        self.sample_rate = sr;
        self.output_sample_rate = out_sr;
        self.channels = out_ch;
        self.input_channels = ch;
        if let Ok(mut rec) = self.recorder.lock() {
            rec.set_format(sr, 1);
        }
        Ok(())
    }

    pub fn stop(&mut self) {
        self.input_stream = None;
        self.output_stream = None;
        self.playback_stream = None;
        self.running = false;
        if let Ok(mut rec) = self.recorder.lock() {
            rec.stop();
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn input_channels(&self) -> u16 {
        self.input_channels
    }

    pub fn stream_formats(&self) -> (StreamFormat, StreamFormat) {
        (
            StreamFormat::new(self.sample_rate, self.input_channels),
            StreamFormat::new(self.output_sample_rate, self.channels),
        )
    }

    pub fn play_wav(&mut self, path: &str) -> Result<()> {
        self.playback_stream = None;
        let decoded = read_wav(path)?;
        let device = self
            .host
            .default_output_device()
            .ok_or_else(|| AurivoError::DeviceNotFound("output".into()))?;
        let cfg = device
            .default_output_config()
            .map_err(|e| AurivoError::Stream(e.to_string()))?;
        if cfg.sample_format() != cpal::SampleFormat::F32 {
            return Err(AurivoError::Stream(
                "output device does not support f32".into(),
            ));
        }
        let file_format = StreamFormat::new(decoded.sample_rate, decoded.channels);
        let device_format = StreamFormat::new(cfg.sample_rate(), cfg.channels());
        let samples = adapt_playback(&decoded.samples, file_format, device_format);
        let ring = HeapRb::<f32>::new(samples.len().max(1));
        let (mut producer, mut consumer) = ring.split();
        let _ = producer.push_slice(&samples);
        drop(producer);
        let stream = device
            .build_output_stream(
                cfg.into(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    let written = consumer.pop_slice(data);
                    data[written..].fill(0.0);
                },
                |err| eprintln!("playback stream error: {err}"),
                None,
            )
            .map_err(|e| AurivoError::Stream(e.to_string()))?;
        stream
            .play()
            .map_err(|e| AurivoError::Stream(e.to_string()))?;
        self.playback_stream = Some(stream);
        Ok(())
    }

    pub fn stop_playback(&mut self) {
        self.playback_stream = None;
    }
}
