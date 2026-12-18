use crate::Error;

/// Seconds in an `HH:MM:SS` string.
pub fn parse(s: &str) -> Result<u64, Error> {
    if s.len() != 8
        || !s
            .split(':')
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(Error::InvalidTime);
    }
    let part = |i: usize| s[i..i + 2].parse::<u64>().map_err(|_| Error::InvalidTime);
    let (h, m, t) = (part(0)?, part(3)?, part(6)?);
    if m >= 60 || t >= 60 {
        return Err(Error::InvalidTime);
    }
    Ok(h * 3600 + m * 60 + t)
}
/// Length of the clip in seconds.
pub fn range(start: &str, end: &str, duration: Option<f64>) -> Result<u64, Error> {
    let (a, b) = (parse(start)?, parse(end)?);
    if a >= b || duration.is_some_and(|d| b as f64 > d) {
        return Err(Error::InvalidRange);
    }
    Ok(b - a)
}
pub fn show(t: u64) -> String {
    format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
}

#[test]
fn times() {
    assert_eq!(parse("01:02:03"), Ok(3723));
    assert_eq!(show(3723), "01:02:03");
    for s in ["00:60:00", "00:00:60", "0:00:00", "-1:00:00", "00000000"] {
        assert!(parse(s).is_err())
    }
}
#[test]
fn bounds() {
    let (a, b) = ("00:00:10", "00:00:20");
    assert_eq!(range(a, b, Some(20.)), Ok(10));
    assert!(range(a, b, Some(19.)).is_err());
    assert!(range(b, a, None).is_err());
    assert!(range(a, a, None).is_err())
}
