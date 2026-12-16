use super::*;

pub(super) fn sample_memory(renderer: &Renderer) -> Memory {
    let (heap, heap_total) = if opensh_memtrack::installed() {
        let r = opensh_memtrack::report();
        let mut by: Vec<(&'static str, usize)> = opensh_memtrack::Tag::ALL
            .iter()
            .map(|&t| (t.name(), r.bytes(t)))
            .collect();
        let total = by.iter().map(|b| b.1).sum();
        by.sort_by_key(|b| std::cmp::Reverse(b.1));
        by.truncate(HEAP_LINES);
        (by, Some(total))
    } else {
        (Vec::new(), None)
    };
    Memory {
        private: opensh_memtrack::private_bytes(),
        gpu: renderer.gpu_memory(),
        heap,
        heap_total,
    }
}

pub(super) fn mb(bytes: u64) -> String {
    format!("{:.0}", bytes as f64 / 1e6)
}

pub(super) fn opt_mb(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| "-".into(), mb)
}

/// A name cut to 8 characters.
pub(super) fn short(name: &str) -> &str {
    name.get(..8).unwrap_or(name)
}

/// A count with a k/M suffix.
pub(super) fn count(n: u64) -> String {
    match n {
        0..10_000 => n.to_string(),
        10_000..10_000_000 => format!("{}k", n / 1000),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}
