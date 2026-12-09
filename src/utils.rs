//! Small helpers shared by several parts of the interface.

/// Shortens `text` to at most `max` characters, ending in … when cut.
pub fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut short: String = text.chars().take(max.saturating_sub(1)).collect();
    short.push('…');
    short
}

/// Moves the item at `from` to `to`, keeping `active` on the same item.
pub fn move_item<T>(items: &mut Vec<T>, active: &mut usize, from: usize, to: usize) {
    if from >= items.len() || to >= items.len() || from == to {
        return;
    }
    let item = items.remove(from);
    items.insert(to, item);
    *active = if *active == from {
        to
    } else if from < *active && *active <= to {
        *active - 1
    } else if to <= *active && *active < from {
        *active + 1
    } else {
        *active
    };
}

/// A byte count for people, such as `1.5 MB`.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} bytes")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_readable() {
        assert_eq!(human_size(12), "12 bytes");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn truncates_long_text() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
    }

    #[test]
    fn moving_keeps_the_active_item() {
        for (from, to, active, expected) in [
            (0, 2, 0, 2),
            (0, 2, 1, 0),
            (2, 0, 1, 2),
            (2, 0, 2, 0),
            (1, 2, 0, 0),
            (3, 1, 3, 1),
        ] {
            let mut items = vec!['a', 'b', 'c', 'd'];
            let mut current = active;
            let before = items[active];
            move_item(&mut items, &mut current, from, to);
            assert_eq!(current, expected, "from {from} to {to}");
            assert_eq!(items[current], before);
        }
    }

    #[test]
    fn moving_out_of_range_does_nothing() {
        let mut items = vec![1, 2];
        let mut active = 0;
        move_item(&mut items, &mut active, 0, 5);
        assert_eq!(items, vec![1, 2]);
    }
}
