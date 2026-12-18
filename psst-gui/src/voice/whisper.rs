//! The worker: the speech model, fetched once, and what it makes out of each song.

use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use psst_lyrics::{
    align::{self, HeardWord},
    LyricLine, LyricsPayload, LyricsStatus,
};
use sha2::{Digest, Sha256};
use whisper_rs::{
    DtwMode, DtwModelPreset, DtwParameters, FullParams, SamplingStrategy, WhisperContext,
    WhisperContextParameters,
};

use super::{stretches, tape, Job, Timing, Worker, TIMING_FILE};
use crate::data::Track;

/// Whisper's English base model, quantised: small and quick, and it knows sung English well
/// enough to place the words of lyrics it is told to expect.
const MODEL_FILE: &str = "ggml-base.en-q5_1.bin";
const MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en-q5_1.bin";
const MODEL_BYTES: u64 = 59_721_011;
const MODEL_SHA256: &str = "4baf70dd0d7c4247ba2b81fafd9c01005ac77c2f9ef064e00dcf195d0e2fdd2f";

/// The model is let go after this long with nothing to do.
const IDLE: Duration = Duration::from_secs(90);

pub fn run(
    models: PathBuf,
    proxy: Option<String>,
    jobs: Receiver<Job>,
    done: Sender<Arc<Track>>,
    worker: &Arc<Worker>,
) {
    crate::platform::background_thread();
    whisper_rs::install_logging_hooks();
    let mut model: Option<WhisperContext> = None;
    loop {
        if worker.stop.load(Ordering::Relaxed) {
            return;
        }
        let job = if model.is_some() {
            match jobs.recv_timeout(IDLE) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    model = None;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match jobs.recv() {
                Ok(job) => job,
                Err(_) => return,
            }
        };
        let started = Instant::now();
        worker.busy.store(true, Ordering::Relaxed);
        let timed = time_song(&models, proxy.as_deref(), &mut model, &job, worker);
        worker.busy.store(false, Ordering::Relaxed);
        if worker.stop.load(Ordering::Relaxed) {
            return;
        }
        match timed {
            Ok(Some(timing)) if timing.matched > 0 => {
                log::info!(
                    "voice: timed {} from its vocals in {:.0} s: {} of {} words heard",
                    job.track.name,
                    started.elapsed().as_secs_f32(),
                    timing.matched,
                    timing.total
                );
                let _ = done.send(job.track);
            }
            Ok(_) => {}
            Err(err) => log::warn!("voice: could not time {}: {err}", job.track.name),
        }
    }
}

/// Times one song's lyrics from its tape, unless that was done. A song that can't be timed
/// is kept as it is, and noted so that it isn't tried again every time it plays.
fn time_song(
    models: &Path,
    proxy: Option<&str>,
    model: &mut Option<WhisperContext>,
    job: &Job,
    worker: &Arc<Worker>,
) -> Result<Option<Timing>, String> {
    let bytes = fs::read(job.folder.join("lyrics.json")).map_err(|e| e.to_string())?;
    let lyrics: LyricsPayload = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if Timing::load(&job.folder, &lyrics.lines).is_some() {
        return Ok(None);
    }
    let as_is = || Timing {
        texts: lyrics.lines.iter().map(|l| l.text.clone()).collect(),
        lines: lyrics.lines.clone(),
        matched: 0,
        total: 0,
    };
    if lyrics.status != LyricsStatus::Synced || lyrics.lines.is_empty() {
        return save(&job.folder, as_is()).map(Some);
    }
    if !super::sounds_english(&lyrics.lines) {
        log::info!("voice: {} isn't sung in English, left as it is", job.track.name);
        return save(&job.folder, as_is()).map(Some);
    }
    if model.is_none() {
        *model = Some(load(&fetch_model(models, proxy, worker)?, DtwModelPreset::BaseEn)?);
    }
    let Some(ctx) = model.as_ref() else {
        return Ok(None);
    };
    let heard = hear(ctx, &job.tape, &lyrics.lines, Some(worker))?;
    let Some(aligned) = align::align(&lyrics.lines, &heard) else {
        log::info!(
            "voice: too little of {} was made out to time it ({} words)",
            job.track.name,
            heard.len()
        );
        return save(&job.folder, as_is()).map(Some);
    };
    let timing = Timing {
        texts: lyrics.lines.iter().map(|l| l.text.clone()).collect(),
        lines: aligned.lines,
        matched: aligned.matched,
        total: aligned.total,
    };
    save(&job.folder, timing).map(Some)
}

fn save(folder: &Path, timing: Timing) -> Result<Timing, String> {
    let json = serde_json::to_vec(&timing).map_err(|e| e.to_string())?;
    let tmp = folder.join("timing.json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, folder.join(TIMING_FILE)).map_err(|e| e.to_string())?;
    Ok(timing)
}

/// The speech model, set to time each token by where its sound is.
fn load(path: &Path, preset: DtwModelPreset) -> Result<WhisperContext, String> {
    let mut params = WhisperContextParameters::default();
    params.dtw_parameters(DtwParameters {
        mode: DtwMode::ModelPreset {
            model_preset: preset,
        },
        ..Default::default()
    });
    let path = path.to_str().ok_or("the model's path isn't text")?;
    WhisperContext::new_with_params(path, params).map_err(|e| e.to_string())
}

/// Every word Whisper makes out of the song where lyrics are sung, at its song time.
fn hear(
    ctx: &WhisperContext,
    tape: &[f32],
    lines: &[LyricLine],
    worker: Option<&Arc<Worker>>,
) -> Result<Vec<HeardWord>, String> {
    let length = tape.len() as f32 / tape::RATE as f32;
    hear_stretches(ctx, tape, &stretches(lines, length), 1, worker)
}

/// Every word Whisper makes out of each stretch `(from, to, lines before)`.
fn hear_stretches(
    ctx: &WhisperContext,
    tape: &[f32],
    stretches: &[(f32, f32, String)],
    threads: i32,
    worker: Option<&Arc<Worker>>,
) -> Result<Vec<HeardWord>, String> {
    let rate = tape::RATE as f32;
    let mut state = ctx.create_state().map_err(|e| e.to_string())?;
    let special = ctx.token_eot();
    let mut words: Vec<HeardWord> = Vec::new();
    for (from, to, before) in stretches {
        if worker.is_some_and(|w| w.stop.load(Ordering::Relaxed)) {
            return Err("the app is closing".into());
        }
        let (from, to) = (*from, *to);
        let a = (from * rate) as usize;
        let b = ((to * rate) as usize).min(tape.len());
        let Some(samples) = levelled(&tape[a..b]) else {
            continue;
        };
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(threads);
        params.set_language(Some("en"));
        params.set_token_timestamps(true);
        params.set_no_context(true);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_temperature_inc(0.0);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_special(false);
        params.set_print_timestamps(false);
        if let Some(worker) = worker {
            let worker = worker.clone();
            params.set_abort_callback_safe(move || worker.stop.load(Ordering::Relaxed));
        }
        // The lines sung just before steer it toward the song's words.
        let hint: String = before.chars().filter(|c| *c != '\0').take(600).collect();
        if !hint.is_empty() {
            params.set_initial_prompt(&hint);
        }
        state.full(params, &samples).map_err(|e| e.to_string())?;
        let before = words.len();
        for segment in state.as_iter() {
            for k in 0..segment.n_tokens() {
                let Some(token) = segment.get_token(k) else {
                    continue;
                };
                if token.token_id() >= special {
                    continue;
                }
                let Ok(text) = token.to_str_lossy() else {
                    continue;
                };
                let data = token.token_data();
                let start = if data.t_dtw >= 0 { data.t_dtw } else { data.t0 };
                let start = from + start as f32 / 100.0;
                let end = from + data.t1.max(0) as f32 / 100.0;
                let opens = text.starts_with(' ') || words.len() == before;
                match words.last_mut() {
                    Some(word) if !opens => {
                        word.text.push_str(&text);
                        word.end = word.end.max(end);
                    }
                    _ => words.push(HeardWord {
                        text: text.trim().to_string(),
                        start,
                        end: end.max(start),
                    }),
                }
            }
        }
    }
    words.retain(|w| !align::normalize(&w.text).is_empty());
    Ok(words)
}

/// The stretch at a level Whisper hears well, or `None` where nothing was heard: the tape
/// follows the player's volume.
fn levelled(samples: &[f32]) -> Option<Vec<f32>> {
    let mut peaks: Vec<f32> = samples.iter().step_by(8).map(|s| s.abs()).collect();
    if peaks.is_empty() {
        return None;
    }
    let k = (peaks.len() as f32 * 0.999) as usize;
    let k = k.min(peaks.len() - 1);
    let (_, loud, _) = peaks.select_nth_unstable_by(k, |a, b| a.total_cmp(b));
    let loud = *loud;
    if loud < 1e-4 {
        return None;
    }
    let gain = (0.7 / loud).clamp(0.5, 60.0);
    Some(samples.iter().map(|s| (s * gain).clamp(-1.0, 1.0)).collect())
}

/// The speech model, fetched the first time and checked before it is used.
fn fetch_model(models: &Path, proxy: Option<&str>, worker: &Worker) -> Result<PathBuf, String> {
    let path = models.join(MODEL_FILE);
    if fs::metadata(&path).is_ok_and(|m| m.len() == MODEL_BYTES) {
        return Ok(path);
    }
    fs::create_dir_all(models).map_err(|e| e.to_string())?;
    log::info!("voice: fetching the speech model ({} MB)", MODEL_BYTES / 1_000_000);
    let mut config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(1_800)));
    if let Some(proxy) = proxy {
        config = config.proxy(ureq::Proxy::new(proxy).ok());
    }
    let agent: ureq::Agent = config.build().into();
    let response = agent.get(MODEL_URL).call().map_err(|e| e.to_string())?;
    let mut body = response.into_body().into_reader();
    let part = models.join(format!("{MODEL_FILE}.part"));
    let mut file = fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut total = 0u64;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        if worker.stop.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(&part);
            return Err("the app is closing".into());
        }
        let n = body.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MODEL_BYTES {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if total != MODEL_BYTES || digest != MODEL_SHA256 {
        let _ = fs::remove_file(&part);
        return Err(format!("the speech model didn't download whole ({total} bytes)"));
    }
    fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song_tape() -> (Vec<f32>, f32) {
        let song = fs::read(std::env::var("PSST_WHISPER_SONG").expect("PSST_WHISPER_SONG")).unwrap();
        let floats: Vec<f32> = song
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let duration = floats.len() as f32 / 2.0 / 48_000.0;
        let mut tape = tape::Tape::new(duration);
        for (i, packet) in floats.chunks(960).enumerate() {
            tape.push(i as f64 * 480.0 / 48_000.0, packet, 2, 48_000);
        }
        (tape.into_samples(), duration)
    }

    fn stats(mut e: Vec<f32>) -> String {
        e.sort_by(f32::total_cmp);
        let n = e.len().max(1);
        let within = |s: f32| e.iter().filter(|x| **x <= s).count() as f32 / n as f32 * 100.0;
        format!(
            "median {:.0} ms, p90 {:.0} ms, {:.0}% within 100 ms, {:.0}% within 250 ms",
            e.get(n / 2).copied().unwrap_or(0.0) * 1000.0,
            e.get(n * 9 / 10).copied().unwrap_or(0.0) * 1000.0,
            within(0.1),
            within(0.25)
        )
    }

    /// How well a real song's lines come back to where they were sung. Whisper's larger
    /// English model hears the song first; its words, grouped into lines whose starts are
    /// thrown off by up to 1.2 s, stand in for synced lyrics, and the base model times them
    /// as a song would be, with each kind of hint. Prints numbers only, never words:
    ///
    /// PSST_WHISPER_MODEL=base.en.bin PSST_WHISPER_REFERENCE=small.en.bin \
    /// PSST_WHISPER_SONG=song.f32 (raw 48 kHz stereo floats) \
    ///     cargo test --release -p psst-gui real_song -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_song() {
        let (tape, duration) = song_tape();
        let reference_model = std::env::var("PSST_WHISPER_REFERENCE").expect("PSST_WHISPER_REFERENCE");
        let reference = {
            let ctx = load(Path::new(&reference_model), DtwModelPreset::SmallEn).unwrap();
            let chunks: Vec<(f32, f32, String)> = (0..)
                .map(|k| (k as f32 * 28.0, (k as f32 * 28.0 + 28.0).min(duration), String::new()))
                .take_while(|c| c.0 < duration - 1.0)
                .collect();
            hear_stretches(&ctx, &tape, &chunks, 4, None).unwrap()
        };
        println!("reference: {} words", reference.len());

        // Lines of up to eight words, broken at pauses.
        let mut groups: Vec<Vec<&HeardWord>> = Vec::new();
        for (i, w) in reference.iter().enumerate() {
            let pause = i > 0 && w.start - reference[i - 1].end > 0.45;
            if groups.is_empty() || pause || groups.last().unwrap().len() >= 8 {
                groups.push(Vec::new());
            }
            groups.last_mut().unwrap().push(w);
        }
        let truth: Vec<f32> = groups.iter().map(|g| g[0].start).collect();
        let mut lines: Vec<LyricLine> = Vec::new();
        let mut last = 0u64;
        for (i, g) in groups.iter().enumerate() {
            let off = ((i * 7919) % 25) as f32 / 10.0 - 1.2;
            let ms = ((g[0].start + off).max(0.0) * 1000.0) as u64;
            let ms = ms.max(last + 50);
            last = ms;
            lines.push(LyricLine {
                start_ms: ms,
                end_ms: 0,
                text: g.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "),
                words: Vec::new(),
            });
        }
        let before: Vec<f32> = lines
            .iter()
            .zip(&truth)
            .map(|(l, t)| (l.start_ms as f32 / 1000.0 - t).abs())
            .collect();
        println!("{} lines; starts as given: {}", lines.len(), stats(before));

        let ctx = load(Path::new(&std::env::var("PSST_WHISPER_MODEL").unwrap()), DtwModelPreset::BaseEn).unwrap();
        let plan = stretches(&lines, duration);
        let kinds: Vec<(&str, Vec<(f32, f32, String)>)> = vec![
            ("no hint", plan.iter().map(|(a, b, _)| (*a, *b, String::new())).collect()),
            ("as timed", plan.clone()),
        ];
        for (name, stretches) in kinds {
            let started = Instant::now();
            let heard = hear_stretches(&ctx, &tape, &stretches, 4, None).unwrap();
            let took = started.elapsed().as_secs_f32();
            let Some(aligned) = align::align(&lines, &heard) else {
                println!("{name}: {} words heard in {took:.1} s, not aligned", heard.len());
                continue;
            };
            let after: Vec<f32> = aligned
                .lines
                .iter()
                .zip(&truth)
                .map(|(l, t)| (l.start_ms as f32 / 1000.0 - t).abs())
                .collect();
            let mut words = Vec::new();
            for (line, g) in aligned.lines.iter().zip(&groups) {
                for (at, w) in line.words.iter().zip(g) {
                    if let Some(ms) = at {
                        words.push((*ms as f32 / 1000.0 - w.start).abs());
                    }
                }
            }
            println!(
                "{name}: {} words heard in {took:.1} s, {} of {} matched",
                heard.len(),
                aligned.matched,
                aligned.total
            );
            println!("    line starts: {}", stats(after));
            println!("    word times:  {}", stats(words));
        }
    }
}
