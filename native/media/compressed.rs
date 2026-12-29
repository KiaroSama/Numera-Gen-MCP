//! Decode bounded audio to validate it. Storage still receives the original compressed bytes.
use crate::error::Result;
use serde_json::{Value, json};
use std::io::Cursor;
use symphonia::core::{
    codecs::audio::{
        AudioDecoderOptions,
        well_known::{CODEC_ID_FLAC, CODEC_ID_MP3},
    },
    formats::{FormatOptions, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

pub(super) fn inspect_ogg_opus(bytes: &[u8]) -> Result<(&'static str, &'static str, Value)> {
    let invalid = || super::invalid("Expected a valid Ogg/Opus audio stream (RFC 7845).");
    if bytes.len() < 47 || !bytes.starts_with(b"OggS") {
        return Err(invalid());
    }
    let page_segments = usize::from(bytes[26]);
    let header_end = 27usize
        .checked_add(page_segments)
        .filter(|e| *e < bytes.len())
        .ok_or_else(invalid)?;
    let body = &bytes[header_end..];
    if body.len() < 19 || !body.starts_with(b"OpusHead") {
        return Err(invalid());
    }
    let version = body[8];
    let channels = body[9];
    let input_sample_rate = u32::from_le_bytes([body[12], body[13], body[14], body[15]]);
    if version != 1 || !(1..=8).contains(&channels) {
        return Err(invalid());
    }
    if !bytes[header_end + 19..].windows(4).any(|w| w == b"OggS") {
        return Err(invalid());
    }
    Ok((
        "audio/ogg",
        "opus",
        json!({
            "sample_rate": 48_000u32,
            "input_sample_rate": input_sample_rate,
            "channels": channels,
            "encoding": "opus",
            "validation": "header"
        }),
    ))
}

pub(super) fn inspect(bytes: &[u8]) -> Result<(&'static str, &'static str, Value)> {
    if bytes.starts_with(b"OggS") {
        return inspect_ogg_opus(bytes);
    }
    let invalid = || {
        super::invalid("Expected a complete MP3, FLAC, or Ogg/Opus stream with valid audio frames.")
    };
    let flac = bytes.starts_with(b"fLaC");
    if !flac && !bytes.starts_with(b"ID3") && !matches!(bytes,[0xff,b,..] if b&0xe0==0xe0) {
        return Err(invalid());
    }
    let (codec, mime, extension) = if flac {
        (CODEC_ID_FLAC, "audio/flac", "flac")
    } else {
        (CODEC_ID_MP3, "audio/mpeg", "mp3")
    };
    let stream =
        MediaSourceStream::new(Box::new(Cursor::new(bytes.to_owned())), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(extension);
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_| invalid())?;
    let track = format.default_track(TrackType::Audio).ok_or_else(invalid)?;
    let id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|c| c.audio())
        .filter(|a| a.codec == codec)
        .ok_or_else(invalid)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|_| invalid())?;
    let mut frames = 0u64;
    let mut spec = None;
    while let Some(packet) = format.next_packet().map_err(|_| invalid())? {
        if packet.track_id != id {
            return Err(invalid());
        }
        let chunk = decoder.decode(&packet).map_err(|_| invalid())?;
        let rate = chunk.spec().rate();
        let channels = chunk.spec().channels().count();
        if !(1..=384000).contains(&rate)
            || !(1..=8).contains(&channels)
            || spec.is_some_and(|s| s != (rate, channels))
        {
            return Err(invalid());
        }
        spec = Some((rate, channels));
        frames = frames
            .checked_add(chunk.frames() as u64)
            .ok_or_else(invalid)?;
        if frames > u64::from(rate) * 7200 || frames.saturating_mul(channels as u64) > 700_000_000 {
            return Err(super::invalid(
                "Decoded audio exceeds the local safety limit.",
            ));
        }
    }
    let (rate, channels) = spec.filter(|_| frames > 0).ok_or_else(invalid)?;
    Ok((
        mime,
        extension,
        json!({"sample_rate":rate,"channels":channels,"sample_count":frames,
        "duration_ms":frames*1000/u64::from(rate),"encoding":extension,"validation":"decoded"}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    // Two 90 ms synthetic sine waves. No provider request or user audio.
    #[test]
    fn validates_mp3_and_flac_without_trusting_a_declared_type() -> Result<()> {
        for (data, expected) in [
            (
                "SUQzBAAAAAAACgAAAAAAAAAAAAD/81jAAAAAAAAAAAAASW5mbwAAAA8AAAAFAAAC0ABmZmZmZmZmZmZmZmZmZmZmZmZmjIyMjIyMjIyMjIyMjIyMjIyMjIyzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs9nZ2dnZ2dnZ2dnZ2dnZ2dnZ2dnZ//////////////////////////8AAAAATGF2ZiBsYW1lAAAAAAAAAAAAAAAAJANgAAAAAAAAAtD+viY7AAAAAAAAAAAAAAD/8zjEABO4Zow/TxgAC9bbtwr1er1er1ezv36sTiGKhrLeJuJuOMhBoGghisZHgIA+D4Pn8o7Ln+UdOdPnOX85y/u6fdlATB8+sPggGJQBg++TBA5l393Lg+D4PoARFIwGBAIBAIAAAA0pYb//8zjEEBkpjq2/maAC/99pT936VI01DBQw+nWRB6YEQoXMiFQMUxBQWTgGIiBb0aizhQQoIhv+OaOaTRFiLf+TI5o5pNEWIt/+Yl0mTIvF4x//y6XUjIyRBVn+WCoKiIKgrf///+GABgk3mBT/8zjEChWgcigBn+gAoA55gKAJiYJGQHmQHlTxhOQH6atcCchYg4MPlKbzadiDVABgMHZk/4JiALIqARuYKBrCAAkHnu/XYpSv/s0d///17dX/TQtv3Nb6FrXDbNmK1dZxRWMu1M7LPnMixhj/8zjEEhjpXpABm5AAUmLAXIkCBkDQDxxBIW0gRucagwnUZoiJBUlq2axFjUipeNatTfJ0vGpdLyOrV/LpkiXUkTX/LAqHAWAP/lgCHAWAIcO//w4CwBDgbAJo7//80lRSKYEQaJkxSilLf/L/8zjEDRWYucQByTAA0sCQabIQRJSwWUDBVkQCicDYclppGWJYDRUNCIBHgVGBwGioaESngqMPEVhoRKeJRh4is6IsSqPVnSyolns6Wys9uT/cW0T24tVMQU1FMy4xMDBVVVVVVVVVVVVVVVU=",
                "audio/mpeg",
            ),
            (
                "ZkxhQwAAACIEAAQAAADNAAFtA+gA8AAABaDX3BcB8PRw9/KR1PpJAPhfhAAADgYAAABmZm1wZWcAAAAA//ilCACqTgAAAsAFawftCjIMKg3FDvbmKYzIFfGoJGfTgNN/1n8bgAEsKTQKZQKYSmQiZMlJM58yhKZhoUM5MKGcw58k8w5CIZknChhSclCk0JSUJmEQmZhnhSZMkIhmQ84TMkoVDlIWEochEMwiGWGaBnOHmTJJmFhmUhQpk5QpkykySeSZSaBTPJQpQ5OFDkLDhZlAszKZJQ5zoFM0kyWZ4UIUmGhLCk0CmUCmEpkImTJSTOfMoSmYaFDOTChnMOfJPMOQiGZJwoYUnJQpNCUlCZhEJmYZ4UmTJCIZkPOEzJKFQ5SFhKHIRDMIhlhmgZzh5kySZhYZlIUKZOUKZMpMknkmUmgUzyUKUOThQ5Cw4WZQLMymSUOc6BTNJMlmeFCFJhoSwpNAplAphKZCJkyUkznzKEpmGhQzkwoZzDnyTzDkIhmScKGFJyUKTQlJQmYRCZmGeFJkyQiGZDzhMyShUOUhYShyEQzCWb7/+HUIAQGfXUwNgQ7HD5wP+w/fD0oOQeYyuYPkpgNViGRgWD+DgBi4TE1aLWWWkpZYRipRZLEYmVJYmWVFi1JKUpRMtYQwmLWVExMIySUTCaRMlImSlhGVFkyyiYRipKUIxZcpatKUoRhWVFoVImKoRhGIwQxMWlkmJikVlFllUosjCaUsuJhMWlRMWWlkylUpSliyiMEYmUWliYjC6liMVYuVi5RGFpZYstYjCaVKTCZZKUUipSkwjRaWU0rE0kwjCYQwTEyouExNAKRZ",
                "audio/flac",
            ),
        ] {
            let sample = STANDARD.decode(data).unwrap();
            let (mime, _, meta) = inspect(&sample)?;
            assert_eq!(mime, expected);
            assert_eq!(meta["sample_rate"], 16000);
            assert_eq!(meta["channels"], 1);
            assert!(meta["sample_count"].as_u64().unwrap() > 0);
            assert!(inspect(&sample[..9]).is_err());
        }
        assert!(inspect(b"not a track").is_err());
        let mut ogg = vec![0u8; 64];
        ogg[0..4].copy_from_slice(b"OggS");
        ogg[26] = 1;
        ogg[27] = 19;
        ogg[28..36].copy_from_slice(b"OpusHead");
        ogg[36] = 1; // version
        ogg[37] = 2; // channels
        ogg[40..44].copy_from_slice(&24_000u32.to_le_bytes());
        ogg[47..51].copy_from_slice(b"OggS");
        let (mime, ext, meta) = inspect(&ogg)?;
        assert_eq!(mime, "audio/ogg");
        assert_eq!(ext, "opus");
        assert_eq!(meta["channels"], 2);
        assert_eq!(meta["input_sample_rate"], 24_000);
        let mut bad_ogg = ogg.clone();
        bad_ogg[36] = 9;
        assert!(inspect(&bad_ogg).is_err());
        Ok(())
    }
}
