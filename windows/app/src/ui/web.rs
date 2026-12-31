//! The "Web Catcher" tab: an embedded Edge (WebView2) view that turns downloads into streams.

use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, Align, Align2, FontId, Id, Key, Layout, Margin, RichText, Sense, Vec2};
use egui_material_icons::icons::*;
use streamplay_core::request::{DEFAULT_USER_AGENT, StreamRequest, is_http_url};
use streamplay_core::sniffer;
use streamplay_core::text::format_bytes;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2_2, ICoreWebView2_4};
use webview2_com::{
    DownloadStartingEventHandler, GetCookiesCompletedHandler, HistoryChangedEventHandler,
    NavigationStartingEventHandler, WebResourceResponseReceivedEventHandler, take_pwstr,
};
use windows::core::{HSTRING, Interface, PWSTR};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder, WebViewExtWindows};

use super::theme;
use crate::platform::Paths;

#[derive(Clone)]
struct Caught {
    request: StreamRequest,
    file_name: String,
    content_length: Option<u64>,
}

enum WebEvent {
    Loading(bool),
    History { url: String, back: bool, forward: bool },
    OpenHere(String),
    Caught(Caught),
}

/// What the view reports with, from inside its callbacks.
#[derive(Clone)]
struct Reporter {
    events: Sender<WebEvent>,
    ctx: egui::Context,
}

impl Reporter {
    fn send(&self, event: WebEvent) {
        let _ = self.events.send(event);
        self.ctx.request_repaint();
    }
}

pub struct WebCatcher {
    // Declared before `context` so the view is dropped first.
    view: Option<WebView>,
    context: WebContext,
    events: Receiver<WebEvent>,
    sender: Sender<WebEvent>,
    address: String,
    loading: bool,
    can_go_back: bool,
    can_go_forward: bool,
    caught: Option<Caught>,
    visible: bool,
    bounds: egui::Rect,
    error: Option<String>,
}

fn read_string(get: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String {
    let mut value = PWSTR::null();
    match get(&mut value) {
        // take_pwstr also frees the string WebView2 allocated.
        Ok(()) => take_pwstr(value),
        Err(_) => String::new(),
    }
}

/// Reads the page's cookies for the link and reports the finished request. Never blocks.
fn report_with_cookies(core: &ICoreWebView2, reporter: &Reporter, mut caught: Caught) {
    let url = caught.request.url.clone();
    let done = reporter.clone();
    let fallback = caught.clone();
    let handler = GetCookiesCompletedHandler::create(Box::new(move |_, list| {
        let mut pairs = Vec::new();
        if let Some(list) = list {
            let mut count = 0;
            // SAFETY: plain COM getters with valid out pointers.
            unsafe {
                list.Count(&mut count)?;
                for index in 0..count {
                    let cookie = list.GetValueAtIndex(index)?;
                    pairs.push(format!("{}={}", read_string(|p| cookie.Name(p)), read_string(|p| cookie.Value(p))));
                }
            }
        }
        caught.request.cookie = (!pairs.is_empty()).then(|| pairs.join("; "));
        done.send(WebEvent::Caught(caught.clone()));
        Ok(())
    }));
    // SAFETY: COM calls on the UI thread that owns the view.
    let asked = unsafe {
        core.cast::<ICoreWebView2_2>()
            .and_then(|c| c.CookieManager())
            .and_then(|manager| manager.GetCookies(&HSTRING::from(url), &handler))
    };
    if asked.is_err() {
        reporter.send(WebEvent::Caught(fallback));
    }
}

fn caught_link(core: &ICoreWebView2, url: String, file_name: String, content_length: Option<u64>) -> Caught {
    // SAFETY: a COM getter on the UI thread.
    let page = read_string(|p| unsafe { core.Source(p) });
    let request = StreamRequest {
        title: Some(file_name.clone()),
        referer: is_http_url(&page).then_some(page),
        ..StreamRequest::new(url)
    };
    Caught { request, file_name, content_length }
}

/// Catches downloads, and videos the browser would otherwise play itself.
fn hook(core: &ICoreWebView2, reporter: &Reporter) -> windows::core::Result<()> {
    let mut token = 0;

    let report = reporter.clone();
    let downloads = DownloadStartingEventHandler::create(Box::new(move |sender, args| {
        let (Some(core), Some(args)) = (sender, args) else { return Ok(()) };
        // SAFETY: COM calls with valid out pointers, on the thread that raised the event.
        unsafe {
            let download = args.DownloadOperation()?;
            let url = read_string(|p| download.Uri(p));
            let disposition = read_string(|p| download.ContentDisposition(p));
            let target = read_string(|p| args.ResultFilePath(p));
            let mut total = -1i64;
            let _ = download.TotalBytesToReceive(&mut total);
            // Nothing is ever saved to disk.
            args.SetCancel(true)?;
            args.SetHandled(true)?;
            if !is_http_url(&url) {
                return Ok(());
            }
            let name = sniffer::parse_content_disposition_filename(Some(&disposition))
                .or_else(|| target.rsplit(['\\', '/']).next().filter(|n| !n.is_empty()).map(str::to_owned))
                .or_else(|| sniffer::extract_url_file_name(Some(&url)))
                .unwrap_or_else(|| "Stream Video".into());
            let caught = caught_link(&core, url, name, u64::try_from(total).ok().filter(|&n| n > 0));
            report_with_cookies(&core, &report, caught);
        }
        Ok(())
    }));
    // SAFETY: registering handlers on the thread that owns the view.
    unsafe { core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(&downloads, &mut token)? };

    // Edge plays MP4 and WebM in the page instead of downloading them, so watch for a navigation
    // that turns out to be a video.
    let navigation: std::rc::Rc<std::cell::RefCell<String>> = std::rc::Rc::default();
    let target = navigation.clone();
    let starting = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            // SAFETY: a COM getter with a valid out pointer.
            *target.borrow_mut() = read_string(|p| unsafe { args.Uri(p) });
        }
        Ok(())
    }));
    // SAFETY: as above.
    unsafe { core.add_NavigationStarting(&starting, &mut token)? };

    let report = reporter.clone();
    let responses = WebResourceResponseReceivedEventHandler::create(Box::new(move |sender, args| {
        let (Some(core), Some(args)) = (sender, args) else { return Ok(()) };
        // SAFETY: COM calls with valid out pointers, on the thread that raised the event.
        unsafe {
            let request = args.Request()?;
            let url = read_string(|p| request.Uri(p));
            if url != *navigation.borrow() || !is_http_url(&url) {
                return Ok(());
            }
            let response = args.Response()?;
            let headers = response.Headers()?;
            let header = |name: &str| {
                let name = HSTRING::from(name);
                read_string(|p| headers.GetHeader(&name, p))
            };
            let kind = header("Content-Type").to_ascii_lowercase();
            if !(kind.starts_with("video/") || kind.contains("matroska")) {
                return Ok(());
            }
            let name = sniffer::parse_content_disposition_filename(Some(&header("Content-Disposition")))
                .or_else(|| sniffer::extract_url_file_name(Some(&url)))
                .unwrap_or_else(|| "Stream Video".into());
            let size = header("Content-Length").parse().ok();
            core.Stop()?;
            let mut back = Default::default();
            core.CanGoBack(&mut back)?;
            if back.as_bool() {
                core.GoBack()?;
            } else {
                core.Navigate(&HSTRING::from("about:blank"))?;
            }
            let caught = caught_link(&core, url, name, size);
            report_with_cookies(&core, &report, caught);
        }
        Ok(())
    }));
    // SAFETY: as above.
    unsafe { core.cast::<ICoreWebView2_2>()?.add_WebResourceResponseReceived(&responses, &mut token)? };

    let report = reporter.clone();
    let history = HistoryChangedEventHandler::create(Box::new(move |sender, _| {
        if let Some(core) = sender {
            let (mut back, mut forward) = Default::default();
            // SAFETY: COM getters with valid out pointers.
            unsafe {
                core.CanGoBack(&mut back)?;
                core.CanGoForward(&mut forward)?;
            }
            // SAFETY: as above.
            let url = read_string(|p| unsafe { core.Source(p) });
            report.send(WebEvent::History { url, back: back.as_bool(), forward: forward.as_bool() });
        }
        Ok(())
    }));
    // SAFETY: as above.
    unsafe { core.add_HistoryChanged(&history, &mut token) }
}

/// A numbered line of the instructions.
fn step(ui: &mut egui::Ui, number: usize, text: &str) {
    let colors = theme::of(ui);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 14.0, colors.secondary_container);
        let font = FontId::new(13.0, theme::bold());
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, number, font, colors.on_secondary_container);
        ui.add_space(4.0);
        ui.add(egui::Label::new(text).wrap());
    });
}

impl WebCatcher {
    pub fn new(paths: &Paths) -> Self {
        let (sender, events) = channel();
        Self {
            view: None,
            context: WebContext::new(Some(paths.webview_data())),
            events,
            sender,
            address: String::new(),
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            caught: None,
            visible: false,
            bounds: egui::Rect::NOTHING,
            error: None,
        }
    }

    /// Hides the native view, which would otherwise stay on top of other screens.
    pub fn hide(&mut self) {
        if self.visible
            && let Some(view) = &self.view
        {
            let _ = view.evaluate_script("document.querySelectorAll('video,audio').forEach(m => m.pause())");
            let _ = view.set_visible(false);
            let _ = view.focus_parent();
        }
        self.visible = false;
    }

    fn create(&mut self, ctx: &egui::Context, frame: &eframe::Frame, url: &str) {
        let reporter = Reporter { events: self.sender.clone(), ctx: ctx.clone() };
        let loads = reporter.clone();
        let windows = reporter.clone();
        let built = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_url(url)
            .with_user_agent(DEFAULT_USER_AGENT)
            .with_visible(false)
            .with_focused(false)
            .with_navigation_handler(|target| is_http_url(&target) || target.starts_with("about:"))
            .with_on_page_load_handler(move |event, _| {
                loads.send(WebEvent::Loading(matches!(event, PageLoadEvent::Started)));
            })
            // Links that ask for a new window open here, as they do on the phone.
            .with_new_window_req_handler(move |target, _| {
                if is_http_url(&target) {
                    windows.send(WebEvent::OpenHere(target));
                }
                NewWindowResponse::Deny
            })
            .build_as_child(frame);
        match built {
            Ok(view) => {
                if let Err(e) = hook(&view.webview(), &reporter) {
                    self.error = Some(format!("Downloads cannot be caught with this WebView2 version: {e}"));
                }
                self.view = Some(view);
                self.bounds = egui::Rect::NOTHING;
            }
            Err(e) => {
                self.error =
                    Some(format!("Could not start the web view. The Microsoft Edge WebView2 Runtime is needed.\n{e}"));
            }
        }
    }

    fn navigate(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let raw = self.address.trim();
        if raw.is_empty() {
            return;
        }
        let url = if is_http_url(raw) { raw.to_owned() } else { format!("https://{raw}") };
        self.address = url.clone();
        self.error = None;
        match &self.view {
            Some(view) => {
                if let Err(e) = view.load_url(&url) {
                    self.error = Some(e.to_string());
                }
            }
            None => self.create(ctx, frame, &url),
        }
    }

    fn drain_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                WebEvent::Loading(loading) => self.loading = loading,
                WebEvent::History { url, back, forward } => {
                    if is_http_url(&url) {
                        self.address = url;
                    }
                    self.can_go_back = back;
                    self.can_go_forward = forward;
                }
                WebEvent::OpenHere(url) => {
                    if let Some(view) = &self.view {
                        let _ = view.load_url(&url);
                    }
                }
                WebEvent::Caught(caught) => {
                    self.loading = false;
                    self.caught = Some(caught);
                }
            }
        }
    }

    /// What the tab shows before any page is open. Returns whether "Open page" was pressed.
    fn onboarding(&self, ui: &mut egui::Ui, height: f32) -> bool {
        let colors = theme::of(ui);
        let mut open = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((height * 0.12).min(72.0));
                theme::icon_tile(ui, ICON_TRAVEL_EXPLORE, 76.0);
                ui.add_space(6.0);
                ui.label(theme::heading("Web Catcher", 24.0));
                let width = ui.available_width().min(460.0);
                let what = "Stream from pages that only offer a download button, even behind a sign-in.";
                ui.allocate_ui(Vec2::new(width, 0.0), |ui| {
                    ui.add(egui::Label::new(RichText::new(what).color(colors.muted)).wrap());
                });
                ui.add_space(8.0);
                ui.allocate_ui_with_layout(Vec2::new(width.min(400.0), 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    for (number, text) in [
                        "Open the page that has the download link",
                        "Click its Download button",
                        "Choose Stream instead. The sign-in cookies come along",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        step(ui, number + 1, text);
                    }
                });
                ui.add_space(10.0);
                let button = ui.add_enabled_ui(!self.address.trim().is_empty(), |ui| {
                    theme::primary_button(ui, Some(ICON_ARROW_FORWARD), "Open page", Vec2::new(180.0, 44.0))
                });
                open = button.inner.clicked();
            });
        });
        open
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) -> Option<StreamRequest> {
        self.drain_events();
        let colors = theme::of(ui);
        let ctx = ui.ctx().clone();
        let mut chosen = None;

        ui.horizontal(|ui| {
            ui.set_height(40.0);
            let arrow = |ui: &mut egui::Ui, enabled: bool, icon: egui_material_icons::MaterialIcon, tip: &str| {
                ui.add_enabled_ui(enabled, |ui| theme::icon_button(ui, icon, 19.0, colors.on_surface, tip)).inner
            };
            if arrow(ui, self.can_go_back, ICON_ARROW_BACK, "Back").clicked()
                && let Some(view) = &self.view
            {
                let _ = view.go_back();
            }
            if arrow(ui, self.can_go_forward, ICON_ARROW_FORWARD, "Forward").clicked()
                && let Some(view) = &self.view
            {
                let _ = view.go_forward();
            }
            let id = Id::unique("address-box");
            let width = (ui.available_width() - 44.0).max(80.0);
            let edit = ui.allocate_ui_with_layout(Vec2::new(width, 40.0), Layout::top_down(Align::Min), |ui| {
                theme::well(ui, id, u8::MAX, |ui| {
                    ui.label(ICON_LANGUAGE.rich_text().size(18.0).color(colors.primary));
                    ui.add(
                        theme::text_box(&mut self.address, id)
                            .hint_text("Enter page URL...")
                            .desired_width(ui.available_width()),
                    )
                })
            });
            let edit = edit.inner;
            // Typing goes to the page until the main window is given the keyboard back. A click must
            // do it too: egui still counts the box as focused after the page was clicked.
            if (edit.clicked() || edit.gained_focus())
                && let Some(view) = &self.view
            {
                let _ = view.focus_parent();
            }
            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.navigate(&ctx, frame);
            }
            if theme::icon_button(ui, ICON_REFRESH, 19.0, colors.on_surface, "Go / Reload").clicked() {
                match &self.view {
                    Some(view) => {
                        let _ = view.reload();
                    }
                    None => self.navigate(&ctx, frame),
                }
            }
        });
        if self.loading {
            let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0), Sense::hover());
            let along = (ui.input(|i| i.time) * 0.8).fract() as f32;
            let width = bar.width() * 0.3;
            let x = bar.left() + along * (bar.width() + width) - width;
            let piece = egui::Rect::from_min_size(egui::pos2(x, bar.top()), Vec2::new(width, 3.0));
            theme::gradient_rect(&ui.painter().with_clip_rect(bar), piece, 1, theme::Gradient::Sunset);
            ctx.request_repaint();
        }
        if let Some(error) = &self.error {
            ui.colored_label(colors.error, error);
        }

        // The native view cannot be drawn over, so the card takes its own strip below it.
        if let Some(caught) = self.caught.clone() {
            let strip = egui::Frame::new().inner_margin(Margin::symmetric(0, 8));
            egui::Panel::bottom("caught").show_separator_line(false).frame(strip).show(ui, |ui| {
                theme::accent_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        theme::icon_tile(ui, ICON_PLAY_ARROW, 44.0);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(theme::heading("Download caught, ready to stream", 14.0));
                            ui.add(egui::Label::new(&caught.file_name).truncate());
                            if let Some(length) = caught.content_length {
                                let cookies =
                                    if caught.request.cookie.is_some() { " \u{2022} Cookies captured" } else { "" };
                                let size = format!("Size: {}{cookies}", format_bytes(length));
                                ui.label(RichText::new(size).small().color(colors.muted));
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        let half = Vec2::new((ui.available_width() - 8.0) / 2.0, 40.0);
                        if theme::button(ui, Some(ICON_CLOSE), "Ignore", half).clicked() {
                            self.caught = None;
                        }
                        if theme::primary_button(ui, Some(ICON_PLAY_ARROW), "Stream instead", half).clicked() {
                            self.caught = None;
                            chosen = Some(caught.request.clone());
                        }
                    });
                });
            });
        }

        let area = ui.available_rect_before_wrap();
        match &self.view {
            Some(view) => {
                let scale = ui.ctx().pixels_per_point();
                if self.bounds != area {
                    let _ = view.set_bounds(Rect {
                        position: PhysicalPosition::new(
                            (area.left() * scale).round() as i32,
                            (area.top() * scale).round() as i32,
                        )
                        .into(),
                        size: PhysicalSize::new(
                            (area.width() * scale).round().max(1.0) as u32,
                            (area.height() * scale).round().max(1.0) as u32,
                        )
                        .into(),
                    });
                    self.bounds = area;
                }
                if !self.visible {
                    let _ = view.set_visible(true);
                    self.visible = true;
                }
            }
            None => {
                if self.onboarding(ui, area.height()) {
                    self.navigate(&ctx, frame);
                }
            }
        }
        chosen
    }
}
