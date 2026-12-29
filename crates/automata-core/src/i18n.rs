//! Localization catalog parser, `@meta` date/time/RTL metadata, CLDR-style
//! pluralization rules, and English fallback covering 40 languages.

use std::collections::BTreeMap;

use crate::calendar::SimpleDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluralRule {
    /// Chinese, Japanese, Korean, Thai, Vietnamese, Indonesian, Malay.
    OtherOnly,
    /// English, German, Dutch, Spanish, Italian, Portuguese, Greek, etc.
    #[default]
    OneOther,
    /// French, Hindi, Bengali, Persian: 0 and 1 share `one`.
    ZeroOneOther,
    /// Polish: `one`, `few`, `many`, `other`.
    Polish,
    /// Russian, Ukrainian, Serbian, Croatian: `one`, `few`, `many`.
    EastSlavic,
    /// Czech, Slovak: `one`, `few`, `other`.
    WestSlavic,
    /// Arabic: full 6-form pluralization (`zero`, `one`, `two`, `few`, `many`, `other`).
    Arabic,
    /// Hebrew: `one`, `two`, `other`.
    Hebrew,
}

impl PluralRule {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "other" | "none" | "cjk" => Self::OtherOnly,
            "zero_one_other" | "french" => Self::ZeroOneOther,
            "polish" => Self::Polish,
            "east_slavic" | "slavic" => Self::EastSlavic,
            "west_slavic" => Self::WestSlavic,
            "arabic" => Self::Arabic,
            "hebrew" => Self::Hebrew,
            _ => Self::OneOther,
        }
    }

    pub fn category(self, count: u64) -> &'static str {
        let mod10 = count % 10;
        let mod100 = count % 100;
        match self {
            Self::OtherOnly => "other",
            Self::OneOther => {
                if count == 1 {
                    "one"
                } else {
                    "other"
                }
            }
            Self::ZeroOneOther => {
                if count <= 1 {
                    "one"
                } else {
                    "other"
                }
            }
            Self::Polish => {
                if count == 1 {
                    "one"
                } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                    "few"
                } else {
                    "many"
                }
            }
            Self::EastSlavic => {
                if mod10 == 1 && mod100 != 11 {
                    "one"
                } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                    "few"
                } else {
                    "many"
                }
            }
            Self::WestSlavic => {
                if count == 1 {
                    "one"
                } else if (2..=4).contains(&count) {
                    "few"
                } else {
                    "other"
                }
            }
            Self::Arabic => match count {
                0 => "zero",
                1 => "one",
                2 => "two",
                _ if (3..=10).contains(&mod100) => "few",
                _ if (11..=99).contains(&mod100) => "many",
                _ => "other",
            },
            Self::Hebrew => match count {
                1 => "one",
                2 => "two",
                _ => "other",
            },
        }
    }
}

/// Metadata parsed from `@meta` lines in a `src/lang/*.txt` catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogMeta {
    pub code: String,
    pub name: String,
    pub native_name: String,
    pub is_rtl: bool,
    pub date_format: String,
    pub time_format: String,
    pub plural_rule: PluralRule,
}

impl Default for CatalogMeta {
    fn default() -> Self {
        Self {
            code: "en".to_string(),
            name: "English".to_string(),
            native_name: "English".to_string(),
            is_rtl: false,
            date_format: "YYYY-MM-DD".to_string(),
            time_format: "HH:mm".to_string(),
            plural_rule: PluralRule::OneOther,
        }
    }
}

/// Loaded translation catalog for one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub meta: CatalogMeta,
    pub entries: BTreeMap<String, String>,
}

impl Catalog {
    /// Parses a `key = value` catalog with `#` comments and `@meta` headers.
    pub fn parse(code: &str, text: &str) -> Self {
        let mut meta = CatalogMeta {
            code: code.to_string(),
            ..CatalogMeta::default()
        };
        let mut entries = BTreeMap::new();

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("@meta") {
                if let Some((k, v)) = rest.trim().split_once('=') {
                    let key = k.trim();
                    let val = v.trim();
                    match key {
                        "name" => meta.name = val.to_string(),
                        "native" => meta.native_name = val.to_string(),
                        "dir" => meta.is_rtl = val.eq_ignore_ascii_case("rtl"),
                        "date_format" => meta.date_format = val.to_string(),
                        "time_format" => meta.time_format = val.to_string(),
                        "plural" => meta.plural_rule = PluralRule::from_name(val),
                        _ => {}
                    }
                }
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                let val = v.trim().replace("\\n", "\n");
                if !key.is_empty() {
                    entries.insert(key.to_string(), val);
                }
            }
        }
        Self { meta, entries }
    }

    pub fn format_date(&self, date: SimpleDate) -> String {
        self.meta
            .date_format
            .replace("YYYY", &format!("{:04}", date.year))
            .replace("MM", &format!("{:02}", date.month))
            .replace("DD", &format!("{:02}", date.day))
    }

    pub fn format_time(&self, hour24: u8, minute: u8) -> String {
        let h = hour24.min(23);
        let m = minute.min(59);
        if self.meta.time_format.contains("hh") {
            let (h12, ap) = match h {
                0 => (12, "AM"),
                1..=11 => (h, "AM"),
                12 => (12, "PM"),
                _ => (h - 12, "PM"),
            };
            self.meta
                .time_format
                .replace("hh", &format!("{h12:02}"))
                .replace("mm", &format!("{m:02}"))
                .replace("A", ap)
        } else {
            self.meta
                .time_format
                .replace("HH", &format!("{h:02}"))
                .replace("mm", &format!("{m:02}"))
        }
    }
}

/// Active localizer with English fallback and pluralization support.
#[derive(Debug, Clone)]
pub struct Localizer {
    active: Catalog,
    fallback: Catalog,
}

impl Localizer {
    pub fn new(active: Catalog, fallback: Catalog) -> Self {
        Self { active, fallback }
    }

    pub fn english_only(en: Catalog) -> Self {
        Self {
            active: en.clone(),
            fallback: en,
        }
    }

    #[inline]
    pub fn is_rtl(&self) -> bool {
        self.active.meta.is_rtl
    }

    #[inline]
    pub fn meta(&self) -> &CatalogMeta {
        &self.active.meta
    }

    /// Looks up a translation key, falling back to English, then to the raw key.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.active
            .entries
            .get(key)
            .or_else(|| self.fallback.entries.get(key))
            .map(String::as_str)
            .unwrap_or(key)
    }

    /// Formats a pluralized key replacing `{n}` with `count`.
    pub fn plural(&self, base_key: &str, count: u64) -> String {
        let cat = self.active.meta.plural_rule.category(count);
        let specific = format!("{base_key}.{cat}");
        let other = format!("{base_key}.other");
        let tpl = self
            .active
            .entries
            .get(&specific)
            .or_else(|| self.active.entries.get(&other))
            .or_else(|| {
                self.fallback.entries.get(&format!(
                    "{base_key}.{}",
                    self.fallback.meta.plural_rule.category(count)
                ))
            })
            .or_else(|| self.fallback.entries.get(&other))
            .map(String::as_str)
            .unwrap_or(base_key);
        tpl.replace("{n}", &count.to_string())
    }

    pub fn format_date(&self, date: SimpleDate) -> String {
        self.active.format_date(date)
    }

    pub fn format_time(&self, hour24: u8, minute: u8) -> String {
        self.active.format_time(hour24, minute)
    }
}

/// Canonical list of all 40 supported language catalog codes.
pub const SUPPORTED_LANGUAGES: [&str; 40] = [
    "en", "ar", "fa", "he", "ur", "es", "fr", "de", "it", "pt", "pt-br", "nl", "pl", "cs", "sk",
    "hu", "ro", "bg", "el", "ru", "uk", "tr", "sv", "da", "no", "fi", "hr", "sr", "ca", "vi", "th",
    "id", "ms", "fil", "hi", "bn", "ja", "ko", "zh-cn", "zh-tw",
];

/// Returns the default embedded path relative to the workspace root.
pub fn catalog_filename(code: &str) -> String {
    let safe = code.trim().to_ascii_lowercase().replace('_', "-");
    format!("{safe}.txt")
}
