//! Command-line parsing for VOLATILE (`--try`, `--restore`, `--render`).

/// Supported CLI execution modes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CliMode {
    Normal,
    SafeTry,
    Restore,
    Render(RenderArgs),
    Help,
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenderArgs {
    pub view: String,
    pub output_path: String,
    pub light_theme: bool,
    pub rtl: bool,
    pub lang: Option<String>,
}

pub(crate) fn parse_args<I, S>(args: I) -> Result<CliMode, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let items: Vec<String> = args.into_iter().map(Into::into).collect();
    if items.is_empty() {
        return Ok(CliMode::Normal);
    }
    match items[0].as_str() {
        "--try" | "--safe" => Ok(CliMode::SafeTry),
        "--restore" => Ok(CliMode::Restore),
        "--help" | "-h" => Ok(CliMode::Help),
        "--version" | "-V" => Ok(CliMode::Version),
        "--render" => {
            if items.len() < 3 {
                return Err(
                    "Usage: volatile.exe --render <view> <out.png> [light] [rtl] [lang]"
                        .to_string(),
                );
            }
            let view = items[1].clone();
            let output_path = items[2].clone();
            let mut light_theme = false;
            let mut rtl = false;
            let mut lang = None;
            for flag in &items[3..] {
                match flag.to_ascii_lowercase().as_str() {
                    "light" => light_theme = true,
                    "dark" => light_theme = false,
                    "rtl" => rtl = true,
                    "ltr" => rtl = false,
                    other if !other.is_empty() => {
                        lang = Some(other.to_string());
                    }
                    _ => {}
                }
            }
            Ok(CliMode::Render(RenderArgs {
                view,
                output_path,
                light_theme,
                rtl,
                lang,
            }))
        }
        other => Err(format!("Unknown option '{other}'. Try --help.")),
    }
}

pub(crate) const HELP_TEXT: &str = "\
VOLATILE — Native Windows 11 taskbar and shell customization

USAGE:
    volatile.exe
    volatile.exe --try
    volatile.exe --restore
    volatile.exe --render <view> <out.png> [light] [rtl] [lang]
    volatile.exe --help
    volatile.exe --version

VIEWS FOR --render:
    bar             Main taskbar / floating dock overlay
    start           Start menu with folders, apps, search, and Win+X
    widgets         Scrollable widgets panel (weather, system, calendar, RSS, todo)
    quick-settings  Quick Settings toggles, volume, mixer, brightness
    clock           Clock & Action Center (calendar, Hijri, notifications, timer)
    clipboard       Clipboard history popup (DPAPI-protected, OCR/QR indicators)
    settings-look   Settings -> Appearance (glass, backdrop, shadow, presets)
    settings-<page> Any settings page slug (layout, taskbar, widgets, stickers, ...)
";
