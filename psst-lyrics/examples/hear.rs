//! Hears audio files the way Psst hears what it plays, and prints what it found.
//!
//! cargo run --release -p psst-lyrics --example hear -- song.ogg [more.ogg ...]

use std::fs::File;

use psst_lyrics::kinetic::hearing::Ear;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

fn main() {
    let mut json = Vec::new();
    for path in std::env::args().skip(1) {
        let file = File::open(&path).expect("open");
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let probed = symphonia::default::get_probe()
            .format(
                &Hint::new(),
                stream,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .expect("probe");
        let mut format = probed.format;
        let track = format.default_track().expect("track").clone();
        let mut decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .expect("decoder");
        let mut ear = Ear::default();
        let mut at = 0.0f64;
        let started = std::time::Instant::now();
        let mut audio_secs = 0.0;
        while let Ok(packet) = format.next_packet() {
            let Ok(decoded) = decoder.decode(&packet) else {
                continue;
            };
            let spec = *decoded.spec();
            let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            buf.copy_interleaved_ref(decoded);
            let ch = spec.channels.count();
            let t = std::time::Instant::now();
            ear.push(at, buf.samples(), ch, spec.rate);
            audio_secs += t.elapsed().as_secs_f64();
            at += (buf.samples().len() / ch) as f64 / spec.rate as f64;
        }
        let heard = ear.into_heard();
        let t = std::time::Instant::now();
        let hearing = heard.hear(at as f32);
        let analyse = t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        let live = heard.live((at as f32 * 0.6).max(10.0), None);
        let live_cost = t.elapsed().as_secs_f64();
        let name = path.rsplit('/').next().unwrap_or(&path).to_string();
        println!(
            "== {name} ({at:.1} s, decoded+heard in {:.2} s)",
            started.elapsed().as_secs_f64()
        );
        println!(
            "   hearing cost: {:.1} ms per second of song; whole-song analysis {:.1} ms; live {:.1} ms",
            audio_secs * 1000.0 / at,
            analyse * 1000.0,
            live_cost * 1000.0
        );
        let Some(h) = hearing else {
            println!("   (too little heard)");
            continue;
        };
        let m = &h.music;
        println!(
            "   tempo {:.2}  clarity {:.2}  beats {}  bars {}  hits {:?}",
            m.tempo,
            h.clarity,
            m.beats.len(),
            m.downbeats.len(),
            m.hits
        );
        println!(
            "   key {:?}  intro_end {:?}  feel energy {:.2} bright {:.2} punch {:.2} minor {}",
            h.key
                .map(|k| (k.name(), (k.clarity * 100.0).round() / 100.0)),
            h.intro_end,
            h.feel.energy,
            h.feel.bright,
            h.feel.punch,
            h.feel.minor
        );
        let secs: Vec<String> = h
            .sections
            .iter()
            .map(|s| format!("{:.1}-{:.1}({:+.1}dB)", s.start, s.end, s.loudness))
            .collect();
        println!("   sections {}", secs.join(" "));
        if let Some((lm, _)) = live {
            println!("   live tempo {:.2}", lm.tempo);
        }
        let beats: Vec<String> = m.beats.iter().map(|b| format!("{b:.3}")).collect();
        let strength: Vec<String> = m.strength.iter().map(|s| s.to_string()).collect();
        let downs: Vec<String> = m.downbeats.iter().map(|d| d.to_string()).collect();
        json.push(format!(
            "\"{name}\": {{\"tempo\": {}, \"beats\": [{}], \"strength\": [{}], \"downbeats\": [{}]}}",
            m.tempo,
            beats.join(","),
            strength.join(","),
            downs.join(",")
        ));
    }
    if let Ok(out) = std::env::var("HEAR_JSON") {
        std::fs::write(out, format!("{{{}}}", json.join(",\n"))).expect("write json");
    }
}
