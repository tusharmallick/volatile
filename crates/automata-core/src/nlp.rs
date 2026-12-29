//! Natural-language event and timer parsers for Start search and Dynamic Pill.

use crate::calendar::SimpleDate;

/// Parsed timer command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTimer {
    pub duration_secs: u64,
    pub label: String,
}

/// Parsed natural-language calendar event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedEvent {
    pub title: String,
    pub date: SimpleDate,
    pub hour: Option<u8>,
    pub minute: Option<u8>,
    pub duration_mins: Option<u32>,
}

/// Parses natural timer expressions such as `"10m"`, `"1h 20m 15s"`,
/// `"timer for 25 minutes tea"`, `"90 sec"`, `"2 hours"`.
pub fn parse_timer(input: &str) -> Option<ParsedTimer> {
    let lower = input.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    let tokens: Vec<&str> = lower.split_whitespace().collect();
    let orig_tokens: Vec<&str> = input.split_whitespace().collect();
    let mut total_secs = 0u64;
    let mut matched = false;
    let mut label_parts = Vec::new();
    let mut i = 0;

    while i < tokens.len() {
        let tok = tokens[i];
        if matches!(tok, "timer" | "set" | "for" | "in" | "a" | "an" | "alarm") {
            i += 1;
            continue;
        }
        // Compact form: "10m", "2h", "45s", "5min", "1hr"
        if let Some((num, unit)) = split_num_unit(tok)
            && let Some(mult) = unit_seconds(unit)
        {
            total_secs = total_secs.saturating_add(num.saturating_mul(mult));
            matched = true;
            i += 1;
            continue;
        }
        // Colon form: "05:30" (mm:ss) or "1:02:03" (hh:mm:ss)
        if tok.contains(':')
            && tok
                .split(':')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            let parts: Vec<u64> = tok.split(':').filter_map(|p| p.parse().ok()).collect();
            if parts.len() == 2 {
                total_secs = total_secs.saturating_add(parts[0] * 60 + parts[1]);
                matched = true;
                i += 1;
                continue;
            } else if parts.len() == 3 {
                total_secs = total_secs.saturating_add(parts[0] * 3600 + parts[1] * 60 + parts[2]);
                matched = true;
                i += 1;
                continue;
            }
        }
        // Separated form: "25 minutes"
        if let Ok(num) = tok.parse::<u64>()
            && i + 1 < tokens.len()
            && let Some(mult) = unit_seconds(tokens[i + 1])
        {
            total_secs = total_secs.saturating_add(num.saturating_mul(mult));
            matched = true;
            i += 2;
            continue;
        }
        label_parts.push(orig_tokens[i]);
        i += 1;
    }

    if !matched || total_secs == 0 {
        return None;
    }
    Some(ParsedTimer {
        duration_secs: total_secs,
        label: label_parts.join(" "),
    })
}

/// Parses natural-language calendar events such as:
/// `"Standup tomorrow at 9:30am for 30m"` or `"Dentist 2026-12-31 14:00"`.
pub fn parse_event(input: &str, today: SimpleDate) -> Option<ParsedEvent> {
    let raw_tokens: Vec<&str> = input.split_whitespace().collect();
    if raw_tokens.is_empty() {
        return None;
    }
    let mut date: Option<SimpleDate> = None;
    let mut time: Option<(u8, u8)> = None;
    let mut duration_mins: Option<u32> = None;
    let mut title_parts = Vec::new();
    let mut i = 0;

    while i < raw_tokens.len() {
        let tok = raw_tokens[i];
        let lower = tok.to_ascii_lowercase();
        let clean = lower.trim_matches(|c: char| c == ',' || c == '.');

        if matches!(clean, "at" | "on" | "event") {
            i += 1;
            continue;
        }
        if clean == "for"
            && i + 1 < raw_tokens.len()
            && let Some(t) = parse_timer(raw_tokens[i + 1])
        {
            duration_mins = Some((t.duration_secs / 60).max(1) as u32);
            i += 2;
            continue;
        }
        if date.is_none() {
            if clean == "today" {
                date = Some(today);
                i += 1;
                continue;
            }
            if clean == "tomorrow" {
                date = Some(today.add_days(1));
                i += 1;
                continue;
            }
            if let Some(d) = SimpleDate::parse_iso(clean) {
                date = Some(d);
                i += 1;
                continue;
            }
            if let Some(wd) = parse_weekday(clean) {
                let cur = today.weekday_monday_zero() as i32;
                let mut delta = (wd as i32 - cur).rem_euclid(7);
                if delta == 0 {
                    delta = 7;
                }
                date = Some(today.add_days(delta));
                i += 1;
                continue;
            }
        }
        if time.is_none() {
            if let Some(hm) = parse_time_token(clean) {
                time = Some(hm);
                i += 1;
                continue;
            }
            if let Ok(h) = clean.parse::<u8>()
                && (1..=12).contains(&h)
                && i + 1 < raw_tokens.len()
            {
                let next_l = raw_tokens[i + 1].to_ascii_lowercase();
                if next_l == "am" || next_l == "pm" {
                    let h24 = to_24h(h, next_l == "pm");
                    time = Some((h24, 0));
                    i += 2;
                    continue;
                }
            }
        }
        title_parts.push(tok);
        i += 1;
    }

    if date.is_none() && time.is_none() {
        return None;
    }
    let title = title_parts.join(" ").trim().to_string();
    if title.is_empty() {
        return None;
    }
    Some(ParsedEvent {
        title,
        date: date.unwrap_or(today),
        hour: time.map(|t| t.0),
        minute: time.map(|t| t.1),
        duration_mins,
    })
}

fn split_num_unit(tok: &str) -> Option<(u64, &str)> {
    let split = tok.find(|c: char| !c.is_ascii_digit())?;
    if split == 0 {
        return None;
    }
    let num = tok[..split].parse::<u64>().ok()?;
    let unit = &tok[split..];
    Some((num, unit))
}

fn unit_seconds(u: &str) -> Option<u64> {
    match u.trim_matches(|c: char| c == ',' || c == '.') {
        "s" | "sec" | "secs" | "second" | "seconds" => Some(1),
        "m" | "min" | "mins" | "minute" | "minutes" => Some(60),
        "h" | "hr" | "hrs" | "hour" | "hours" => Some(3600),
        "d" | "day" | "days" => Some(86_400),
        _ => None,
    }
}

fn parse_weekday(s: &str) -> Option<u8> {
    match s {
        "mon" | "monday" => Some(0),
        "tue" | "tues" | "tuesday" => Some(1),
        "wed" | "wednesday" => Some(2),
        "thu" | "thur" | "thurs" | "thursday" => Some(3),
        "fri" | "friday" => Some(4),
        "sat" | "saturday" => Some(5),
        "sun" | "sunday" => Some(6),
        _ => None,
    }
}

fn parse_time_token(s: &str) -> Option<(u8, u8)> {
    let (core, meridiem) = if let Some(r) = s.strip_suffix("am") {
        (r, Some(false))
    } else if let Some(r) = s.strip_suffix("pm") {
        (r, Some(true))
    } else {
        (s, None)
    };
    if let Some((h_s, m_s)) = core.split_once(':') {
        let h = h_s.parse::<u8>().ok()?;
        let m = m_s.parse::<u8>().ok()?;
        if m > 59 {
            return None;
        }
        let h24 = match meridiem {
            Some(is_pm) if (1..=12).contains(&h) => to_24h(h, is_pm),
            Some(_) => return None,
            None if h <= 23 => h,
            None => return None,
        };
        return Some((h24, m));
    }
    if let Some(is_pm) = meridiem {
        let h = core.parse::<u8>().ok()?;
        if (1..=12).contains(&h) {
            return Some((to_24h(h, is_pm), 0));
        }
    }
    None
}

fn to_24h(hour12: u8, is_pm: bool) -> u8 {
    match (hour12, is_pm) {
        (12, false) => 0,
        (12, true) => 12,
        (h, true) => h + 12,
        (h, false) => h,
    }
}
