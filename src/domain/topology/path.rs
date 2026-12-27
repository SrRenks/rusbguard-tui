//! Validated USB port path helpers and interface-code parsing.

use std::cmp::Ordering;

const MAX_PORT_PATH_LEN: usize = 64;

pub fn valid_port_path(path: &str) -> bool {
    if path.is_empty() || path.len() > MAX_PORT_PATH_LEN || !path.is_ascii() {
        return false;
    }
    if let Some(rest) = path.strip_prefix("usb") {
        return !rest.is_empty()
            && rest.len() <= 6
            && rest.bytes().all(|byte| byte.is_ascii_digit());
    }
    let Some((bus, ports)) = path.split_once('-') else {
        return false;
    };
    if !valid_numeric_component(bus) || ports.is_empty() {
        return false;
    }
    ports.split('.').all(valid_numeric_component)
}

fn valid_numeric_component(component: &str) -> bool {
    !component.is_empty()
        && component.len() <= 6
        && component.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn parent_port(path: &str) -> Option<String> {
    if !valid_port_path(path) || path.starts_with("usb") {
        return None;
    }
    if let Some((prefix, _)) = path.rsplit_once('.') {
        return Some(prefix.to_owned());
    }
    path.split_once('-').map(|(bus, _)| format!("usb{bus}"))
}

pub fn port_label(path: &str) -> Option<String> {
    if !valid_port_path(path) || path.starts_with("usb") {
        return None;
    }
    path.rsplit(['.', '-']).next().map(str::to_owned)
}

pub(super) fn path_cmp(left: &str, right: &str) -> Ordering {
    sort_key(left)
        .cmp(&sort_key(right))
        .then_with(|| left.cmp(right))
}

fn sort_key(path: &str) -> Vec<u64> {
    if let Some(rest) = path.strip_prefix("usb") {
        return vec![0, rest.parse().unwrap_or(0)];
    }
    let Some((bus, ports)) = path.split_once('-') else {
        return vec![1, 0];
    };
    let mut key = vec![1, bus.parse().unwrap_or(0)];
    key.extend(ports.split('.').map(|part| part.parse().unwrap_or(0)));
    key
}

pub(super) fn count_interface_codes(values: &[String]) -> usize {
    values
        .iter()
        .map(|value| interface_codes(value).len())
        .sum()
}

pub(super) fn interface_codes(value: &str) -> Vec<u8> {
    value
        .split_whitespace()
        .filter_map(|token| {
            let trimmed = token.trim_matches(|ch| ch == '{' || ch == '}');
            let mut parts = trimmed.split(':');
            let class = parts.next()?;
            let subclass = parts.next()?;
            let protocol = parts.next()?;
            if parts.next().is_some()
                || class.len() != 2
                || subclass.len() != 2
                || protocol.len() != 2
            {
                return None;
            }
            u8::from_str_radix(class, 16).ok()
        })
        .collect()
}
