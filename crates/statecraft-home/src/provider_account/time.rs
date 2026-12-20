//! RFC 3339 window arithmetic, with no clock access.
use super::Error;
const BILLION: i128 = 1_000_000_000;

pub(super) fn parse(text: &str) -> Result<i128, Error> {
    parse_inner(text).ok_or(Error::Refused("invalid-account-time"))
}

fn parse_inner(text: &str) -> Option<i128> {
    let b = text.as_bytes();
    let num = |a, z| {
        let digits = text.get(a..z)?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<i128>().ok()
    };
    if !text.is_ascii()
        || b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, minute, second) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return None,
    };
    if !(1..=days).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    let mut pos = 19;
    let mut nanos = 0;
    if b[pos] == b'.' {
        pos += 1;
        let start = pos;
        while pos < b.len() && b[pos].is_ascii_digit() {
            if pos - start < 9 {
                nanos = nanos * 10 + i128::from(b[pos] - b'0');
            }
            pos += 1;
        }
        if pos == start {
            return None;
        }
        for _ in (pos - start)..9 {
            nanos *= 10;
        }
    }
    let offset = match text.get(pos..)? {
        "Z" | "z" => 0,
        zone if zone.len() == 6
            && matches!(zone.as_bytes()[0], b'+' | b'-')
            && zone.as_bytes()[3] == b':' =>
        {
            let h = num(pos + 1, pos + 3)?;
            let m = num(pos + 4, pos + 6)?;
            if !(0..=23).contains(&h) || !(0..=59).contains(&m) {
                return None;
            }
            (h * 3600 + m * 60) * if zone.starts_with('-') { -1 } else { 1 }
        }
        _ => return None,
    };
    let y = year - i128::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let days =
        era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + day - 1 - 719468;
    Some((days * 86400 + hour * 3600 + minute * 60 + second - offset) * BILLION + nanos)
}

pub(super) fn format(at: i128) -> Result<String, Error> {
    let seconds = i64::try_from(at.div_euclid(BILLION))
        .map_err(|_| Error::Refused("invalid-account-time"))?;
    let mut text = statecraft_environment::time::rfc3339_utc(seconds);
    let fraction = at.rem_euclid(BILLION);
    if fraction != 0 {
        text.pop();
        text.push_str(&format!(".{fraction:09}Z"));
    }
    Ok(text)
}

pub(super) fn window(account: &super::Account, at: i128) -> Result<Option<(i128, i128)>, Error> {
    let Some(seconds) = account.window else {
        return Ok(None);
    };
    let start = parse(
        account
            .window_start
            .as_deref()
            .ok_or(Error::Refused("invalid-account-time"))?,
    )?;
    let width = i128::from(seconds) * BILLION;
    if width <= 0 {
        return Err(Error::Refused("invalid-account-window"));
    }
    let begin = start + (at - start).div_euclid(width) * width;
    Ok(Some((begin, begin + width)))
}

pub(super) fn fifteen_minutes(at: i128) -> i128 {
    at + 900 * BILLION
}
