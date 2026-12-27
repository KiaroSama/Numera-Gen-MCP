//! Generator-only route planning. Network calls belong to the provider adapters.
pub mod brand;
pub mod catalog;
pub mod cloudflare_relay;
pub mod fal_path;
pub mod handoff;
pub mod import_models;
pub mod plan;
pub mod probe;
pub mod proxy;
pub mod storage;
pub mod usage;
pub mod usage_report;
pub mod wire;

pub(crate) fn proxy_binding(
    proxy: &crate::compat::value::Value,
) -> crate::error::Result<Option<std::net::IpAddr>> {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    let invalid = || {
        crate::error::NumeraError::new(
            "invalid_configuration",
            "Proxy address and IP family do not match.",
        )
    };
    let family = proxy::parse_proxy_family(proxy["family"].to_serde()?).map_err(|_| invalid())?;
    let binding = match family.as_str() {
        "ipv4" => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        "ipv6" => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        _ => return Ok(None),
    };
    let url = url::Url::parse(proxy["url"].as_str().ok_or_else(invalid)?).map_err(|_| invalid())?;
    let host = url.host_str().ok_or_else(invalid)?;
    let literal = proxy::detect_ip_literal_family(host.to_owned()).map_err(|_| invalid())?;
    if literal
        .as_i64()
        .is_some_and(|version| (version == 4) != binding.is_ipv4())
    {
        return Err(invalid());
    }
    Ok(Some(binding))
}

/// Restore integer-valued JavaScript numbers at typed API boundaries. Keep the legacy
/// JSON adapter's binary64 behavior for its existing consumers and receipt hashes.
pub fn typed(value: &crate::compat::value::Value) -> crate::error::Result<serde_json::Value> {
    use serde_json::Value;
    let mut raw = value.to_serde()?;
    let mut stack = vec![&mut raw];
    while let Some(v) = stack.pop() {
        match v {
            Value::Array(items) => stack.extend(items.iter_mut()),
            Value::Object(map) => stack.extend(map.values_mut()),
            Value::Number(n) => {
                if let Some(f) = n.as_f64()
                    && f.fract() == 0.0
                    && f.abs() <= 9_007_199_254_740_991.0
                    && !(f == 0. && f.is_sign_negative())
                {
                    *n = (f as i64).into();
                }
            }
            _ => {}
        }
    }
    Ok(raw)
}
