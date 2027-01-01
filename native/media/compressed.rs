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

// Ogg uses the non-reflected CRC-32 polynomial (RFC 3533).
const fn ogg_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < table.len() {
        let mut crc = (i as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc << 1)
                ^ if crc & 0x8000_0000 != 0 {
                    0x04c1_1db7
                } else {
                    0
                };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

fn ogg_crc(page: &[u8]) -> u32 {
    const TABLE: [u32; 256] = ogg_crc_table();
    let mut crc = 0u32;
    for (i, byte) in page.iter().enumerate() {
        let byte = if (22..26).contains(&i) { 0 } else { *byte };
        crc = (crc << 8) ^ TABLE[((crc >> 24) as u8 ^ byte) as usize];
    }
    crc
}

pub(super) fn inspect_ogg_opus(bytes: &[u8]) -> Result<(&'static str, &'static str, Value)> {
    let invalid = || super::invalid("Expected a valid complete Ogg/Opus audio stream (RFC 7845).");
    let mut offset = 0;
    let mut serial = None;
    let mut sequence = 0u32;
    let mut packet_count = 0usize;
    let mut continued = false;
    let mut eos = false;
    let mut channels = 0;
    let mut input_sample_rate = 0;
    while offset < bytes.len() {
        let remaining = &bytes[offset..];
        if remaining.len() < 27 || !remaining.starts_with(b"OggS") || remaining[4] != 0 || eos {
            return Err(invalid());
        }
        let flags = remaining[5];
        let stream = &remaining[14..18];
        let current_sequence = u32::from_le_bytes(remaining[18..22].try_into().unwrap());
        let lacing = remaining
            .get(27..27 + usize::from(remaining[26]))
            .ok_or_else(invalid)?;
        let body_start = 27 + lacing.len();
        let body_size: usize = lacing.iter().map(|&n| usize::from(n)).sum();
        let page = remaining
            .get(..body_start + body_size)
            .ok_or_else(invalid)?;
        let stored_crc = u32::from_le_bytes(page[22..26].try_into().unwrap());
        if flags & !7 != 0
            || (flags & 1 != 0) != continued
            || current_sequence != sequence
            || ogg_crc(page) != stored_crc
        {
            return Err(invalid());
        }
        if offset == 0 {
            serial = Some(stream);
            // Identification header is the sole packet on the first page.
            if flags != 2 || lacing.len() != 1 || lacing[0] == 255 {
                return Err(invalid());
            }
            let head = &page[body_start..];
            if head.len() < 19 || !head.starts_with(b"OpusHead") {
                return Err(invalid());
            }
            channels = head[9];
            input_sample_rate = u32::from_le_bytes(head[12..16].try_into().unwrap());
            if head[8] != 1 || !(1..=8).contains(&channels) {
                return Err(invalid());
            }
        } else if serial != Some(stream) || flags & 2 != 0 {
            return Err(invalid());
        }
        let mut cursor = body_start;
        for &size in lacing {
            let size = usize::from(size);
            if packet_count == 1
                && !continued
                && !page[cursor..cursor + size].starts_with(b"OpusTags")
            {
                return Err(invalid());
            }
            if size == 0 && !continued {
                return Err(invalid());
            }
            continued = size == 255;
            if !continued {
                packet_count += 1;
            }
            cursor += size;
        }
        eos = flags & 4 != 0;
        if eos && continued {
            return Err(invalid());
        }
        offset += page.len();
        sequence = sequence.wrapping_add(1);
    }
    // At least identification, comments and one complete audio packet.
    if !eos || packet_count < 3 || continued {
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
        // A magic substring in a truncated second page is not an Ogg stream.
        let mut fake = vec![0u8; 64];
        fake[0..4].copy_from_slice(b"OggS");
        fake[26] = 1;
        fake[27] = 19;
        fake[28..36].copy_from_slice(b"OpusHead");
        fake[36] = 1;
        fake[37] = 2;
        fake[47..51].copy_from_slice(b"OggS");
        assert!(inspect(&fake).is_err());

        fn page(flags: u8, sequence: u32, packet: &[u8]) -> Vec<u8> {
            let mut page = vec![0u8; 28];
            page[..4].copy_from_slice(b"OggS");
            page[5] = flags;
            if flags & 4 != 0 {
                page[6..14].copy_from_slice(&960u64.to_le_bytes());
            }
            page[14..18].copy_from_slice(&1u32.to_le_bytes());
            page[18..22].copy_from_slice(&sequence.to_le_bytes());
            page[26] = 1;
            page[27] = packet.len() as u8;
            page.extend_from_slice(packet);
            let crc = ogg_crc(&page);
            page[22..26].copy_from_slice(&crc.to_le_bytes());
            page
        }
        let mut head = b"OpusHead".to_vec();
        head.extend_from_slice(&[1, 2, 0, 0]);
        head.extend_from_slice(&24_000u32.to_le_bytes());
        head.extend_from_slice(&[0, 0, 0]);
        let mut tags = b"OpusTags".to_vec();
        tags.extend_from_slice(&[0; 8]); // Empty vendor and comment list.
        let mut ogg = page(2, 0, &head);
        ogg.extend(page(0, 1, &tags));
        let headers_only = ogg.clone();
        ogg.extend(page(4, 2, &[0xf8, 0xff, 0xfe]));
        let (mime, ext, meta) = inspect(&ogg)?;
        assert_eq!(mime, "audio/ogg");
        assert_eq!(ext, "opus");
        assert_eq!(meta["channels"], 2);
        assert_eq!(meta["input_sample_rate"], 24_000);
        assert!(inspect(&headers_only).is_err());
        assert!(inspect(&ogg[..ogg.len() - 1]).is_err());
        let mut bad_crc = ogg.clone();
        *bad_crc.last_mut().unwrap() ^= 1;
        assert!(inspect(&bad_crc).is_err());
        let mut bad_sequence = headers_only;
        bad_sequence.extend(page(4, 3, &[0xf8, 0xff, 0xfe]));
        assert!(inspect(&bad_sequence).is_err());
        let mut bad_tags = page(2, 0, &head);
        bad_tags.extend(page(0, 1, b"not tags"));
        bad_tags.extend(page(4, 2, &[0xf8, 0xff, 0xfe]));
        assert!(inspect(&bad_tags).is_err());
        Ok(())
    }
}
