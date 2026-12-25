//! Numbers the way EVE and the website show them.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rounding {
    Down,
    Up,
    #[default]
    Nearest,
}

fn round(value: f64, decimals: usize, rounding: Rounding) -> f64 {
    let scale = 10f64.powi(decimals as i32);
    let scaled = value * scale;
    let nearest = scaled.round();
    // The SDE stores 32-bit floats: 0.2 comes out as 0.19999999, which should not round down to 0.1.
    if rounding == Rounding::Nearest || (scaled - nearest).abs() <= scaled.abs() * 1e-6 {
        return nearest / scale;
    }
    let rounded = if rounding == Rounding::Down { scaled.floor() } else { scaled.ceil() };
    rounded / scale
}

/// With thousands grouped by commas, and always `decimals` decimals.
pub fn number(value: f64, decimals: usize, rounding: Rounding) -> String {
    let rounded = round(value, decimals, rounding);
    let text = format!("{:.decimals$}", rounded.abs());
    let (whole, fraction) = text.split_at(text.find('.').unwrap_or(text.len()));
    let mut grouped = String::new();
    // Not for zero, which rounding can leave negative.
    if rounded < 0.0 {
        grouped.push('-');
    }
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped + fraction
}

/// Like `number`, without the zeros at the end.
pub fn short(value: f64, decimals: usize) -> String {
    let text = number(value, decimals, Rounding::Nearest);
    if !text.contains('.') {
        return text;
    }
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Like "0.11B hp": in billions above 100 million, in millions above 100 thousand.
pub fn hitpoints(value: f64) -> String {
    if value > 100_000_000.0 {
        return format!("{}B hp", number(value / 1e9, 2, Rounding::Nearest));
    }
    if value > 100_000.0 {
        return format!("{}M hp", number(value / 1e6, 2, Rounding::Nearest));
    }
    format!("{} hp", number(value, 0, Rounding::Down))
}

/// Like "1h 2m 3s".
pub fn duration(seconds: f64, rounding: Rounding) -> String {
    let (hours, minutes, seconds) = split(seconds, rounding);
    let parts: Vec<String> = [(hours, 'h'), (minutes, 'm'), (seconds, 's')]
        .into_iter()
        .filter(|(value, _)| *value > 0)
        .map(|(value, unit)| format!("{value}{unit}"))
        .collect();
    if parts.is_empty() { "0s".to_owned() } else { parts.join(" ") }
}

/// Like "01:02:03".
pub fn clock(seconds: f64, rounding: Rounding) -> String {
    let (hours, minutes, seconds) = split(seconds, rounding);
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

fn split(seconds: f64, rounding: Rounding) -> (u64, u64, u64) {
    let total = round(seconds, 0, rounding) as u64;
    (total / 3600, total / 60 % 60, total % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers() {
        assert_eq!(number(1234567.891, 2, Rounding::Nearest), "1,234,567.89");
        assert_eq!(number(-0.04, 1, Rounding::Nearest), "0.0");
        assert_eq!(number(-1234.0, 0, Rounding::Nearest), "-1,234");
        assert_eq!(number(0.19999999, 1, Rounding::Down), "0.2");
        assert_eq!(number(2.01, 0, Rounding::Up), "3");
        assert_eq!(hitpoints(562.9), "562 hp");
        assert_eq!(hitpoints(110_000_000.0), "0.11B hp");
    }

    #[test]
    fn formats_times() {
        assert_eq!(duration(3723.0, Rounding::Down), "1h 2m 3s");
        assert_eq!(duration(0.0, Rounding::Down), "0s");
        assert_eq!(clock(58.9, Rounding::Down), "00:00:58");
    }
}
