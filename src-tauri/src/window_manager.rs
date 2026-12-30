use crate::engine::DownloadManager;
use crate::media::MediaEngine;
use crate::models::{
    events, AddDownloadRequest, CaptureSessionSnapshot, CaptureSource, ExtensionInterceptPayload,
    ExtensionPairRequestEvent, UpdateInfo,
};
use crate::scheduler::PowerCountdownPayload;
use anyhow::{Context, Result};
use dashmap::DashMap;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Position, Runtime, Size,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use url::Url;

/// Shared Chromium WebView2 flags passed identically to EVERY dynamically built window so
/// all `tauri.localhost` windows share a single CoreWebView2Environment & single Renderer
/// process while keeping GPU hardware acceleration and native occlusion throttling enabled.
#[cfg(windows)]
pub const WEBVIEW2_BROWSER_ARGS: &str = "--renderer-process-limit=1 --disable-background-networking --disable-sync --disable-component-update --disable-domain-reliability --disable-breakpad --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,MediaRouter,OptimizationHints";

const MAIN_WINDOW_WIDTH: f64 = 1280.0;
const MAIN_WINDOW_HEIGHT: f64 = 820.0;
const MAIN_WINDOW_MIN_WIDTH: f64 = 980.0;
const MAIN_WINDOW_MIN_HEIGHT: f64 = 640.0;

const MINI_WIDGET_WIDTH: f64 = 276.0;
const MINI_WIDGET_HEIGHT: f64 = 84.0;

pub const MAX_OPEN_CAPTURE_WINDOWS: usize = 12;
const CASCADE_SLOTS: usize = 8;
const CASCADE_STEP_LOGICAL_PX: f64 = 28.0;

const DIRECT_CAPTURE_WIDTH: f64 = 640.0;
const DIRECT_CAPTURE_HEIGHT: f64 = 540.0;
const DIRECT_CAPTURE_MIN_WIDTH: f64 = 560.0;
const DIRECT_CAPTURE_MIN_HEIGHT: f64 = 440.0;

const MEDIA_CAPTURE_WIDTH: f64 = 900.0;
const MEDIA_CAPTURE_HEIGHT: f64 = 660.0;
const MEDIA_CAPTURE_MIN_WIDTH: f64 = 720.0;
const MEDIA_CAPTURE_MIN_HEIGHT: f64 = 520.0;

const TRANSFER_WIDTH: f64 = 640.0;
const TRANSFER_HEIGHT: f64 = 510.0;
const TRANSFER_MIN_WIDTH: f64 = 540.0;
const TRANSFER_MIN_HEIGHT: f64 = 420.0;

/// Events targeted at the `main` studio window that arrived while `main` was unloaded
/// (destroyed to System Tray) or still finishing initial JS bootstrap. Drained atomically
/// by `consume_pending_main_events` once React registers its event listeners.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingMainEvents {
    pub focus_task_id: Option<String>,
    pub check_update_requested: bool,
    pub clipboard_url: Option<String>,
    pub intercept_payload: Option<ExtensionInterceptPayload>,
    pub extension_pair_request: Option<ExtensionPairRequestEvent>,
    pub power_countdown: Option<PowerCountdownPayload>,
    pub update_available: Option<UpdateInfo>,
}

struct AtomicResetGuard<'a>(&'a AtomicBool);
impl Drop for AtomicResetGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn build_theme_init_script(theme: &str) -> String {
    // Runs synchronously BEFORE first paint in every WebView2 window so Light Mode
    // never flashes dark canvas (FOUC) when opening/recreating windows from tray (P2-02).
    let mode = match theme.trim().to_ascii_lowercase().as_str() {
        "light" => "light",
        "system" => "system",
        _ => "dark",
    };
    format!(
        "(function(){{try{{var m='{mode}';var d=(m==='dark')||(m==='system'&&window.matchMedia&&window.matchMedia('(prefers-color-scheme: dark)').matches);var r=document.documentElement;if(r){{r.classList.toggle('dark',d);r.classList.toggle('light',!d);r.style.colorScheme=d?'dark':'light';}}}}catch(e){{}}}})();"
    )
}

fn apply_webview2_args<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
    theme: &str,
) -> WebviewWindowBuilder<'a, R, M> {
    let b = builder.initialization_script(build_theme_init_script(theme));
    #[cfg(windows)]
    {
        b.additional_browser_args(WEBVIEW2_BROWSER_ARGS)
    }
    #[cfg(not(windows))]
    {
        b
    }
}

/// Coordinates standalone IDM-style capture dialogs (`capture-*`), per-file transfer
/// progress windows (`transfer-*`), and dynamic `main` / `mini-widget` window lifecycles,
/// providing:
/// - Zero-RAM idle tray mode (destroying WebView2 windows on hide & recreating on demand)
/// - Lossless event delivery via `PendingMainEvents` when `main` cold-starts from tray
/// - In-memory storage of sensitive capture payloads (cookies/headers never touch WebView URLs)
/// - URL deduplication so double-clicks / repeated clipboard copies focus the existing dialog
/// - Seamless in-place promotion (`capture-*` -> bound transfer window for `task_id`)
/// - Smart screen-clamped cascading offsets when multiple download windows open concurrently
pub struct WindowCoordinator {
    pending_captures: DashMap<String, CaptureSessionSnapshot>,
    capture_url_to_label: DashMap<String, String>,
    label_to_capture_id: DashMap<String, String>,
    label_to_capture_url: DashMap<String, String>,
    task_to_label: DashMap<String, String>,
    label_to_task: DashMap<String, String>,
    cascade_slot: AtomicUsize,
    main_ready: AtomicBool,
    creating_main: AtomicBool,
    creating_mini: AtomicBool,
    pending_main: Mutex<PendingMainEvents>,
}

impl Default for WindowCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowCoordinator {
    pub fn new() -> Self {
        Self {
            pending_captures: DashMap::new(),
            capture_url_to_label: DashMap::new(),
            label_to_capture_id: DashMap::new(),
            label_to_capture_url: DashMap::new(),
            task_to_label: DashMap::new(),
            label_to_task: DashMap::new(),
            cascade_slot: AtomicUsize::new(0),
            main_ready: AtomicBool::new(false),
            creating_main: AtomicBool::new(false),
            creating_mini: AtomicBool::new(false),
            pending_main: Mutex::new(PendingMainEvents::default()),
        }
    }

    pub fn is_main_ready(&self) -> bool {
        self.main_ready.load(Ordering::Acquire)
    }

    pub fn set_main_ready(&self, ready: bool) {
        self.main_ready.store(ready, Ordering::Release);
    }

    /// Records a pending UI event for `main` while it is destroyed or booting.
    pub fn queue_pending_main<F>(&self, update: F)
    where
        F: FnOnce(&mut PendingMainEvents),
    {
        if let Ok(mut guard) = self.pending_main.lock() {
            update(&mut guard);
        }
    }

    /// Marks `main` as ready to receive live Tauri events and atomically drains all queued events.
    pub fn take_pending_main_events_and_mark_ready(&self) -> PendingMainEvents {
        let mut guard = self
            .pending_main
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let drained = std::mem::take(&mut *guard);
        self.main_ready.store(true, Ordering::Release);
        drained
    }

    /// Dispatches an event immediately to `main` if it exists and is mounted; otherwise
    /// stores it in `PendingMainEvents` so it is delivered immediately upon `main` bootstrap.
    pub fn emit_or_queue_main<T, F>(
        &self,
        app: &AppHandle,
        event_name: &str,
        payload: T,
        queue_fn: F,
    ) where
        T: Serialize + Clone,
        F: FnOnce(&mut PendingMainEvents, T),
    {
        if self.is_main_ready() && app.get_webview_window("main").is_some() {
            let _ = app.emit_to("main", event_name, payload);
        } else {
            self.queue_pending_main(|pending| queue_fn(pending, payload));
        }
    }

    pub fn get_capture_session(&self, capture_id: &str) -> Option<CaptureSessionSnapshot> {
        self.pending_captures.get(capture_id).map(|v| v.clone())
    }

    pub fn dismiss_capture_session(&self, capture_id: &str) {
        self.pending_captures.remove(capture_id);
        let matching_label = self
            .label_to_capture_id
            .iter()
            .find(|entry| entry.value() == capture_id)
            .map(|entry| entry.key().clone());
        if let Some(label) = matching_label {
            self.label_to_capture_id.remove(&label);
            if let Some((_, norm_url)) = self.label_to_capture_url.remove(&label) {
                self.capture_url_to_label
                    .remove_if(&norm_url, |_, existing| existing == &label);
            }
        }
    }

    pub fn find_existing_capture_label(&self, raw_url: &str) -> Option<String> {
        let key = normalize_capture_url(raw_url);
        self.capture_url_to_label.get(&key).map(|v| v.clone())
    }

    pub fn open_capture_count(&self) -> usize {
        self.label_to_capture_id.len()
    }

    pub fn register_capture_window(&self, label: String, session: CaptureSessionSnapshot) {
        let capture_id = session.capture_id.clone();
        let norm_url = normalize_capture_url(&session.payload.url);
        self.pending_captures.insert(capture_id.clone(), session);
        self.capture_url_to_label
            .insert(norm_url.clone(), label.clone());
        self.label_to_capture_id.insert(label.clone(), capture_id);
        self.label_to_capture_url.insert(label, norm_url);
    }

    pub fn find_task_window_label(&self, task_id: &str) -> Option<String> {
        self.task_to_label.get(task_id).map(|v| v.clone())
    }

    pub fn register_task_window(&self, task_id: String, label: String) {
        self.task_to_label.insert(task_id.clone(), label.clone());
        self.label_to_task.insert(label, task_id);
    }

    /// Promotes an open `capture-*` window into the canonical transfer progress window
    /// for `task_id` and immediately scrubs its pending capture session (including cookies).
    pub fn promote_capture_window(&self, label: &str, capture_id: &str, task_id: &str) {
        self.pending_captures.remove(capture_id);
        self.label_to_capture_id.remove(label);
        if let Some((_, norm_url)) = self.label_to_capture_url.remove(label) {
            self.capture_url_to_label
                .remove_if(&norm_url, |_, existing| existing == label);
        }

        // If another label was previously mapped to this task_id, replace it cleanly.
        if let Some(prev_label) = self
            .task_to_label
            .insert(task_id.to_string(), label.to_string())
        {
            if prev_label != label {
                self.label_to_task
                    .remove_if(&prev_label, |_, existing| existing == task_id);
            }
        }
        self.label_to_task
            .insert(label.to_string(), task_id.to_string());
    }

    /// Cleans up all in-memory capture/task mappings when a secondary window is destroyed.
    pub fn on_window_destroyed(&self, label: &str) {
        if let Some((_, capture_id)) = self.label_to_capture_id.remove(label) {
            self.pending_captures.remove(&capture_id);
        }
        if let Some((_, norm_url)) = self.label_to_capture_url.remove(label) {
            self.capture_url_to_label
                .remove_if(&norm_url, |_, existing| existing == label);
        }
        if let Some((_, task_id)) = self.label_to_task.remove(label) {
            self.task_to_label
                .remove_if(&task_id, |_, existing| existing == label);
        }
        if self.label_to_capture_id.is_empty() && self.label_to_task.is_empty() {
            self.cascade_slot.store(0, Ordering::Release);
        }
    }

    pub fn next_cascade_index(&self) -> usize {
        if self.label_to_capture_id.is_empty() && self.label_to_task.is_empty() {
            self.cascade_slot.store(1, Ordering::Release);
            return 0;
        }
        self.cascade_slot.fetch_add(1, Ordering::AcqRel) % CASCADE_SLOTS
    }
}

/// Normalizes a URL for capture-window deduplication:
/// lowercases scheme & host and strips trailing slash on non-root paths while preserving
/// case-sensitive paths and query tokens (e.g. signed CDN/S3 links).
pub fn normalize_capture_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(mut parsed) = Url::parse(trimmed) {
        let path = parsed.path().to_string();
        if path.len() > 1 && path.ends_with('/') {
            parsed.set_path(path.trim_end_matches('/'));
        }
        return parsed.to_string();
    }
    trimmed.to_string()
}

/// Pure geometry helper computing a screen-clamped cascaded physical position around the
/// center of a monitor work area so multiple concurrent IDM windows stack neatly without
/// ever spawning off-screen.
#[allow(clippy::too_many_arguments)]
pub fn compute_cascaded_position(
    work_x: i32,
    work_y: i32,
    work_w: i32,
    work_h: i32,
    win_w_phys: i32,
    win_h_phys: i32,
    slot: usize,
    scale_factor: f64,
) -> (i32, i32) {
    let step = (CASCADE_STEP_LOGICAL_PX * scale_factor.max(0.5)).round() as i32;
    let centered_x = work_x + (work_w - win_w_phys) / 2;
    let centered_y = work_y + (work_h - win_h_phys) / 2;

    // Offset smoothly around center so slot 0 sits centered and slots 1..7 cascade diagonally.
    let offset = (slot % CASCADE_SLOTS) as i32 * step;
    let raw_x = centered_x + offset;
    let raw_y = centered_y + offset;

    let min_x = work_x;
    let min_y = work_y;
    let max_x = (work_x + work_w - win_w_phys).max(min_x);
    let max_y = (work_y + work_h - win_h_phys).max(min_y);

    (raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y))
}

fn position_cascaded_window(
    app: &AppHandle,
    win: &WebviewWindow,
    logical_w: f64,
    logical_h: f64,
    slot: usize,
) {
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let win_w = (logical_w * scale).round() as i32;
        let win_h = (logical_h * scale).round() as i32;
        let (x, y) = compute_cascaded_position(
            area.position.x,
            area.position.y,
            area.size.width as i32,
            area.size.height as i32,
            win_w,
            win_h,
            slot,
            scale,
        );
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(x, y)));
    } else {
        let _ = win.center();
    }
}

fn focus_window(win: &WebviewWindow) {
    let _ = win.show();
    if win.is_minimized().unwrap_or(false) {
        let _ = win.unminimize();
    }
    let _ = win.set_focus();
}

/// Creates or focuses the `main` studio window dynamically (serialized by an atomic guard
/// so rapid tray double-clicks never attempt to construct two `main` windows concurrently).
pub fn open_or_focus_main_window(
    app: &AppHandle,
    coordinator: &WindowCoordinator,
    theme: &str,
) -> Result<()> {
    if let Some(existing) = app.get_webview_window("main") {
        focus_window(&existing);
        return Ok(());
    }

    if coordinator
        .creating_main
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(());
    }
    let _guard = AtomicResetGuard(&coordinator.creating_main);

    if let Some(existing) = app.get_webview_window("main") {
        focus_window(&existing);
        return Ok(());
    }

    coordinator.set_main_ready(false);

    let win = apply_webview2_args(
        WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into())),
        theme,
    )
    .title("Min Downloader")
    .inner_size(MAIN_WINDOW_WIDTH, MAIN_WINDOW_HEIGHT)
    .min_inner_size(MAIN_WINDOW_MIN_WIDTH, MAIN_WINDOW_MIN_HEIGHT)
    .center()
    .resizable(true)
    .decorations(false)
    .transparent(true)
    .shadow(true)
    .visible(false)
    .disable_drag_drop_handler()
    .build()
    .context("Failed to create main studio window")?;

    crate::apply_glass_window_effects(&win, theme);
    focus_window(&win);
    Ok(())
}

/// Creates or focuses the floating `mini-widget` (Mini Dropzone) on demand so it consumes
/// 0 MB RAM whenever disabled.
pub fn open_or_focus_mini_widget(
    app: &AppHandle,
    coordinator: &WindowCoordinator,
    theme: &str,
) -> Result<()> {
    if let Some(existing) = app.get_webview_window("mini-widget") {
        focus_window(&existing);
        return Ok(());
    }

    if coordinator
        .creating_mini
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(());
    }
    let _guard = AtomicResetGuard(&coordinator.creating_mini);

    if let Some(existing) = app.get_webview_window("mini-widget") {
        focus_window(&existing);
        return Ok(());
    }

    let win = apply_webview2_args(
        WebviewWindowBuilder::new(
            app,
            "mini-widget",
            WebviewUrl::App("index.html?window=mini-widget".into()),
        ),
        theme,
    )
    .title("Min Dropzone")
    .inner_size(MINI_WIDGET_WIDTH, MINI_WIDGET_HEIGHT)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .visible(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .disable_drag_drop_handler()
    .build()
    .context("Failed to create Mini Dropzone window")?;

    let target_theme = match theme {
        "dark" => Some(tauri::Theme::Dark),
        "light" => Some(tauri::Theme::Light),
        _ => None,
    };
    let _ = win.set_theme(target_theme);
    focus_window(&win);
    Ok(())
}

/// Destroys the floating `mini-widget` WebView2 window completely so all renderer memory
/// is released immediately when hidden.
pub fn close_mini_widget(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("mini-widget") {
        let _ = win.destroy();
    }
}

/// Shows (creating on demand) or destroys `mini-widget` to match `visible`.
pub fn set_mini_widget_visible(
    app: &AppHandle,
    coordinator: &WindowCoordinator,
    visible: bool,
    theme: &str,
) -> Result<()> {
    if visible {
        open_or_focus_mini_widget(app, coordinator, theme)
    } else {
        close_mini_widget(app);
        Ok(())
    }
}

/// Unified IDM-style capture routing entrypoint used by Browser Extension RPC,
/// Clipboard Watcher, and Mini Dropzone.
pub async fn handle_captured_link(
    app: AppHandle,
    manager: Arc<DownloadManager>,
    _media: Arc<MediaEngine>,
    coordinator: Arc<WindowCoordinator>,
    payload: ExtensionInterceptPayload,
    source: CaptureSource,
) {
    let settings = manager.get_settings();
    let is_media = payload.is_media_stream.unwrap_or(false);

    // 1. Respect user opting out of standalone IDM capture windows (or clipboard popup)
    if !settings.standalone_capture_window
        || (source == CaptureSource::Clipboard && !settings.clipboard_popup_enabled)
    {
        if source == CaptureSource::Clipboard {
            coordinator.emit_or_queue_main(
                &app,
                events::CLIPBOARD_URL,
                payload.url,
                |pending, url| pending.clipboard_url = Some(url),
            );
        } else {
            coordinator.emit_or_queue_main(
                &app,
                events::INTERCEPT_DOWNLOAD,
                payload,
                |pending, p| pending.intercept_payload = Some(p),
            );
            crate::reveal_main_window(&app);
        }
        return;
    }

    // 2. Quick Download mode (skip confirm dialog for direct files; media streams still prompt for quality/tracks)
    if settings.skip_capture_dialog && !is_media {
        let req = AddDownloadRequest {
            url: payload.url.trim().to_string(),
            file_name: payload.file_name.clone(),
            start_immediately: Some(true),
            referer: payload.referer.clone(),
            user_agent: payload.user_agent.clone(),
            cookies: payload.cookies.clone(),
            is_media_stream: Some(false),
            ..Default::default()
        };
        match manager.add_download(req).await {
            Ok(task) => {
                if let Err(err) =
                    open_or_focus_transfer_window(&app, &coordinator, &settings.theme, &task.id)
                {
                    tracing::warn!(
                        "Quick-capture started task {} but failed to open transfer window: {}",
                        task.id,
                        err
                    );
                }
                return;
            }
            Err(err) => {
                tracing::warn!(
                    "Quick-capture add_download failed for {} ({}); falling back to Capture Dialog",
                    payload.url,
                    err
                );
                let _ = open_or_focus_capture_window(
                    &app,
                    &coordinator,
                    &settings.theme,
                    payload,
                    source,
                    Some(format!("{err:#}")),
                );
                return;
            }
        }
    }

    // 3. Default IDM 2-Stage Capture Dialog (Confirm -> seamless 0ms morph to Transfer Progress)
    if let Err(err) = open_or_focus_capture_window(
        &app,
        &coordinator,
        &settings.theme,
        payload.clone(),
        source,
        None,
    ) {
        tracing::warn!(
            "Failed to open standalone capture dialog ({}); falling back to main window",
            err
        );
        coordinator.emit_or_queue_main(
            &app,
            events::INTERCEPT_DOWNLOAD,
            payload,
            |pending, p| pending.intercept_payload = Some(p),
        );
        crate::reveal_main_window(&app);
    }
}

/// Opens a new standalone `capture-*` dialog window, or focuses the existing one if the
/// same URL is already open for confirmation.
pub fn open_or_focus_capture_window(
    app: &AppHandle,
    coordinator: &WindowCoordinator,
    theme: &str,
    payload: ExtensionInterceptPayload,
    source: CaptureSource,
    initial_error: Option<String>,
) -> Result<String> {
    if let Some(existing_label) = coordinator.find_existing_capture_label(&payload.url) {
        if let Some(win) = app.get_webview_window(&existing_label) {
            focus_window(&win);
            return Ok(existing_label);
        }
        // Window was already closed outside our event hook — clean stale entry and continue.
        coordinator.on_window_destroyed(&existing_label);
    }

    if coordinator.open_capture_count() >= MAX_OPEN_CAPTURE_WINDOWS {
        anyhow::bail!(
            "Maximum concurrent capture dialogs ({MAX_OPEN_CAPTURE_WINDOWS}) reached"
        );
    }

    let capture_id = uuid::Uuid::new_v4().to_string();
    let short_id: String = capture_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(12)
        .collect();
    let label = format!("capture-{short_id}");

    let is_media = payload.is_media_stream.unwrap_or(false);
    let (width, height, min_w, min_h) = if is_media {
        (
            MEDIA_CAPTURE_WIDTH,
            MEDIA_CAPTURE_HEIGHT,
            MEDIA_CAPTURE_MIN_WIDTH,
            MEDIA_CAPTURE_MIN_HEIGHT,
        )
    } else {
        (
            DIRECT_CAPTURE_WIDTH,
            DIRECT_CAPTURE_HEIGHT,
            DIRECT_CAPTURE_MIN_WIDTH,
            DIRECT_CAPTURE_MIN_HEIGHT,
        )
    };

    let display_name = payload
        .file_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            payload
                .tab_title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("Tải tệp mới");

    let title = format!("Min Downloader — {display_name}");
    let slot = coordinator.next_cascade_index();

    let session = CaptureSessionSnapshot {
        capture_id: capture_id.clone(),
        source,
        payload,
        created_at_ms: chrono::Utc::now().timestamp_millis(),
        initial_error,
    };

    // Store full session (including cookies/headers) strictly in Rust memory BEFORE building WebView.
    coordinator.register_capture_window(label.clone(), session);

    let url = format!("index.html?window=capture-dialog&captureId={capture_id}");
    let build_res = apply_webview2_args(
        WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into())),
        theme,
    )
    .title(&title)
    .inner_size(width, height)
    .min_inner_size(min_w, min_h)
    .decorations(false)
    .transparent(true)
    .shadow(true)
    .always_on_top(true)
    .visible(false)
    .build()
    .with_context(|| format!("Failed to build capture window {label}"));

    let win = match build_res {
        Ok(w) => w,
        Err(err) => {
            coordinator.on_window_destroyed(&label);
            return Err(err);
        }
    };

    position_cascaded_window(app, &win, width, height, slot);
    crate::apply_glass_window_effects(&win, theme);
    focus_window(&win);

    Ok(label)
}

/// Opens a standalone per-file transfer progress window for `task_id`, or focuses an
/// already-open window bound to `task_id` (including promoted `capture-*` windows).
pub fn open_or_focus_transfer_window(
    app: &AppHandle,
    coordinator: &WindowCoordinator,
    theme: &str,
    task_id: &str,
) -> Result<String> {
    // 1. Check registry first (catches both promoted `capture-*` windows and `transfer-*` windows)
    if let Some(bound_label) = coordinator.find_task_window_label(task_id) {
        if let Some(existing) = app.get_webview_window(&bound_label) {
            focus_window(&existing);
            return Ok(bound_label);
        }
        coordinator.on_window_destroyed(&bound_label);
    }

    let safe_id: String = task_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(24)
        .collect();
    let suffix = if safe_id.is_empty() {
        "active".to_string()
    } else {
        safe_id
    };
    let label = format!("transfer-{suffix}");

    if let Some(existing) = app.get_webview_window(&label) {
        coordinator.register_task_window(task_id.to_string(), label.clone());
        focus_window(&existing);
        return Ok(label);
    }

    let encoded_id: String = url::form_urlencoded::byte_serialize(task_id.as_bytes()).collect();
    let url = format!("index.html?window=transfer-popup&taskId={encoded_id}");
    let slot = coordinator.next_cascade_index();

    // Register before build; clean up if build fails.
    coordinator.register_task_window(task_id.to_string(), label.clone());

    let build_res = apply_webview2_args(
        WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into())),
        theme,
    )
    .title("Min Downloader — Tiến độ tải trực tiếp")
    .inner_size(TRANSFER_WIDTH, TRANSFER_HEIGHT)
    .min_inner_size(TRANSFER_MIN_WIDTH, TRANSFER_MIN_HEIGHT)
    .decorations(false)
    .transparent(true)
    .shadow(true)
    .always_on_top(false)
    .visible(false)
    .build()
    .with_context(|| format!("Failed to build transfer window {label}"));

    let win = match build_res {
        Ok(w) => w,
        Err(err) => {
            coordinator.on_window_destroyed(&label);
            return Err(err);
        }
    };

    position_cascaded_window(app, &win, TRANSFER_WIDTH, TRANSFER_HEIGHT, slot);
    crate::apply_glass_window_effects(&win, theme);
    focus_window(&win);

    Ok(label)
}

/// Promotes an active `capture-*` window in-place into a normal per-file Transfer Progress
/// window: binds `task_id`, scrubs RAM cookies, updates title, relaxes always-on-top so the
/// user can browse behind it, and resizes down if it was wide for Media Grabber.
pub fn promote_capture_window_in_place(
    coordinator: &WindowCoordinator,
    win: &WebviewWindow,
    capture_id: &str,
    task_id: &str,
    file_name: &str,
) {
    let label = win.label().to_string();
    coordinator.promote_capture_window(&label, capture_id, task_id);

    let _ = win.set_always_on_top(false);
    let clean_name = file_name.trim();
    if !clean_name.is_empty() {
        let _ = win.set_title(&format!("0.0% — {clean_name} — Min Downloader"));
    }

    // If this window was opened in wide Media Grabber dimensions, smoothly size back to transfer dimensions.
    if let (Ok(phys_size), Ok(scale)) = (win.inner_size(), win.scale_factor()) {
        let logical_w = phys_size.width as f64 / scale.max(0.5);
        if logical_w > 700.0 {
            let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(
                TRANSFER_MIN_WIDTH,
                TRANSFER_MIN_HEIGHT,
            ))));
            let _ = win.set_size(Size::Logical(LogicalSize::new(
                TRANSFER_WIDTH,
                TRANSFER_HEIGHT,
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_session(id: &str, url: &str) -> CaptureSessionSnapshot {
        CaptureSessionSnapshot {
            capture_id: id.to_string(),
            source: CaptureSource::Extension,
            payload: ExtensionInterceptPayload {
                url: url.to_string(),
                page_url: None,
                file_name: Some("archive.zip".to_string()),
                file_size: Some(1024),
                mime_type: None,
                referer: Some("https://example.com/".to_string()),
                user_agent: None,
                cookies: Some("session=secret_cookie_value".to_string()),
                tab_title: None,
                is_media_stream: Some(false),
                sniffed_subtitles: None,
            },
            created_at_ms: 1_700_000_000_000,
            initial_error: None,
        }
    }

    #[test]
    fn test_normalize_capture_url_dedups_host_case_and_trailing_slash() {
        assert_eq!(
            normalize_capture_url("https://CDN.Example.COM/Files/Archive.ZIP/"),
            normalize_capture_url("https://cdn.example.com/Files/Archive.ZIP")
        );
        // Preserve query token case sensitivity
        assert_ne!(
            normalize_capture_url("https://cdn.example.com/dl?token=AbC"),
            normalize_capture_url("https://cdn.example.com/dl?token=abc")
        );
    }

    #[test]
    fn test_capture_session_dedup_promote_scrubs_cookies_and_binds_task() {
        let coord = WindowCoordinator::new();
        let sess = sample_session("cap-1", "https://cdn.example.com/file.zip/");
        coord.register_capture_window("capture-abc".to_string(), sess);

        // Deduplication matches normalized URL
        assert_eq!(
            coord.find_existing_capture_label("https://CDN.example.com/file.zip"),
            Some("capture-abc".to_string())
        );
        assert!(coord.get_capture_session("cap-1").is_some());

        // Promoting scrubs pending capture session (cookies) and binds task_id -> window label
        coord.promote_capture_window("capture-abc", "cap-1", "task-42");
        assert!(coord.get_capture_session("cap-1").is_none());
        assert!(coord
            .find_existing_capture_label("https://cdn.example.com/file.zip")
            .is_none());
        assert_eq!(
            coord.find_task_window_label("task-42"),
            Some("capture-abc".to_string())
        );

        // Destroying window clears task registry and resets cascade slot
        coord.on_window_destroyed("capture-abc");
        assert!(coord.find_task_window_label("task-42").is_none());
        assert_eq!(coord.next_cascade_index(), 0);
    }

    #[test]
    fn test_window_destroy_scrubs_unconfirmed_capture_session() {
        let coord = WindowCoordinator::new();
        let sess = sample_session("cap-2", "https://cdn.example.com/installer.exe");
        coord.register_capture_window("capture-xyz".to_string(), sess);
        assert_eq!(coord.open_capture_count(), 1);

        coord.on_window_destroyed("capture-xyz");
        assert_eq!(coord.open_capture_count(), 0);
        assert!(coord.get_capture_session("cap-2").is_none());
        assert!(coord
            .find_existing_capture_label("https://cdn.example.com/installer.exe")
            .is_none());
    }

    #[test]
    fn test_compute_cascaded_position_clamps_within_work_area() {
        // 1920x1080 monitor at 1.0 scale, 640x500 window
        let (x0, y0) = compute_cascaded_position(0, 0, 1920, 1080, 640, 500, 0, 1.0);
        assert_eq!((x0, y0), (640, 290));

        let (x1, y1) = compute_cascaded_position(0, 0, 1920, 1080, 640, 500, 1, 1.0);
        assert_eq!((x1, y1), (668, 318));

        // Tiny monitor work area: must stay clamped inside [work_x, work_x + work_w - win_w]
        let (xc, yc) = compute_cascaded_position(100, 50, 700, 520, 640, 500, 7, 1.0);
        assert!((100..=160).contains(&xc));
        assert!((50..=70).contains(&yc));
    }

    #[test]
    fn test_pending_main_events_queue_drain_and_ready_lifecycle() {
        let coord = WindowCoordinator::new();
        assert!(!coord.is_main_ready());

        coord.queue_pending_main(|p| {
            p.focus_task_id = Some("task-99".to_string());
            p.check_update_requested = true;
            p.clipboard_url = Some("https://example.com/archive.zip".to_string());
        });

        let drained = coord.take_pending_main_events_and_mark_ready();
        assert!(coord.is_main_ready());
        assert_eq!(drained.focus_task_id.as_deref(), Some("task-99"));
        assert!(drained.check_update_requested);
        assert_eq!(
            drained.clipboard_url.as_deref(),
            Some("https://example.com/archive.zip")
        );

        // Subsequent drain must be empty
        let second = coord.take_pending_main_events_and_mark_ready();
        assert!(second.focus_task_id.is_none());
        assert!(!second.check_update_requested);
        assert!(second.clipboard_url.is_none());

        // Simulating main window destroy resets ready flag
        coord.set_main_ready(false);
        assert!(!coord.is_main_ready());
    }
}
