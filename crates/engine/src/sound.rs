//! Sound files for the soundpad: read, mixed down to one channel and converted to 48 kHz.
//! Never on an audio thread.
use crate::rate::{converter, RATE};
use std::path::Path;
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error,
    formats::{probe::Hint, FormatOptions, TrackType},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

/// Ten minutes keep one sound under 58 MB in memory.
pub const MAX_SECONDS: usize = 600;
pub const EXTENSIONS: [&str; 5] = ["wav", "mp3", "ogg", "flac", "oga"];

pub fn to_i16(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

/// Peak above full scale is common in MP3: the whole sound goes down instead of clipping.
pub fn pack(samples: &[f32]) -> Vec<i16> {
    let peak = samples.iter().fold(1.0f32, |m, v| m.max(v.abs()));
    samples.iter().map(|v| to_i16(v / peak)).collect()
}

pub fn decode(path: &Path) -> Result<Vec<i16>, String> {
    let file = std::fs::File::open(path).map_err(|_| "Não consegui abrir o arquivo.")?;
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let unknown = "Formato não reconhecido. Use WAV, MP3, OGG (Vorbis) ou FLAC.";
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            MediaSourceStream::new(Box::new(file), Default::default()),
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_| unknown)?;
    let track = format.default_track(TrackType::Audio).ok_or(unknown)?;
    let id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(unknown)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|_| unknown)?;

    let mut out: Vec<f32> = Vec::new();
    let mut frame: Vec<f32> = Vec::new();
    let mut rate = 0;
    let mut convert = None;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A file cut short still plays up to the cut.
            Err(Error::IoError(_)) if !out.is_empty() => break,
            Err(_) => return Err("O arquivo está danificado.".into()),
        };
        if packet.track_id != id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            // One bad packet is a small gap, not a lost sound.
            Err(Error::DecodeError(_)) => continue,
            Err(_) => return Err("O arquivo está danificado.".into()),
        };
        let spec = buffer.spec();
        let (now, channels) = (spec.rate(), spec.channels().count());
        if channels == 0 {
            continue;
        }
        if rate == 0 {
            rate = now;
            convert = converter(rate, RATE).map_err(|_| {
                format!("Taxa de {rate} Hz não suportada. Converta para 44100 ou 48000 Hz.")
            })?;
        } else if rate != now {
            return Err("O arquivo muda de taxa no meio.".into());
        }
        buffer.copy_to_vec_interleaved(&mut frame);
        for f in frame.chunks_exact(channels) {
            let x = f.iter().sum::<f32>() / channels as f32;
            let x = if x.is_finite() {
                x.clamp(-8.0, 8.0)
            } else {
                0.0
            };
            match &mut convert {
                Some(r) => r.push(x, |y| out.push(y)),
                None => out.push(x),
            }
        }
        if out.len() > MAX_SECONDS * RATE as usize {
            return Err(format!("O som passa de {} minutos.", MAX_SECONDS / 60));
        }
    }
    if out.is_empty() {
        return Err("O arquivo não tem som.".into());
    }
    Ok(pack(&out))
}
