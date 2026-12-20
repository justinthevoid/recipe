use std::time::{SystemTime, UNIX_EPOCH};

// UTC only. Clamp clocks outside the supported range to the first or last
// representable second from 1970 through 9999.
pub fn rfc3339(now: SystemTime, millis: bool) -> String {
    let elapsed = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = elapsed.as_secs().min(253_402_300_799);
    let mut days = seconds / 86_400;
    let mut year = 1970_u32;
    let february = loop {
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let length = if leap { 366 } else { 365 };
        if days < length {
            break if leap { 29 } else { 28 };
        }
        days -= length;
        year += 1;
    };
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    let mut text = format!(
        "{year}-{month:02}-{:02}T{:02}:{:02}:{:02}",
        days + 1,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    );
    if millis {
        text.push_str(&format!(".{:03}", elapsed.subsec_millis()));
    }
    text.push('Z');
    text
}

#[test]
fn utc_boundaries() {
    use std::time::Duration;
    assert_eq!(rfc3339(UNIX_EPOCH, false), "1970-01-01T00:00:00Z");
    let march = UNIX_EPOCH + Duration::from_secs(951_868_800);
    assert_eq!(
        rfc3339(march - Duration::from_millis(993), true),
        "2000-02-29T23:59:59.007Z"
    );
    assert_eq!(rfc3339(march, true), "2000-03-01T00:00:00.000Z");
    assert_eq!(
        rfc3339(UNIX_EPOCH + Duration::from_secs(4_107_542_400), false),
        "2100-03-01T00:00:00Z"
    );
}
