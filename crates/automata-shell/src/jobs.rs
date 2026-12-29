//! Visibility-based background job gating ensuring zero idle polling when
//! islands, panels, or monitors are disabled or hidden.

use automata_core::Config;

/// Background data sources that must remain strictly inactive unless needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JobKind {
    CpuMonitor,
    RamMonitor,
    GpuMonitor,
    NetMonitor,
    AudioSessions,
    RssFeeds,
    ClipboardWatcher,
    WindowThumbnails,
}

/// Visibility snapshot driving which background jobs are allowed to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct VisibilityFlags {
    pub bar_visible: bool,
    pub widgets_open: bool,
    pub quick_settings_open: bool,
    pub preview_open: bool,
    pub clipboard_open: bool,
}

/// Returns only the background jobs permitted right now under `cfg` and `vis`.
pub(crate) fn active_jobs(cfg: &Config, vis: VisibilityFlags) -> Vec<JobKind> {
    let mut jobs = Vec::new();
    if cfg.calm_mode {
        // Power-saving calm mode pauses optional monitors and feeds.
        return jobs;
    }

    let sys_panel_visible = vis.widgets_open && cfg.widgets.enabled && cfg.widgets.system_enabled;
    if cfg.system.cpu_monitor && (vis.bar_visible || sys_panel_visible) {
        jobs.push(JobKind::CpuMonitor);
    }
    if cfg.system.ram_monitor && (vis.bar_visible || sys_panel_visible) {
        jobs.push(JobKind::RamMonitor);
    }
    if cfg.system.gpu_monitor && (vis.bar_visible || sys_panel_visible) {
        jobs.push(JobKind::GpuMonitor);
    }
    if cfg.system.net_monitor && (vis.bar_visible || sys_panel_visible) {
        jobs.push(JobKind::NetMonitor);
    }
    if vis.quick_settings_open {
        jobs.push(JobKind::AudioSessions);
    }
    if vis.widgets_open
        && cfg.widgets.enabled
        && cfg.widgets.rss_enabled
        && !cfg.widgets.rss_feeds.is_empty()
    {
        jobs.push(JobKind::RssFeeds);
    }
    if cfg.clipboard.enabled && vis.clipboard_open {
        jobs.push(JobKind::ClipboardWatcher);
    }
    if vis.preview_open {
        jobs.push(JobKind::WindowThumbnails);
    }
    jobs
}
