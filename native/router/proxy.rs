//! Proxy family detection from OmniRoute d0bc2234. See THIRD_PARTY_NOTICES.md.
#![forbid(unsafe_code)]

pub fn strip_ipv6_brackets(host: String) -> Result<String, String> {
    if host.starts_with('[') && host.ends_with(']') {
        return Ok(host[1..host.len() - 1].to_owned());
    }
    Ok(host)
}

pub fn detect_ip_literal_family(host: String) -> Result<serde_json::Value, String> {
    use std::net::{Ipv4Addr, Ipv6Addr};
    let bare = strip_ipv6_brackets(host)?;
    if bare.parse::<Ipv4Addr>().is_ok() {
        return Ok(4.into());
    }
    // Node accepts IPv6 scope identifiers after a single percent sign.
    let (address, valid) = bare
        .split_once('%')
        .map_or((bare.as_str(), true), |(address, zone)| {
            (
                address,
                !zone.is_empty()
                    && zone
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b':')),
            )
        });
    Ok(if valid && address.parse::<Ipv6Addr>().is_ok() {
        6.into()
    } else {
        serde_json::Value::Null
    })
}

pub fn parse_proxy_family(value: serde_json::Value) -> Result<String, String> {
    Ok(value
        .as_str()
        .filter(|family| matches!(*family, "ipv4" | "ipv6"))
        .unwrap_or("auto")
        .to_owned())
}
