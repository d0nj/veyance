use rune::Icon;

pub static BRAND_MARK: Icon = Icon {
    name: "veyance-brand",
    view: 16.0,
    body: r#"<path d="M2.25 3.25L8 13L13.75 3.25" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M5.25 3.25L8 8L10.75 3.25" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static ALL_DOWNLOADS: Icon = Icon {
    name: "veyance-all",
    view: 16.0,
    body: r#"<path d="M2.5 4.25H13.5M2.5 8H13.5M2.5 11.75H9.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static ACTIVE_ARROW: Icon = Icon {
    name: "veyance-active",
    view: 16.0,
    body: r#"<path d="M8 2.5V10.5M4.75 7.5L8 10.75L11.25 7.5M3 13.25H13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static QUEUED_CLOCK: Icon = Icon {
    name: "veyance-queued",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M8 5V8.25L10.25 9.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static COMPLETED_CHECK: Icon = Icon {
    name: "veyance-completed",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M5.5 8.2L7.2 9.9L10.75 6.35" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static FAILED_ALERT: Icon = Icon {
    name: "veyance-failed",
    view: 16.0,
    body: r#"<path d="M8 2.5L13.75 12.75H2.25L8 2.5Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 6.25V8.75M8 10.75H8.01" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static QUEUE_LAYERS: Icon = Icon {
    name: "veyance-queue-layers",
    view: 16.0,
    body: r#"<path d="M8 2.75L13.25 5.75L8 8.75L2.75 5.75L8 2.75Z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" fill="none"/><path d="M2.75 8.75L8 11.75L13.25 8.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static CAT_ARCHIVE: Icon = Icon {
    name: "veyance-cat-archive",
    view: 16.0,
    body: r#"<rect x="2.5" y="3" width="11" height="3" rx="1" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M3.5 6V12.25C3.5 12.8 3.95 13.25 4.5 13.25H11.5C12.05 13.25 12.5 12.8 12.5 12.25V6M6.5 9H9.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static CAT_PROGRAM: Icon = Icon {
    name: "veyance-cat-program",
    view: 16.0,
    body: r#"<rect x="2.5" y="3" width="11" height="10" rx="1.5" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M5.25 6.75L7 8.5L5.25 10.25M8.5 10.25H10.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static CAT_MEDIA: Icon = Icon {
    name: "veyance-cat-media",
    view: 16.0,
    body: r#"<rect x="2.5" y="3" width="11" height="10" rx="1.5" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M6.75 5.75L10.5 8L6.75 10.25V5.75Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static CAT_DOCUMENT: Icon = Icon {
    name: "veyance-cat-document",
    view: 16.0,
    body: r#"<path d="M4.25 2.5H9.5L12.25 5.25V13.5H4.25V2.5Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M9.25 2.5V5.5H12.25M6.25 8.5H10.25M6.25 11H9" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static CAT_FILE: Icon = Icon {
    name: "veyance-cat-file",
    view: 16.0,
    body: r#"<path d="M4.25 2.5H9.5L12.25 5.25V13.5H4.25V2.5Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M9.25 2.5V5.5H12.25" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static SETTINGS: Icon = Icon {
    name: "veyance-settings",
    view: 16.0,
    body: r#"<path d="M2.5 5H13.5M2.5 11H13.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/><circle cx="6" cy="5" r="1.75" stroke="currentColor" stroke-width="1.5" fill="none"/><circle cx="10.25" cy="11" r="1.75" stroke="currentColor" stroke-width="1.5" fill="none"/>"#,
};

pub static SIDEBAR_TOGGLE: Icon = Icon {
    name: "veyance-sidebar-toggle",
    view: 16.0,
    body: r#"<rect x="2.25" y="3" width="11.5" height="10" rx="1.5" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M6.25 3V13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

pub static INSPECTOR_TOGGLE: Icon = Icon {
    name: "veyance-inspector-toggle",
    view: 16.0,
    body: r#"<rect x="2.25" y="3" width="11.5" height="10" rx="1.5" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M9.75 3V13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

pub static PLUS: Icon = Icon {
    name: "veyance-plus",
    view: 16.0,
    body: r#"<path d="M8 3.25V12.75M3.25 8H12.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

pub static MINUS: Icon = Icon {
    name: "veyance-minus",
    view: 16.0,
    body: r#"<path d="M3.25 8H12.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

pub static SEARCH: Icon = Icon {
    name: "veyance-search",
    view: 16.0,
    body: r#"<circle cx="7.25" cy="7.25" r="4.25" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M10.5 10.5L13.5 13.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

pub static PLAY: Icon = Icon {
    name: "veyance-play",
    view: 16.0,
    body: r#"<path d="M5 3.25L12.5 8L5 12.75V3.25Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static PAUSE: Icon = Icon {
    name: "veyance-pause",
    view: 16.0,
    body: r#"<path d="M5.5 3.5V12.5M10.5 3.5V12.5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" fill="none"/>"#,
};

pub static REFRESH: Icon = Icon {
    name: "veyance-refresh",
    view: 16.0,
    body: r#"<path d="M12.75 8A4.75 4.75 0 1 1 11.3 4.6L13 6.25M13 3.25V6.25H10" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static TRASH: Icon = Icon {
    name: "veyance-trash",
    view: 16.0,
    body: r#"<path d="M3 4.5H13M6 4.5V3H10V4.5M4.5 4.5L5.25 13H10.75L11.5 4.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static FOLDER: Icon = Icon {
    name: "veyance-folder",
    view: 16.0,
    body: r#"<path d="M2.5 4.5C2.5 3.95 2.95 3.5 3.5 3.5H6.5L8 5.25H12.5C13.05 5.25 13.5 5.7 13.5 6.25V11.75C13.5 12.3 13.05 12.75 12.5 12.75H3.5C2.95 12.75 2.5 12.3 2.5 11.75V4.5Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static EXTERNAL_OPEN: Icon = Icon {
    name: "veyance-external-open",
    view: 16.0,
    body: r#"<path d="M9.5 3H13V6.5M13 3L7.5 8.5M11.5 9.25V12.25C11.5 12.8 11.05 13.25 10.5 13.25H3.75C3.2 13.25 2.75 12.8 2.75 12.25V5.5C2.75 4.95 3.2 4.5 3.75 4.5H6.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static COPY: Icon = Icon {
    name: "veyance-copy",
    view: 16.0,
    body: r#"<rect x="5.5" y="5.5" width="7.75" height="7.75" rx="1.25" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M10.5 5.5V3.75C10.5 3.2 10.05 2.75 9.5 2.75H3.75C3.2 2.75 2.75 3.2 2.75 3.75V9.5C2.75 10.05 3.2 10.5 3.75 10.5H5.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static SHIELD_CHECK: Icon = Icon {
    name: "veyance-shield-check",
    view: 16.0,
    body: r#"<path d="M8 2.25L12.75 4V7.75C12.75 10.75 10.75 12.75 8 13.75C5.25 12.75 3.25 10.75 3.25 7.75V4L8 2.25Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M5.75 8L7.25 9.5L10.25 6.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static GAUGE: Icon = Icon {
    name: "veyance-gauge",
    view: 16.0,
    body: r#"<path d="M3 11.5A5.5 5.5 0 1 1 13 11.5M8 9.25L10.75 6.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="8" cy="9.5" r="1" fill="currentColor"/>"#,
};

pub static CHEVRON_DOWN: Icon = Icon {
    name: "veyance-chevron-down",
    view: 16.0,
    body: r#"<path d="M4.25 6.25L8 10L11.75 6.25" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static CHEVRON_RIGHT: Icon = Icon {
    name: "veyance-chevron-right",
    view: 16.0,
    body: r#"<path d="M6.25 4.25L10 8L6.25 11.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static CLOSE: Icon = Icon {
    name: "veyance-close",
    view: 16.0,
    body: r#"<path d="M4.25 4.25L11.75 11.75M11.75 4.25L4.25 11.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

pub static CLIPBOARD: Icon = Icon {
    name: "veyance-clipboard",
    view: 16.0,
    body: r#"<rect x="5.5" y="2.25" width="5" height="2.25" rx="0.75" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M5.5 3.5H4C3.45 3.5 3 3.95 3 4.5V12.5C3 13.05 3.45 13.5 4 13.5H12C12.55 13.5 13 13.05 13 12.5V4.5C13 3.95 12.55 3.5 12 3.5H10.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static SUN: Icon = Icon {
    name: "veyance-sun",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="2.75" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M8 2.25V3.5M8 12.5V13.75M2.25 8H3.5M12.5 8H13.75M3.9 3.9L4.8 4.8M11.2 11.2L12.1 12.1M12.1 3.9L11.2 4.8M4.8 11.2L3.9 12.1" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

pub static MOON: Icon = Icon {
    name: "veyance-moon",
    view: 16.0,
    body: r#"<path d="M12.75 9.75A5 5 0 0 1 6.25 3.25A5.25 5.25 0 1 0 12.75 9.75Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static MONITOR: Icon = Icon {
    name: "veyance-monitor",
    view: 16.0,
    body: r#"<rect x="2.25" y="3" width="11.5" height="7.75" rx="1.25" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M5.75 13.25H10.25M8 10.75V13.25" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

pub static ZAP: Icon = Icon {
    name: "veyance-zap",
    view: 16.0,
    body: r#"<path d="M9 2.25L3.75 8.75H8L7 13.75L12.25 7.25H8L9 2.25Z" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static ARROW_UP: Icon = Icon {
    name: "veyance-arrow-up",
    view: 16.0,
    body: r#"<path d="M8 12.5V3.5M4.5 7L8 3.5L11.5 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static ARROW_DOWN: Icon = Icon {
    name: "veyance-arrow-down",
    view: 16.0,
    body: r#"<path d="M8 3.5V12.5M4.5 9L8 12.5L11.5 9" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static SORT: Icon = Icon {
    name: "veyance-sort",
    view: 16.0,
    body: r#"<path d="M3 4.5H13M3 8H10M3 11.5H7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

pub static EXPORT_FILE: Icon = Icon {
    name: "veyance-export-file",
    view: 16.0,
    body: r#"<path d="M8 10.5V2.75M5 5.5L8 2.75L11 5.5M3 10.5V12.25C3 12.8 3.45 13.25 4 13.25H12C12.55 13.25 13 12.8 13 12.25V10.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static IMPORT_FILE: Icon = Icon {
    name: "veyance-import-file",
    view: 16.0,
    body: r#"<path d="M8 2.75V10.5M5 7.75L8 10.5L11 7.75M3 10.5V12.25C3 12.8 3.45 13.25 4 13.25H12C12.55 13.25 13 12.8 13 12.25V10.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
