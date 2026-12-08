//! Open-closed preview provider trait and priority-ordered registry.
//!
//! Adding a preview for a new file type (scores, Rustel sets, audio waveforms,
//! MIDI files, SoundFonts, VST3 plugins, etc.) only requires implementing
//! [`PreviewProvider`] and registering it in [`PreviewRegistry`] — zero changes
//! to the explorer UI or state machine.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use ratatui::style::Style;
use ratatui::text::Line;
use unicode_width::UnicodeWidthChar;

use crate::config::ExplorerPalette;

pub mod builtins;

/// Visual tone for a preview header badge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BadgeTone {
    Accent,
    Ok,
    Warn,
    Muted,
}

/// Compact pill displayed in the preview pane header (e.g., `RUSTEL SET`, `STRUDEL`, `MIDI`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreviewBadge {
    pub label: String,
    pub tone: BadgeTone,
}

impl PreviewBadge {
    pub fn new(label: impl Into<String>, tone: BadgeTone) -> Self {
        Self {
            label: label.into(),
            tone,
        }
    }
}

/// Manual audio audition target exposed by an audio file or sample-folder preview.
///
/// The explorer **never** triggers playback automatically; it emits
/// [`crate::input::ExplorerOutcome::AuditionToggle`] only when the user
/// explicitly presses `Space` or clicks `[ ▶ Play (Space) ]`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreviewAudioAction {
    pub path: PathBuf,
    pub summary: String,
}

/// One selectable sub-item inside a folder/set preview (for example, scenes
/// inside a Rustel Set or audio samples inside a sample pack folder).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreviewSelectableItem {
    pub label: String,
    pub detail: String,
    pub path: PathBuf,
    /// Optional short badge (e.g. `STR`, `TDL`, `WAV`).
    pub badge: Option<String>,
}

/// Compact peak envelope resampled to the preview pane width at render time.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveformPreview {
    /// Normalized peak amplitudes in `0.0..=1.0`.
    pub peaks: Vec<f32>,
    /// Optional caption under the waveform (e.g. `"Peak: -1.2 dBFS"`).
    pub caption: Option<String>,
}

/// Structured preview document rendered inside the explorer's right pane.
#[derive(Clone, Debug, Default)]
pub struct PreviewDocument {
    /// Primary heading (filename or set name).
    pub title: String,
    /// Header badges (`RUSTEL SET`, `WAV`, `STRUDEL`, etc.).
    pub badges: Vec<PreviewBadge>,
    /// Key-value summary rows (e.g. `("Format", "48 kHz · 24-bit · Stereo")`).
    pub metadata: Vec<(String, String)>,
    /// Optional manual audio audition action (`[ ▶ Play (Space) ]`).
    pub audio_action: Option<PreviewAudioAction>,
    /// Optional selectable sub-items (scenes in a Set or samples in a Folder),
    /// cycled via `[` / `]` or clicked directly with the mouse.
    pub items_header: Option<String>,
    pub items: Vec<PreviewSelectableItem>,
    pub active_item: usize,
    /// Optional waveform strip rendered above the body.
    pub waveform: Option<WaveformPreview>,
    /// Optional section label above the body (e.g. `"01-intro.strudel (42 lines)"`).
    pub body_header: Option<String>,
    /// Scrollable styled body lines (syntax-highlighted code, track list, folder glance, etc.).
    pub body: Vec<Line<'static>>,
    /// Optional footer hint (e.g. `"Snippet: s(\"bd\").bank(\"909-kit\")"`).
    pub action_hint: Option<String>,
    /// True when the underlying file was truncated at `max_bytes`.
    pub truncated: bool,
}

/// Read-only context supplied to [`PreviewProvider::load`] on the preview worker thread.
pub struct PreviewContext<'a> {
    pub path: &'a Path,
    pub is_dir: bool,
    pub is_set_folder: bool,
    pub file_size: Option<u64>,
    pub max_bytes: usize,
    /// Currently selected sub-item index (cycled by `[` / `]` or mouse click in Preview).
    pub selected_sub_item: usize,
    /// Active explorer palette (so syntax/styled providers harmonize with the active theme).
    pub palette: ExplorerPalette,
    /// When `false` (legacy consoles like Windows `conhost.exe`), emit pure 7-bit ASCII
    /// separators, gutters, and hints instead of Unicode glyphs.
    pub unicode_symbols: bool,
    /// Cooperative cancellation flag set whenever the user moves to another entry.
    pub cancelled: &'a AtomicBool,
}

impl PreviewContext<'_> {
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// Open-closed extension point for file and folder previews.
pub trait PreviewProvider: Send + Sync {
    /// Diagnostic provider name.
    fn name(&self) -> &'static str;
    /// Higher priority runs first (domain providers: `100+`; built-ins: `10` / `0`).
    fn priority(&self) -> i32;
    /// Cheap eligibility check (must do zero heavy I/O).
    fn supports(&self, path: &Path, is_dir: bool, is_set_folder: bool) -> bool;
    /// Build a bounded preview document on the background worker thread.
    /// Return `None` to fall through to the next matching provider.
    fn load(&self, ctx: &PreviewContext<'_>) -> Option<PreviewDocument>;
}

/// Priority-ordered registry of [`PreviewProvider`] implementations.
#[derive(Default)]
pub struct PreviewRegistry {
    providers: Vec<Arc<dyn PreviewProvider>>,
}

impl PreviewRegistry {
    pub fn new() -> Self {
        Self {
            providers: Vec::new(),
        }
    }

    /// Registry pre-populated with generic built-in directory, text, and binary fallback providers.
    pub fn with_builtins() -> Self {
        let mut reg = Self::new();
        reg.register(Arc::new(builtins::DirectoryPreviewProvider));
        reg.register(Arc::new(builtins::PlainTextPreviewProvider));
        reg.register(Arc::new(builtins::BinaryFallbackProvider));
        reg
    }

    /// Register a new preview provider (sorted descending by priority).
    pub fn register(&mut self, provider: Arc<dyn PreviewProvider>) {
        self.providers.push(provider);
        self.providers
            .sort_by_key(|p| std::cmp::Reverse(p.priority()));
    }

    /// Load the first matching preview document for `ctx`.
    pub fn load(&self, ctx: &PreviewContext<'_>) -> PreviewDocument {
        let mut doc = None;
        for provider in &self.providers {
            if ctx.is_cancelled() {
                return PreviewDocument::default();
            }
            if provider.supports(ctx.path, ctx.is_dir, ctx.is_set_folder)
                && let Some(loaded) = provider.load(ctx)
            {
                doc = Some(loaded);
                break;
            }
        }
        let mut doc = doc.unwrap_or_else(|| PreviewDocument {
            title: ctx
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_owned(),
            ..PreviewDocument::default()
        });
        if !doc
            .metadata
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("modified"))
            && let Some(when) = latest_modified(ctx.path, ctx.is_dir)
        {
            doc.metadata
                .push(("Modified".to_owned(), format_modified(when)));
        }
        doc
    }
}

/// One soft-wrapped visual row of a preview body document.
#[derive(Clone, Debug)]
pub(crate) struct WrappedPreviewLine {
    pub spans: Vec<(String, Style)>,
    pub plain: String,
    /// True when this row continues the previous source line (so copying across
    /// wrapped rows rejoins without inserting a synthetic newline).
    pub continuation: bool,
}

/// Build preview body visual rows: unwrapped by default (one row per source line
/// for clean horizontal scrolling), or soft-wrapped when `wrap` is `true`.
pub(crate) fn preview_body_lines(
    body: &[Line<'static>],
    max_cols: usize,
    wrap: bool,
) -> Vec<WrappedPreviewLine> {
    if wrap {
        return wrap_preview_body(body, max_cols);
    }
    let mut out = Vec::with_capacity(body.len());
    for line in body {
        let mut spans: Vec<(String, Style)> = Vec::new();
        let mut plain = String::new();
        for span in &line.spans {
            let text = span.content.as_ref();
            if text.is_empty() {
                continue;
            }
            if let Some((last_text, last_style)) = spans.last_mut()
                && *last_style == span.style
            {
                last_text.push_str(text);
            } else {
                spans.push((text.to_owned(), span.style));
            }
            plain.push_str(text);
        }
        out.push(WrappedPreviewLine {
            spans,
            plain,
            continuation: false,
        });
    }
    out
}

/// Maximum display width across all visual preview rows.
pub(crate) fn max_preview_line_width(lines: &[WrappedPreviewLine]) -> usize {
    lines
        .iter()
        .map(|l| unicode_width::UnicodeWidthStr::width(l.plain.as_str()))
        .max()
        .unwrap_or(0)
}

/// Slice styled spans to display columns `[start_col, start_col + width)` for horizontal scrolling.
pub(crate) fn slice_styled_spans(
    spans: &[(String, Style)],
    start_col: usize,
    width: usize,
) -> Vec<(String, Style)> {
    if width == 0 {
        return Vec::new();
    }
    let end_col = start_col.saturating_add(width);
    let mut out: Vec<(String, Style)> = Vec::new();
    let mut col = 0usize;
    for (text, style) in spans {
        for ch in text.chars() {
            let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
            let next = col + cw;
            if next > start_col && col < end_col {
                if let Some((last_text, last_style)) = out.last_mut()
                    && *last_style == *style
                {
                    last_text.push(ch);
                } else {
                    let mut s = String::new();
                    s.push(ch);
                    out.push((s, *style));
                }
            }
            col = next;
            if col >= end_col {
                return out;
            }
        }
    }
    out
}

/// Soft-wrap styled preview lines to `max_cols` display columns.
pub(crate) fn wrap_preview_body(
    body: &[Line<'static>],
    max_cols: usize,
) -> Vec<WrappedPreviewLine> {
    if max_cols == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(body.len());
    for line in body {
        let mut spans: Vec<(String, Style)> = Vec::new();
        let mut plain = String::new();
        let mut col = 0usize;
        let mut continuation = false;
        let mut had_any = false;

        for span in &line.spans {
            let st = span.style;
            for ch in span.content.chars() {
                had_any = true;
                let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
                if col > 0 && col + cw > max_cols {
                    out.push(WrappedPreviewLine {
                        spans: std::mem::take(&mut spans),
                        plain: std::mem::take(&mut plain),
                        continuation,
                    });
                    col = 0;
                    continuation = true;
                }
                if let Some((last_text, last_style)) = spans.last_mut()
                    && *last_style == st
                {
                    last_text.push(ch);
                } else {
                    let mut s = String::new();
                    s.push(ch);
                    spans.push((s, st));
                }
                plain.push(ch);
                col += cw;
            }
        }
        if !had_any || !plain.is_empty() || !continuation {
            out.push(WrappedPreviewLine {
                spans,
                plain,
                continuation,
            });
        }
    }
    out
}

/// Extract the substring of `s` covering display columns `[start_col, end_col)`.
pub(crate) fn slice_by_display_cols(s: &str, start_col: usize, end_col: usize) -> String {
    if start_col >= end_col {
        return String::new();
    }
    let mut out = String::new();
    let mut col = 0usize;
    for ch in s.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        let next = col + cw;
        if next > start_col && col < end_col {
            out.push(ch);
        }
        col = next;
        if col >= end_col {
            break;
        }
    }
    out
}

/// Most recent modification time for `path`. For directories (including Rustel
/// Sets), considers both the folder itself and up to 128 direct child files so
/// editing a score inside a Set updates its Modified timestamp immediately.
pub fn latest_modified(path: &Path, is_dir: bool) -> Option<SystemTime> {
    let own = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    if !is_dir {
        return own;
    }
    let mut newest = own;
    if let Ok(read) = std::fs::read_dir(path) {
        for entry in read.take(128).flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_file()
                && let Ok(t) = meta.modified()
            {
                newest = Some(match newest {
                    Some(prev) if prev >= t => prev,
                    _ => t,
                });
            }
        }
    }
    newest
}

/// Format a `SystemTime` as pure 7-bit ASCII `YYYY-MM-DD (relative)` (or
/// `YYYY-MM-DD` when older than 30 days) for consistent display across all
/// platforms and legacy consoles.
pub fn format_modified(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let date = format!("{year:04}-{month:02}-{day:02}");
    let Ok(age) = SystemTime::now().duration_since(time) else {
        return date;
    };
    let s = age.as_secs();
    if s < 60 {
        format!("{date} (just now)")
    } else if s < 3_600 {
        format!("{date} ({}m ago)", s / 60)
    } else if s < 86_400 {
        format!("{date} ({}h ago)", s / 3_600)
    } else if s < 30 * 86_400 {
        format!("{date} ({}d ago)", s / 86_400)
    } else {
        date
    }
}

/// Howard Hinnant's civil-from-days algorithm (days since 1970-01-01).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}
