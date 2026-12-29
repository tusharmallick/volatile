//! Pure Gregorian calendar math and tabular Islamic (Hijri) lunar calendar
//! conversion.
//!
//! Note: The Hijri conversion uses the standard tabular civil Islamic calendar
//! algorithm; civil vs. observational moon-sighting dates may differ by ±1 day.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimpleDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HijriDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl HijriDate {
    pub const fn month_name(self) -> &'static str {
        const NAMES: [&str; 12] = [
            "Muharram",
            "Safar",
            "Rabi' al-Awwal",
            "Rabi' al-Thani",
            "Jumada al-Ula",
            "Jumada al-Akhirah",
            "Rajab",
            "Sha'ban",
            "Ramadan",
            "Shawwal",
            "Dhu al-Qi'dah",
            "Dhu al-Hijjah",
        ];
        let idx = if self.month < 1 {
            0
        } else if self.month > 12 {
            11
        } else {
            (self.month - 1) as usize
        };
        NAMES[idx]
    }
}

impl SimpleDate {
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        if !(1..=12).contains(&month) {
            return None;
        }
        let max_d = days_in_month(year, month);
        if day < 1 || day > max_d {
            return None;
        }
        Some(Self { year, month, day })
    }

    pub fn parse_iso(s: &str) -> Option<Self> {
        let t = s.trim();
        let parts: Vec<&str> = t.split('-').collect();
        if parts.len() != 3 {
            return None;
        }
        let y = parts[0].parse::<i32>().ok()?;
        let m = parts[1].parse::<u8>().ok()?;
        let d = parts[2].parse::<u8>().ok()?;
        Self::new(y, m, d)
    }

    pub fn format_iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Converts Gregorian date to Julian Day Number (proleptic Gregorian).
    pub fn to_jdn(self) -> i64 {
        let a = (14 - self.month as i64) / 12;
        let y = self.year as i64 + 4800 - a;
        let m = self.month as i64 + 12 * a - 3;
        self.day as i64 + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045
    }

    /// Converts Julian Day Number back to proleptic Gregorian date.
    pub fn from_jdn(jdn: i64) -> Self {
        let a = jdn + 32044;
        let b = (4 * a + 3) / 146097;
        let c = a - (146097 * b) / 4;
        let d = (4 * c + 3) / 1461;
        let e = c - (1461 * d) / 4;
        let m = (5 * e + 2) / 153;
        let day = (e - (153 * m + 2) / 5 + 1) as u8;
        let month = (m + 3 - 12 * (m / 10)) as u8;
        let year = (100 * b + d - 4800 + (m / 10)) as i32;
        Self { year, month, day }
    }

    pub fn add_days(self, days: i32) -> Self {
        Self::from_jdn(self.to_jdn() + days as i64)
    }

    pub fn days_since(self, earlier: Self) -> i64 {
        self.to_jdn() - earlier.to_jdn()
    }

    pub fn add_months(self, months: i32) -> Self {
        let total = self.year as i64 * 12 + (self.month as i64 - 1) + months as i64;
        let new_year = total.div_euclid(12) as i32;
        let new_month = (total.rem_euclid(12) + 1) as u8;
        let max_d = days_in_month(new_year, new_month);
        Self {
            year: new_year,
            month: new_month,
            day: self.day.min(max_d),
        }
    }

    /// Day of week where Monday = 0, Tuesday = 1, ..., Sunday = 6.
    pub fn weekday_monday_zero(self) -> u8 {
        self.to_jdn().rem_euclid(7) as u8
    }

    /// Day of week where Sunday = 0, ..., Saturday = 6.
    pub fn weekday_sunday_zero(self) -> u8 {
        ((self.to_jdn() + 1).rem_euclid(7)) as u8
    }

    /// ISO 8601 week number (`1..=53`).
    pub fn iso_week(self) -> u8 {
        let dow = self.weekday_monday_zero() as i32;
        let thursday = self.add_days(3 - dow);
        let jan1 = SimpleDate {
            year: thursday.year,
            month: 1,
            day: 1,
        };
        let day_of_year = thursday.days_since(jan1) + 1;
        ((day_of_year - 1) / 7 + 1) as u8
    }

    /// Builds a standard 6×7 calendar month grid starting on Monday.
    pub fn month_grid(year: i32, month: u8) -> [[SimpleDate; 7]; 6] {
        let first = SimpleDate {
            year,
            month: month.clamp(1, 12),
            day: 1,
        };
        let lead = first.weekday_monday_zero() as i32;
        let start = first.add_days(-lead);
        let mut grid = [[first; 7]; 6];
        for (r, row) in grid.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                *cell = start.add_days((r * 7 + c) as i32);
            }
        }
        grid
    }

    /// Converts Gregorian date to tabular civil Islamic (Hijri) date.
    pub fn to_hijri(self) -> HijriDate {
        let jd = self.to_jdn();
        let l = jd - 1948440 + 10632;
        let n = (l - 1) / 10631;
        let l = l - 10631 * n + 354;
        let j = ((10985 - l) / 5316) * ((50 * l) / 17719) + (l / 5670) * ((43 * l) / 15238);
        let l = l - ((30 - j) / 15) * ((17719 * j) / 50) - (j / 16) * ((15238 * j) / 43) + 29;
        let month = ((24 * l) / 709) as u8;
        let day = (l - (709 * month as i64) / 24) as u8;
        let year = (30 * n + j - 30) as i32;
        HijriDate { year, month, day }
    }
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}
