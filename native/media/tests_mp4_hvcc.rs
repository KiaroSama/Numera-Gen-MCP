use super::{Codec, hvcc, sample};

fn push_nal(out: &mut Vec<u8>, kind: u8, payload_len: usize, extra_byte1: u8) {
    out.push(0x80 | kind);
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&(payload_len as u16).to_be_bytes());
    let mut nal = vec![0u8; payload_len.max(2)];
    nal[0] = kind << 1;
    nal[1] = extra_byte1;
    out.extend_from_slice(&nal[..payload_len]);
}

#[test]
fn hvcc_covers_every_clause() {
    assert!(hvcc(&[0; 22]).is_err());
    let mut bad_ver = [0u8; 23];
    bad_ver[0] = 2;
    assert!(hvcc(&bad_ver).is_err());
    let mut bad_len = [0u8; 23];
    bad_len[0] = 1;
    bad_len[21] = 2;
    assert!(hvcc(&bad_len).is_err());

    // truncated array header
    let mut trunc_arr = [0u8; 23];
    trunc_arr[0] = 1;
    trunc_arr[21] = 3;
    trunc_arr[22] = 1;
    assert!(hvcc(&trunc_arr).is_err());

    // truncated parameter length
    let mut trunc_pl = trunc_arr.to_vec();
    trunc_pl.extend_from_slice(&[32, 0, 1]);
    assert!(hvcc(&trunc_pl).is_err());

    // undersized VPS / SPS / PPS / other
    for (kind, len) in [(32u8, 4usize), (33, 10), (34, 2), (39, 1)] {
        let mut buf = trunc_arr.to_vec();
        push_nal(&mut buf, kind, len, 1);
        assert!(hvcc(&buf).is_err(), "kind={kind}");
    }

    // forbidden zero bit set, wrong NAL type, zero temporal_id_plus1
    let mut bad_fzb = trunc_arr.to_vec();
    push_nal(&mut bad_fzb, 32, 6, 1);
    bad_fzb[28] |= 0x80;
    assert!(hvcc(&bad_fzb).is_err());

    let mut bad_type = trunc_arr.to_vec();
    push_nal(&mut bad_type, 32, 6, 1);
    bad_type[28] = 33 << 1;
    assert!(hvcc(&bad_type).is_err());

    let mut bad_tid = trunc_arr.to_vec();
    push_nal(&mut bad_tid, 32, 6, 0);
    assert!(hvcc(&bad_tid).is_err());

    // missing SPS/PPS (only VPS present)
    let mut only_vps = trunc_arr.to_vec();
    push_nal(&mut only_vps, 32, 6, 1);
    assert!(hvcc(&only_vps).is_err());

    // valid VPS + SPS + PPS
    let mut good = trunc_arr.to_vec();
    good[22] = 3;
    push_nal(&mut good, 32, 6, 1);
    push_nal(&mut good, 33, 15, 1);
    push_nal(&mut good, 34, 3, 1);
    assert_eq!(hvcc(&good).unwrap(), 4);

    // trailing garbage byte
    let mut trail = good.clone();
    trail.push(0);
    assert!(hvcc(&trail).is_err());
}

#[test]
fn sample_covers_jpeg_hevc_and_avc_clauses() {
    let jpeg = Codec {
        kind: *b"jpeg",
        width: 2,
        height: 2,
        nal_length: 4,
    };
    assert!(sample(b"not-a-jpeg", &jpeg, 1000).is_err());

    let hevc = Codec {
        kind: *b"hvc1",
        width: 64,
        height: 64,
        nal_length: 2,
    };
    assert!(sample(&[0], &hevc, 1000).is_err());
    assert!(sample(&[0, 10, 0, 1, 0], &hevc, 1000).is_err());
    assert!(sample(&[0, 3, 0x80, 1, 0], &hevc, 1000).is_err());
    assert!(sample(&[0, 3, 2, 0, 0], &hevc, 1000).is_err());
    assert!(sample(&[0, 2, 2, 1], &hevc, 1000).is_err());
    assert!(sample(&[0, 2, 36 << 1, 1], &hevc, 1000).is_err());
    assert!(sample(&[0, 3, 1 << 1, 1, 0], &hevc, 1000).is_ok());

    let avc = Codec {
        kind: *b"avc1",
        width: 64,
        height: 64,
        nal_length: 2,
    };
    assert!(sample(&[0, 2, 0, 0], &avc, 1000).is_err());
    assert!(sample(&[0, 2, 24, 0], &avc, 1000).is_err());
    assert!(sample(&[0, 1, 5], &avc, 1000).is_err());
    assert!(sample(&[0, 1, 10], &avc, 1000).is_err());
    assert!(sample(&[0, 2, 5, 0], &avc, 1000).is_ok());
}
