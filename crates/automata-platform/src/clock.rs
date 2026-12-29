//! Minute-aligned local wall-clock queries via Win32 `GetLocalTime`.
//! Avoids high-frequency polling by reporting the exact millisecond delay
//! until the next minute boundary.

use automata_core::SimpleDate;
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalClockSnapshot {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millisecond: u16,
}

impl LocalClockSnapshot {
    pub fn now() -> Self {
        let st = unsafe { GetLocalTime() };
        Self {
            year: st.wYear as i32,
            month: st.wMonth as u8,
            day: st.wDay as u8,
            hour: st.wHour as u8,
            minute: st.wMinute as u8,
            second: st.wSecond as u8,
            millisecond: st.wMilliseconds,
        }
    }

    pub fn date(self) -> SimpleDate {
        SimpleDate::new(self.year, self.month, self.day).unwrap_or(SimpleDate {
            year: 2026,
            month: 1,
            day: 1,
        })
    }

    /// Formats `"DD Mon"` (e.g. `"29 Dec"`).
    pub fn short_date_label(self) -> String {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let m = MONTHS[(self.month.clamp(1, 12) - 1) as usize];
        format!("{} {m}", self.day)
    }

    /// Formats `"HH:mm"` in 24-hour time.
    pub fn time_hh_mm(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// Returns milliseconds remaining until the next minute roll-over (+50ms slack
    /// so `GetLocalTime` cleanly reads the new minute when the timer fires).
    pub fn ms_until_next_minute(self) -> u32 {
        let secs_left = 59u32.saturating_sub(self.second as u32);
        let ms_left = 1000u32.saturating_sub(self.millisecond as u32);
        (secs_left * 1000 + ms_left + 50).clamp(250, 60_200)
    }

    /// Greeting key suitable for `Localizer::t`.
    pub fn greeting_key(self) -> &'static str {
        match self.hour {
            5..=11 => "pill.greeting.morning",
            12..=17 => "pill.greeting.afternoon",
            _ => "pill.greeting.evening",
        }
    }
}
