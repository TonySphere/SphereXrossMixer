#![windows_subsystem = "windows"]

mod audio;
mod theme;

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Instant;

use audio::{
    get_device_volume_and_mute, init_com_sta, list_output_devices, set_device_volume,
    set_device_volume_and_mute, set_windows_default_device, to_wide, toggle_device_mute,
    trigger_media_play_pause, AudioMirror, AudioOutputDevice, AudioSessions,
};
use theme::{
    draw_bitmap_alpha, draw_pill_button, draw_rounded_box, draw_selector_capsule,
    load_embedded_bitmap_height, rgb, LoadedBitmap, EMBEDDED_LOGO_PNG, EMBEDDED_XROSS_PNG, PALETTE,
};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect,
    InvalidateRect, LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode, SetTextColor,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_LEFT,
    DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_NORMAL, FW_SEMIBOLD,
    HBRUSH, HDC, HFONT, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW, LoadImageW, PostMessageW,
    PostQuitMessage, RegisterClassW, SendMessageW, SetCursor, SetForegroundWindow,
    SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TrackPopupMenu, TranslateMessage, BS_OWNERDRAW, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, HICON, HMENU, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDC_SIZENWSE, IMAGE_ICON,
    LR_DEFAULTSIZE, LWA_ALPHA, MF_STRING, MSG, SM_CXSCREEN, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_RBUTTONUP, WM_SETFONT, WM_SETICON, WM_TIMER, WNDCLASSW, WINDOW_STYLE, WS_CAPTION, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

const APP_TITLE: &str = "SphereXrossMixer";
const NONE_OUT1: &str = "Seleccionar auricular";
const NONE_OUT2: &str = "Seleccionar altavoz";
const WM_MOUSELEAVE: u32 = 0x02A3;

const INIT_W: i32 = 640;
const INIT_H: i32 = 266;
const MIN_W: i32 = 548;
const MIN_H: i32 = 252;

const TIMER_XROSS: usize = 1;
const TIMER_REFRESH_MASTER: usize = 2;
const TIMER_DELAYED_REFRESH_APPS: usize = 3;
const TIMER_DELAYED_MIRROR: usize = 4;
const TIMER_FLASH_CLEAR: usize = 5;

const WM_TRAY_ICON: u32 = WM_APP + 1;
const WM_DROPDOWN_PICKED: u32 = WM_APP + 2;
const TRAY_ICON_ID: u32 = 2001;

const CMD_TRAY_SHOW: usize = 3001;
const CMD_TRAY_EXIT: usize = 3002;

const ID_CLOSE_EXIT: i32 = 4001;
const ID_CLOSE_MIN: i32 = 4002;
const ID_CLOSE_CANCEL: i32 = 4003;

static POPUP_HOVER_IDX: AtomicI32 = AtomicI32::new(-1);

#[derive(Clone, Copy, PartialEq, Eq)]
enum DropdownKind {
    Out1 = 1,
    Out2 = 2,
    AppLeft = 3,
    AppRight = 4,
}

impl DropdownKind {
    fn from_usize(v: usize) -> Option<Self> {
        match v {
            1 => Some(Self::Out1),
            2 => Some(Self::Out2),
            3 => Some(Self::AppLeft),
            4 => Some(Self::AppRight),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HoverTarget {
    None,
    Close,
    Minimize,
    Out1,
    Out2,
    AppLeft,
    AppRight,
    HintLeft,
    HintRight,
    Refresh,
    Crossfader,
    XrossBtn,
    AppLeftVol,
    AppRightVol,
    Out1Mute,
    Out1Slider,
    Out2Mute,
    Out2Slider,
    ResizeGrip,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    WindowMove,
    WindowResize,
    Crossfader,
    AppLeftVol,
    AppRightVol,
    Out1Volume,
    Out2Volume,
}

struct Layout {
    header: RECT,
    btn_close: RECT,
    btn_min: RECT,
    combo_out2: RECT,
    lbl_spk2: RECT,
    combo_out1: RECT,
    lbl_spk1: RECT,
    combo_left: RECT,
    lbl_vol_left: RECT,
    hint_left: RECT,
    btn_refresh: RECT,
    combo_right: RECT,
    lbl_vol_right: RECT,
    hint_right: RECT,
    crossfader_track: RECT,
    app_l_card: RECT,
    app_l_lbl: RECT,
    app_l_slider: RECT,
    app_l_pct: RECT,
    xross_btn: RECT,
    app_r_card: RECT,
    app_r_lbl: RECT,
    app_r_slider: RECT,
    app_r_pct: RECT,
    dev1_card: RECT,
    dev1_mute: RECT,
    dev1_slider: RECT,
    dev1_pct: RECT,
    dev2_card: RECT,
    dev2_mute: RECT,
    dev2_slider: RECT,
    dev2_pct: RECT,
    resize_grip: RECT,
}

impl Layout {
    fn compute(w: i32, h: i32) -> Self {
        let header_h = 36;
        let btn_w = 28;

        let btn_close = RECT {
            left: w - btn_w - 6,
            top: 5,
            right: w - 6,
            bottom: header_h - 5,
        };
        let btn_min = RECT {
            left: btn_close.left - btn_w - 4,
            top: 5,
            right: btn_close.left - 4,
            bottom: header_h - 5,
        };

        let out_combo_w = ((w - 246) / 2).clamp(128, 166);
        let combo_out2 = RECT {
            left: btn_min.left - out_combo_w - 8,
            top: 6,
            right: btn_min.left - 8,
            bottom: header_h - 6,
        };
        let lbl_spk2 = RECT {
            left: combo_out2.left - 28,
            top: 6,
            right: combo_out2.left - 2,
            bottom: header_h - 6,
        };
        let combo_out1 = RECT {
            left: lbl_spk2.left - out_combo_w - 4,
            top: 6,
            right: lbl_spk2.left - 4,
            bottom: header_h - 6,
        };
        let lbl_spk1 = RECT {
            left: combo_out1.left - 20,
            top: 6,
            right: combo_out1.left - 2,
            bottom: header_h - 6,
        };

        // App row
        let app_y = header_h + 12;
        let app_h = 26;
        let app_combo_w = ((w - 170) / 2).clamp(138, 195);

        let combo_left = RECT {
            left: 14,
            top: app_y,
            right: 14 + app_combo_w,
            bottom: app_y + app_h,
        };
        let lbl_vol_left = RECT {
            left: combo_left.right + 6,
            top: app_y,
            right: combo_left.right + 44,
            bottom: app_y + app_h,
        };
        let hint_left = RECT {
            left: 18,
            top: combo_left.bottom + 3,
            right: 130,
            bottom: combo_left.bottom + 18,
        };

        let combo_right = RECT {
            left: w - 14 - app_combo_w,
            top: app_y,
            right: w - 14,
            bottom: app_y + app_h,
        };
        let lbl_vol_right = RECT {
            left: combo_right.left - 44,
            top: app_y,
            right: combo_right.left - 6,
            bottom: app_y + app_h,
        };
        let hint_right = RECT {
            left: w - 130,
            top: combo_right.bottom + 3,
            right: w - 18,
            bottom: combo_right.bottom + 18,
        };

        let btn_refresh = RECT {
            left: (w / 2) - 14,
            top: app_y,
            right: (w / 2) + 14,
            bottom: app_y + app_h,
        };

        // Crossfader track
        let cf_y = hint_left.bottom + 6;
        let crossfader_track = RECT {
            left: 16,
            top: cf_y,
            right: w - 16,
            bottom: cf_y + 32,
        };

        // Middle row: BOTH App I & App D volume sliders stacked on the LEFT side (for Auricular / Salida 1),
        // with the pure clean floating Xross icon dead-center under the crossfader.
        let mid_y = crossfader_track.bottom + 6;
        let app_v_h = 25;
        let app_v_gap = 6;
        let block_h = app_v_h * 2 + app_v_gap; // 56px

        let xross_w = 56;
        let xross_h = 44;
        let xross_btn = RECT {
            left: (w - xross_w) / 2,
            top: mid_y + (block_h - xross_h) / 2,
            right: (w + xross_w) / 2,
            bottom: mid_y + (block_h - xross_h) / 2 + xross_h,
        };

        let left_margin = 14;
        let right_margin = 22;
        let left_block_right = xross_btn.left - 14;

        let app_l_card = RECT {
            left: left_margin,
            top: mid_y,
            right: left_block_right,
            bottom: mid_y + app_v_h,
        };
        let app_l_lbl = RECT {
            left: app_l_card.left + 9,
            top: app_l_card.top,
            right: app_l_card.left + 46,
            bottom: app_l_card.bottom,
        };
        let app_l_pct = RECT {
            left: app_l_card.right - 40,
            top: app_l_card.top,
            right: app_l_card.right - 8,
            bottom: app_l_card.bottom,
        };
        let app_l_slider = RECT {
            left: app_l_lbl.right + 4,
            top: app_l_card.top + 2,
            right: app_l_pct.left - 4,
            bottom: app_l_card.bottom - 2,
        };

        let app_r_top = app_l_card.bottom + app_v_gap;
        let app_r_card = RECT {
            left: left_margin,
            top: app_r_top,
            right: left_block_right,
            bottom: app_r_top + app_v_h,
        };
        let app_r_lbl = RECT {
            left: app_r_card.left + 9,
            top: app_r_card.top,
            right: app_r_card.left + 46,
            bottom: app_r_card.bottom,
        };
        let app_r_pct = RECT {
            left: app_r_card.right - 40,
            top: app_r_card.top,
            right: app_r_card.right - 8,
            bottom: app_r_card.bottom,
        };
        let app_r_slider = RECT {
            left: app_r_lbl.right + 4,
            top: app_r_card.top + 2,
            right: app_r_pct.left - 4,
            bottom: app_r_card.bottom - 2,
        };

        // Two independent output device volume strips at bottom (Device 1 & Device 2)
        let dv_h = 34;
        let dv_bottom = h - 10;
        let dv_top = (dv_bottom - dv_h).max(app_r_card.bottom + 8);
        let gap = 10;
        let total_w = (w - left_margin - right_margin - gap).max(200);
        let card_w = total_w / 2;

        let dev1_card = RECT {
            left: left_margin,
            top: dv_top,
            right: left_margin + card_w,
            bottom: dv_top + dv_h,
        };
        let dev1_mute = RECT {
            left: dev1_card.left + 6,
            top: dev1_card.top + 5,
            right: dev1_card.left + 60,
            bottom: dev1_card.bottom - 5,
        };
        let dev1_pct = RECT {
            left: dev1_card.right - 40,
            top: dev1_card.top + 4,
            right: dev1_card.right - 6,
            bottom: dev1_card.bottom - 4,
        };
        let dev1_slider = RECT {
            left: dev1_mute.right + 6,
            top: dev1_card.top + 4,
            right: dev1_pct.left - 4,
            bottom: dev1_card.bottom - 4,
        };

        let dev2_card = RECT {
            left: dev1_card.right + gap,
            top: dv_top,
            right: w - right_margin,
            bottom: dv_top + dv_h,
        };
        let dev2_mute = RECT {
            left: dev2_card.left + 6,
            top: dev2_card.top + 5,
            right: dev2_card.left + 64,
            bottom: dev2_card.bottom - 5,
        };
        let dev2_pct = RECT {
            left: dev2_card.right - 40,
            top: dev2_card.top + 4,
            right: dev2_card.right - 6,
            bottom: dev2_card.bottom - 4,
        };
        let dev2_slider = RECT {
            left: dev2_mute.right + 6,
            top: dev2_card.top + 4,
            right: dev2_pct.left - 4,
            bottom: dev2_card.bottom - 4,
        };

        let resize_grip = RECT {
            left: w - 18,
            top: h - 18,
            right: w,
            bottom: h,
        };

        Self {
            header: RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: header_h,
            },
            btn_close,
            btn_min,
            combo_out2,
            lbl_spk2,
            combo_out1,
            lbl_spk1,
            combo_left,
            lbl_vol_left,
            hint_left,
            btn_refresh,
            combo_right,
            lbl_vol_right,
            hint_right,
            crossfader_track,
            app_l_card,
            app_l_lbl,
            app_l_slider,
            app_l_pct,
            xross_btn,
            app_r_card,
            app_r_lbl,
            app_r_slider,
            app_r_pct,
            dev1_card,
            dev1_mute,
            dev1_slider,
            dev1_pct,
            dev2_card,
            dev2_mute,
            dev2_slider,
            dev2_pct,
            resize_grip,
        }
    }
}

fn pt_in_rect(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

struct AppState {
    hwnd: HWND,
    logo_bmp: Option<LoadedBitmap>,
    xross_bmp: Option<LoadedBitmap>,
    hfont_title: HFONT,
    hfont_ui: HFONT,
    hfont_small: HFONT,
    hfont_bold: HFONT,
    hfont_icon: HFONT,

    outputs: Vec<AudioOutputDevice>,
    original_default_id: Option<String>,
    original_device_volumes: HashMap<String, (f32, bool)>,
    restored: bool,
    selected_out1_id: String,
    selected_out1_name: String,
    selected_out2_id: String,
    selected_out2_name: String,

    sessions: AudioSessions,
    selected_left: String,
    selected_right: String,

    slider_val: i32, // -100..=100
    app_left_vol: f32,  // 0.0..=1.0 independent App Left level
    app_right_vol: f32, // 0.0..=1.0 independent App Right level
    out1_vol: f32,      // 0.0..=1.0
    out1_muted: bool,
    out2_vol: f32, // 0.0..=1.0
    out2_muted: bool,

    autoxross_running: bool,
    autoxross_start_val: f32,
    autoxross_target_val: f32,
    autoxross_start_time: Instant,

    flash_left: bool,
    flash_right: bool,

    mirror: AudioMirror,
    in_tray: bool,
    tracking_mouse: bool,

    hover: HoverTarget,
    drag: DragMode,
    drag_start_pt: POINT,
    drag_start_win: RECT,
}

impl AppState {
    fn new(hwnd: HWND) -> Self {
        let logo_bmp = load_embedded_bitmap_height(EMBEDDED_LOGO_PNG, 22, 32);
        let xross_bmp = load_embedded_bitmap_height(EMBEDDED_XROSS_PNG, 38, 28);

        let hfont_title = make_font("Segoe UI", -13, FW_BOLD.0 as i32);
        let hfont_ui = make_font("Segoe UI", -12, FW_NORMAL.0 as i32);
        let hfont_small = make_font("Segoe UI", -10, FW_SEMIBOLD.0 as i32);
        let hfont_bold = make_font("Segoe UI", -12, FW_BOLD.0 as i32);
        let hfont_icon = make_font("Segoe UI", -15, FW_BOLD.0 as i32);

        let mut state = Self {
            hwnd,
            logo_bmp,
            xross_bmp,
            hfont_title,
            hfont_ui,
            hfont_small,
            hfont_bold,
            hfont_icon,
            outputs: Vec::new(),
            original_default_id: None,
            original_device_volumes: HashMap::new(),
            restored: false,
            selected_out1_id: String::new(),
            selected_out1_name: NONE_OUT1.to_string(),
            selected_out2_id: String::new(),
            selected_out2_name: NONE_OUT2.to_string(),
            sessions: AudioSessions::new(),
            selected_left: String::new(),
            selected_right: String::new(),
            slider_val: 0,
            app_left_vol: 1.0,
            app_right_vol: 1.0,
            out1_vol: 0.0,
            out1_muted: false,
            out2_vol: 0.0,
            out2_muted: false,
            autoxross_running: false,
            autoxross_start_val: 0.0,
            autoxross_target_val: 100.0,
            autoxross_start_time: Instant::now(),
            flash_left: false,
            flash_right: false,
            mirror: AudioMirror::new(),
            in_tray: false,
            tracking_mouse: false,
            hover: HoverTarget::None,
            drag: DragMode::None,
            drag_start_pt: POINT::default(),
            drag_start_win: RECT::default(),
        };

        state.refresh_all(true);
        state
    }

    fn refresh_outputs(&mut self, capture_original: bool) {
        let (devs, def_id) = list_output_devices();
        if capture_original && self.original_default_id.is_none() {
            self.original_default_id = def_id;
        }
        for d in &devs {
            if !self.original_device_volumes.contains_key(&d.id) {
                let state = get_device_volume_and_mute(&d.id);
                self.original_device_volumes.insert(d.id.clone(), state);
            }
        }
        self.outputs = devs;

        // Keep Salida 1 unselected ("Seleccionar auricular") unless the user picked a valid device
        if !self.selected_out1_id.is_empty() {
            if let Some(found) = self.outputs.iter().find(|d| d.id == self.selected_out1_id) {
                self.selected_out1_name = found.name.clone();
            } else {
                self.selected_out1_id.clear();
                self.selected_out1_name = NONE_OUT1.to_string();
            }
        } else {
            self.selected_out1_name = NONE_OUT1.to_string();
        }

        if !self.selected_out2_id.is_empty() {
            if let Some(found) = self.outputs.iter().find(|d| d.id == self.selected_out2_id) {
                self.selected_out2_name = found.name.clone();
            } else {
                self.selected_out2_id.clear();
                self.selected_out2_name = NONE_OUT2.to_string();
                self.mirror.stop();
            }
        } else {
            self.selected_out2_name = NONE_OUT2.to_string();
        }
    }

    fn refresh_apps(&mut self) {
        self.sessions.refresh();
        if !self.selected_left.is_empty() && !self.sessions.app_names.contains(&self.selected_left) {
            self.selected_left.clear();
        }
        if !self.selected_right.is_empty() && !self.sessions.app_names.contains(&self.selected_right)
        {
            self.selected_right.clear();
        }
    }

    fn refresh_device_volumes(&mut self) {
        if !self.selected_out1_id.is_empty() {
            let (v1, m1) = get_device_volume_and_mute(&self.selected_out1_id);
            self.out1_vol = v1;
            self.out1_muted = m1;
        } else {
            self.out1_vol = 0.0;
            self.out1_muted = false;
        }
        if !self.selected_out2_id.is_empty() {
            let (v2, m2) = get_device_volume_and_mute(&self.selected_out2_id);
            self.out2_vol = v2;
            self.out2_muted = m2;
        } else {
            self.out2_vol = 0.0;
            self.out2_muted = false;
        }
    }

    fn refresh_all(&mut self, capture_original: bool) {
        self.refresh_outputs(capture_original);
        self.refresh_apps();
        self.refresh_device_volumes();
        self.invalidate();
    }

    fn current_crossfade_gains(&self) -> (f32, f32) {
        let v = self.slider_val as f32;
        ((100.0 - v) / 200.0, (100.0 + v) / 200.0)
    }

    fn apply_volumes(&self) {
        let (cf_l, cf_r) = self.current_crossfade_gains();
        if self.mirror.is_dj_mode() {
            // Dual-output DJ mode:
            // - Salida 1 (headphones/monitor) uses independent Izq & Der sliders directly.
            // - Salida 2 (external speaker) uses crossfader gains in Rust software mixer,
            //   gently compensating when the monitor slider is lowered so the public mix stays balanced.
            self.sessions
                .set_app_volume(&self.selected_left, self.app_left_vol);
            self.sessions
                .set_app_volume(&self.selected_right, self.app_right_vol);

            let comp_l = if self.app_left_vol > 0.02 {
                (1.0 / self.app_left_vol).min(2.5)
            } else {
                0.0
            };
            let comp_r = if self.app_right_vol > 0.02 {
                (1.0 / self.app_right_vol).min(2.5)
            } else {
                0.0
            };
            self.mirror
                .set_gains((cf_l * comp_l).min(1.5), (cf_r * comp_r).min(1.5));
        } else {
            // Single-output mode: crossfader scaled by independent Izq & Der channel trims
            self.mirror.set_gains(cf_l, cf_r);
            self.sessions
                .set_app_volume(&self.selected_left, cf_l * self.app_left_vol);
            self.sessions
                .set_app_volume(&self.selected_right, cf_r * self.app_right_vol);
        }
    }

    fn restart_router(&mut self) {
        self.mirror.stop();
        if !self.selected_out2_id.is_empty() && self.selected_out2_id != self.selected_out1_id {
            let left_pids = self.sessions.get_pids(&self.selected_left);
            let right_pids = self.sessions.get_pids(&self.selected_right);
            let (cf_l, cf_r) = self.current_crossfade_gains();
            self.mirror.start(
                self.selected_out2_id.clone(),
                left_pids,
                right_pids,
                cf_l,
                cf_r,
            );
            self.apply_volumes();
        } else {
            self.apply_volumes();
        }
    }

    fn update_app_left_vol_from_x(&mut self, x: i32, layout: &Layout) {
        let lx = layout.app_l_slider.left + 7;
        let rx = layout.app_l_slider.right - 7;
        if rx <= lx {
            return;
        }
        let ratio = ((x.clamp(lx, rx) - lx) as f32) / ((rx - lx) as f32);
        self.app_left_vol = ratio.clamp(0.0, 1.0);
        self.apply_volumes();
        self.invalidate();
    }

    fn update_app_right_vol_from_x(&mut self, x: i32, layout: &Layout) {
        let lx = layout.app_r_slider.left + 7;
        let rx = layout.app_r_slider.right - 7;
        if rx <= lx {
            return;
        }
        let ratio = ((x.clamp(lx, rx) - lx) as f32) / ((rx - lx) as f32);
        self.app_right_vol = ratio.clamp(0.0, 1.0);
        self.apply_volumes();
        self.invalidate();
    }

    fn set_slider_val(&mut self, val: i32) {
        self.slider_val = val.clamp(-100, 100);
        self.apply_volumes();
        self.invalidate();
    }

    fn update_crossfader_from_x(&mut self, x: i32, layout: &Layout) {
        self.stop_autoxross();
        let lx = layout.crossfader_track.left + 12;
        let rx = layout.crossfader_track.right - 12;
        let cx = (lx + rx) / 2;
        let half = ((rx - lx) as f32) / 2.0;
        if half <= 1.0 {
            return;
        }
        let clamped = x.clamp(lx, rx);
        let raw = ((clamped - cx) as f32 / half) * 100.0;
        let val = if raw.abs() < 4.0 {
            0
        } else {
            raw.round() as i32
        };
        self.set_slider_val(val);
    }

    fn update_out1_from_x(&mut self, x: i32, layout: &Layout) {
        if self.selected_out1_id.is_empty() {
            return;
        }
        let lx = layout.dev1_slider.left + 7;
        let rx = layout.dev1_slider.right - 7;
        if rx <= lx {
            return;
        }
        let ratio = ((x.clamp(lx, rx) - lx) as f32) / ((rx - lx) as f32);
        self.out1_vol = ratio.clamp(0.0, 1.0);
        if self.out1_vol > 0.0 {
            self.out1_muted = false;
        }
        set_device_volume(&self.selected_out1_id, self.out1_vol);
        self.invalidate();
    }

    fn update_out2_from_x(&mut self, x: i32, layout: &Layout) {
        if self.selected_out2_id.is_empty() {
            return;
        }
        let lx = layout.dev2_slider.left + 7;
        let rx = layout.dev2_slider.right - 7;
        if rx <= lx {
            return;
        }
        let ratio = ((x.clamp(lx, rx) - lx) as f32) / ((rx - lx) as f32);
        self.out2_vol = ratio.clamp(0.0, 1.0);
        if self.out2_vol > 0.0 {
            self.out2_muted = false;
        }
        set_device_volume(&self.selected_out2_id, self.out2_vol);
        self.invalidate();
    }

    fn toggle_autoxross(&mut self) {
        if self.autoxross_running {
            self.stop_autoxross();
            return;
        }
        self.autoxross_running = true;
        self.autoxross_start_val = self.slider_val as f32;
        self.autoxross_target_val = if self.slider_val <= 0 { 100.0 } else { -100.0 };
        self.autoxross_start_time = Instant::now();
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_XROSS, 16, None);
        }
        self.invalidate();
    }

    fn stop_autoxross(&mut self) {
        if self.autoxross_running {
            self.autoxross_running = false;
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_XROSS);
            }
            self.invalidate();
        }
    }

    fn tick_autoxross(&mut self) {
        if !self.autoxross_running {
            return;
        }
        let elapsed = self.autoxross_start_time.elapsed().as_secs_f32();
        let duration = 4.0_f32;
        let t = (elapsed / duration).clamp(0.0, 1.0);
        let cur = self.autoxross_start_val + (self.autoxross_target_val - self.autoxross_start_val) * t;
        self.slider_val = cur.round() as i32;
        self.apply_volumes();
        if t >= 1.0 {
            self.slider_val = self.autoxross_target_val.round() as i32;
            self.apply_volumes();
            self.stop_autoxross();
        } else {
            self.invalidate();
        }
    }

    fn trigger_side_media(&mut self, is_left: bool) {
        let app = if is_left {
            self.selected_left.clone()
        } else {
            self.selected_right.clone()
        };
        if app.is_empty() {
            return;
        }
        if is_left {
            self.flash_left = true;
        } else {
            self.flash_right = true;
        }
        self.invalidate();
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_FLASH_CLEAR, 220, None);
        }
        trigger_media_play_pause(app);
    }

    fn on_out1_picked(&mut self, idx: usize) {
        if idx == 0 {
            self.selected_out1_id.clear();
            self.selected_out1_name = NONE_OUT1.to_string();
            if let Some(ref orig) = self.original_default_id {
                set_windows_default_device(orig);
            }
            self.refresh_device_volumes();
            self.invalidate();
        } else if let Some(dev) = self.outputs.get(idx - 1).cloned() {
            self.selected_out1_id = dev.id.clone();
            self.selected_out1_name = dev.name;
            set_windows_default_device(&dev.id);
            self.refresh_device_volumes();
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_DELAYED_REFRESH_APPS, 260, None);
                if self.mirror.is_running() {
                    let _ = SetTimer(self.hwnd, TIMER_DELAYED_MIRROR, 320, None);
                }
            }
            self.invalidate();
        }
    }

    fn on_out2_picked(&mut self, idx: usize) {
        self.mirror.stop();
        if idx == 0 {
            self.selected_out2_id.clear();
            self.selected_out2_name = NONE_OUT2.to_string();
            self.apply_volumes();
        } else if let Some(dev) = self.outputs.get(idx - 1).cloned() {
            self.selected_out2_id = dev.id.clone();
            self.selected_out2_name = dev.name;
            self.restart_router();
        }
        self.refresh_device_volumes();
        self.invalidate();
    }

    fn restore_system_defaults(&mut self) {
        if self.restored {
            return;
        }
        self.restored = true;
        self.stop_autoxross();
        self.mirror.stop();
        self.sessions.restore_all();
        for (dev_id, &(orig_vol, orig_mute)) in &self.original_device_volumes {
            set_device_volume_and_mute(dev_id, orig_vol, orig_mute);
        }
        if let Some(ref orig_id) = self.original_default_id {
            set_windows_default_device(orig_id);
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        unsafe {
            for f in [
                self.hfont_title,
                self.hfont_ui,
                self.hfont_small,
                self.hfont_bold,
                self.hfont_icon,
            ] {
                if !f.is_invalid() {
                    let _ = DeleteObject(f);
                }
            }
        }
    }
}

fn make_font(name: &str, height: i32, weight: i32) -> HFONT {
    unsafe {
        let w = to_wide(name);
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS_U32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            PCWSTR(w.as_ptr()),
        )
    }
}

const OUT_DEFAULT_PRECIS_U32: u32 = 0;

fn load_app_icon() -> Option<HICON> {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let res_id = PCWSTR(1usize as *const u16);
        if let Ok(handle) = LoadImageW(hinst, res_id, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE) {
            if !handle.0.is_null() {
                return Some(HICON(handle.0));
            }
        }
        None
    }
}

fn apply_rounded_corners(hwnd: HWND) {
    unsafe {
        // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2
        let pref: i32 = 2;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(33),
            &pref as *const _ as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        // DWMWA_BORDER_COLOR = 34
        let border_col: u32 = PALETTE.border;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(34),
            &border_col as *const _ as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

fn add_tray_icon(hwnd: HWND) {
    unsafe {
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_ICON;
        if let Some(ic) = load_app_icon() {
            nid.hIcon = ic;
        }
        let tip = to_wide(APP_TITLE);
        for (dst, &src) in nid.szTip.iter_mut().zip(tip.iter()) {
            *dst = src;
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    unsafe {
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ICON_ID;
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

struct DropdownPopupData {
    owner: HWND,
    kind: DropdownKind,
    items: Vec<String>,
    item_h: i32,
    scroll: i32,
    max_visible: i32,
}

unsafe extern "system" fn dropdown_popup_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DropdownPopupData;
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);

            draw_rounded_box(
                hdc,
                client,
                14,
                Some(PALETTE.capsule_bg),
                PALETTE.capsule_border,
                1,
            );

            if !ptr.is_null() {
                let data = &*ptr;
                let hover_idx = POPUP_HOVER_IDX.load(Ordering::Relaxed);
                let hfont = make_font("Segoe UI", -12, FW_NORMAL.0 as i32);
                let old_f = SelectObject(hdc, hfont);
                let _ = SetBkMode(hdc, TRANSPARENT);

                let start = data.scroll.max(0) as usize;
                let end = (start + data.max_visible as usize).min(data.items.len());

                for (row_i, idx) in (start..end).enumerate() {
                    let top = 4 + (row_i as i32) * data.item_h;
                    let bot = top + data.item_h;
                    let row = RECT {
                        left: 4,
                        top,
                        right: client.right - 4,
                        bottom: bot,
                    };
                    let is_hov = (idx as i32) == hover_idx;
                    if is_hov {
                        let hov_col = match data.kind {
                            DropdownKind::AppLeft => PALETTE.capsule_border_left,
                            _ => PALETTE.accent_purple,
                        };
                        draw_rounded_box(hdc, row, data.item_h, Some(hov_col), hov_col, 1);
                        let _ = SetTextColor(hdc, COLORREF(rgb(255, 255, 255)));
                    } else {
                        let _ = SetTextColor(hdc, COLORREF(PALETTE.fg));
                    }
                    let mut tr = RECT {
                        left: row.left + 10,
                        top: row.top,
                        right: row.right - 8,
                        bottom: row.bottom,
                    };
                    let mut w_s: Vec<u16> = data.items[idx].encode_utf16().collect();
                    let _ = DrawTextW(
                        hdc,
                        &mut w_s,
                        &mut tr,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
                    );
                }

                let _ = SelectObject(hdc, old_f);
                let _ = DeleteObject(hfont);
            }

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DropdownPopupData;
            if !ptr.is_null() {
                let data = &*ptr;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let idx = if y >= 4 {
                    let rel = (y - 4) / data.item_h;
                    let i = data.scroll + rel;
                    if rel >= 0 && rel < data.max_visible && i >= 0 && (i as usize) < data.items.len()
                    {
                        i
                    } else {
                        -1
                    }
                } else {
                    -1
                };
                if POPUP_HOVER_IDX.swap(idx, Ordering::Relaxed) != idx {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DropdownPopupData;
            if !ptr.is_null() {
                let data = &mut *ptr;
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
                let max_scroll = (data.items.len() as i32 - data.max_visible).max(0);
                if delta > 0 {
                    data.scroll = (data.scroll - 1).max(0);
                } else {
                    data.scroll = (data.scroll + 1).min(max_scroll);
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DropdownPopupData;
            if !ptr.is_null() {
                let data = Box::from_raw(ptr);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if y >= 4 {
                    let rel = (y - 4) / data.item_h;
                    let i = (data.scroll + rel) as usize;
                    if rel >= 0 && i < data.items.len() {
                        let _ = PostMessageW(
                            data.owner,
                            WM_DROPDOWN_PICKED,
                            WPARAM(data.kind as usize),
                            LPARAM(i as isize),
                        );
                    }
                }
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DropdownPopupData;
                if !ptr.is_null() {
                    let _ = Box::from_raw(ptr);
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                }
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn open_capsule_dropdown(
    owner: HWND,
    kind: DropdownKind,
    items: Vec<String>,
    anchor_rect: RECT,
) {
    if items.is_empty() {
        return;
    }
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class_name = to_wide("SphereXrossCapsuleDropRS");

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(dropdown_popup_proc),
            hInstance: hinst,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
            hbrBackground: HBRUSH(null_mut()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let item_h = 26;
        let max_visible = (items.len() as i32).min(10);
        let h = 8 + max_visible * item_h;
        let w = (anchor_rect.right - anchor_rect.left).max(180);

        let mut pt = POINT {
            x: anchor_rect.left,
            y: anchor_rect.bottom + 3,
        };
        let _ = ClientToScreen(owner, &mut pt);

        POPUP_HOVER_IDX.store(-1, Ordering::Relaxed);

        let data = Box::new(DropdownPopupData {
            owner,
            kind,
            items,
            item_h,
            scroll: 0,
            max_visible,
        });
        let raw_ptr = Box::into_raw(data);

        if let Ok(pop) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(to_wide("").as_ptr()),
            WS_POPUP,
            pt.x,
            pt.y,
            w,
            h,
            owner,
            None,
            hinst,
            None,
        ) {
            SetWindowLongPtrW(pop, GWLP_USERDATA, raw_ptr as isize);
            apply_rounded_corners(pop);
            let _ = ShowWindow(pop, SW_SHOW);
            let _ = SetForegroundWindow(pop);
        } else {
            let _ = Box::from_raw(raw_ptr);
        }
    }
}

unsafe extern "system" fn close_dialog_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(20),
                &dark as *const _ as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let cap: u32 = PALETTE.header_bg;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(35),
                &cap as *const _ as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let hfont = make_font("Segoe UI", -12, FW_BOLD.0 as i32);

            let make_btn = |text: &str, x: i32, y: i32, w: i32, h: i32, id: i32| {
                let b = CreateWindowExW(
                    Default::default(),
                    PCWSTR(to_wide("BUTTON").as_ptr()),
                    PCWSTR(to_wide(text).as_ptr()),
                    WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | (BS_OWNERDRAW as u32) | WS_TABSTOP.0),
                    x,
                    y,
                    w,
                    h,
                    hwnd,
                    HMENU(id as isize as *mut _),
                    hinst,
                    None,
                )
                .unwrap_or_default();
                let _ = SendMessageW(b, WM_SETFONT, WPARAM(hfont.0 as usize), LPARAM(1));
            };

            make_btn("Minimizar", 16, 78, 118, 32, ID_CLOSE_MIN);
            make_btn("Cerrar y restaurar", 142, 78, 152, 32, ID_CLOSE_EXIT);
            make_btn("Cancelar", 302, 78, 96, 32, ID_CLOSE_CANCEL);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);

            let bg_brush = CreateSolidBrush(COLORREF(PALETTE.bg));
            let _ = FillRect(hdc, &client, bg_brush);
            let _ = DeleteObject(bg_brush);

            let hfont_b = make_font("Segoe UI", -14, FW_BOLD.0 as i32);
            let hfont_s = make_font("Segoe UI", -11, FW_NORMAL.0 as i32);
            let _ = SetBkMode(hdc, TRANSPARENT);

            let old_f = SelectObject(hdc, hfont_b);
            let _ = SetTextColor(hdc, COLORREF(PALETTE.fg));
            let mut r1 = RECT {
                left: 16,
                top: 14,
                right: 398,
                bottom: 40,
            };
            let mut t1: Vec<u16> = "¿Cerrar SphereXrossMixer?".encode_utf16().collect();
            let _ = DrawTextW(hdc, &mut t1, &mut r1, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

            let _ = SelectObject(hdc, hfont_s);
            let _ = SetTextColor(hdc, COLORREF(PALETTE.fg_muted));
            let mut r2 = RECT {
                left: 16,
                top: 40,
                right: 398,
                bottom: 64,
            };
            let mut t2: Vec<u16> =
                "Se restaurarán los volúmenes de apps y la salida original de Windows."
                    .encode_utf16()
                    .collect();
            let _ = DrawTextW(hdc, &mut t2, &mut r2, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

            let _ = SelectObject(hdc, old_f);
            let _ = DeleteObject(hfont_b);
            let _ = DeleteObject(hfont_s);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DRAWITEM => {
            let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
            let id = dis.CtlID as i32;
            let pressed = (dis.itemState.0 & ODS_SELECTED.0) != 0;

            let bg_b = CreateSolidBrush(COLORREF(PALETTE.bg));
            let _ = FillRect(dis.hDC, &dis.rcItem, bg_b);
            let _ = DeleteObject(bg_b);

            let (txt, fill, border, fg) = match id {
                ID_CLOSE_MIN => (
                    "Minimizar",
                    if pressed {
                        PALETTE.accent_purple_hov
                    } else {
                        PALETTE.accent_purple
                    },
                    PALETTE.title_fg,
                    rgb(255, 255, 255),
                ),
                ID_CLOSE_EXIT => (
                    "Cerrar y restaurar",
                    if pressed {
                        PALETTE.wine_hover
                    } else {
                        PALETTE.wine
                    },
                    PALETTE.wine_hover,
                    rgb(255, 255, 255),
                ),
                _ => (
                    "Cancelar",
                    if pressed {
                        PALETTE.btn_sec_hover
                    } else {
                        PALETTE.btn_sec_bg
                    },
                    PALETTE.capsule_border,
                    PALETTE.fg,
                ),
            };
            draw_pill_button(dis.hDC, dis.rcItem, txt, fill, border, fg);
            LRESULT(1)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let owner = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut _);
            match id {
                ID_CLOSE_MIN => {
                    let _ = DestroyWindow(hwnd);
                    if !owner.0.is_null() {
                        let _ = PostMessageW(owner, WM_COMMAND, WPARAM(9901), LPARAM(0));
                    }
                }
                ID_CLOSE_EXIT => {
                    let _ = DestroyWindow(hwnd);
                    if !owner.0.is_null() {
                        let _ = PostMessageW(owner, WM_COMMAND, WPARAM(9902), LPARAM(0));
                    }
                }
                ID_CLOSE_CANCEL => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn show_close_dialog(owner: HWND) {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class_name = to_wide("SphereXrossCloseDlgRS");

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(close_dialog_proc),
            hInstance: hinst,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(null_mut()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mut pr = RECT::default();
        let _ = GetWindowRect(owner, &mut pr);
        let w = 428;
        let h = 158;
        let x = pr.left + ((pr.right - pr.left - w) / 2);
        let y = pr.top + ((pr.bottom - pr.top - h) / 2);

        if let Ok(dlg) = CreateWindowExW(
            WS_EX_TOPMOST,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(to_wide("Cerrar SphereXrossMixer").as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            x,
            y,
            w,
            h,
            owner,
            None,
            hinst,
            None,
        ) {
            SetWindowLongPtrW(dlg, GWLP_USERDATA, owner.0 as isize);
            let _ = ShowWindow(dlg, SW_SHOW);
            let _ = SetForegroundWindow(dlg);
        }
    }
}

fn hit_test(layout: &Layout, x: i32, y: i32) -> HoverTarget {
    if pt_in_rect(layout.btn_close, x, y) {
        HoverTarget::Close
    } else if pt_in_rect(layout.btn_min, x, y) {
        HoverTarget::Minimize
    } else if pt_in_rect(layout.combo_out1, x, y) {
        HoverTarget::Out1
    } else if pt_in_rect(layout.combo_out2, x, y) {
        HoverTarget::Out2
    } else if pt_in_rect(layout.combo_left, x, y) {
        HoverTarget::AppLeft
    } else if pt_in_rect(layout.combo_right, x, y) {
        HoverTarget::AppRight
    } else if pt_in_rect(layout.hint_left, x, y) {
        HoverTarget::HintLeft
    } else if pt_in_rect(layout.hint_right, x, y) {
        HoverTarget::HintRight
    } else if pt_in_rect(layout.btn_refresh, x, y) {
        HoverTarget::Refresh
    } else if pt_in_rect(layout.crossfader_track, x, y) {
        HoverTarget::Crossfader
    } else if pt_in_rect(layout.xross_btn, x, y) {
        HoverTarget::XrossBtn
    } else if pt_in_rect(layout.app_l_slider, x, y) || pt_in_rect(layout.app_l_card, x, y) {
        HoverTarget::AppLeftVol
    } else if pt_in_rect(layout.app_r_slider, x, y) || pt_in_rect(layout.app_r_card, x, y) {
        HoverTarget::AppRightVol
    } else if pt_in_rect(layout.dev1_mute, x, y) {
        HoverTarget::Out1Mute
    } else if pt_in_rect(layout.dev1_slider, x, y) {
        HoverTarget::Out1Slider
    } else if pt_in_rect(layout.dev2_mute, x, y) {
        HoverTarget::Out2Mute
    } else if pt_in_rect(layout.dev2_slider, x, y) {
        HoverTarget::Out2Slider
    } else if pt_in_rect(layout.resize_grip, x, y) {
        HoverTarget::ResizeGrip
    } else {
        HoverTarget::None
    }
}

unsafe fn draw_text_line(hdc: HDC, r: RECT, text: &str, color: u32, font: HFONT, flags: u32) {
    let old_f = SelectObject(hdc, font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(color));
    let mut tr = r;
    let mut w: Vec<u16> = text.encode_utf16().collect();
    let _ = DrawTextW(
        hdc,
        &mut w,
        &mut tr,
        windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(flags),
    );
    let _ = SelectObject(hdc, old_f);
}

unsafe fn render_scene(hdc: HDC, w: i32, h: i32, st: &AppState) {
    let layout = Layout::compute(w, h);

    // Base background
    let full = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    let bg_brush = CreateSolidBrush(COLORREF(PALETTE.bg));
    let _ = FillRect(hdc, &full, bg_brush);
    let _ = DeleteObject(bg_brush);

    // Header surface
    let hdr_brush = CreateSolidBrush(COLORREF(PALETTE.header_bg));
    let _ = FillRect(hdc, &layout.header, hdr_brush);
    let _ = DeleteObject(hdr_brush);

    // Subtle header bottom hairline (purple + apple-green gradient accent feel)
    let sep_l = CreatePen(PS_SOLID, 1, COLORREF(PALETTE.capsule_border_left));
    let old_p = SelectObject(hdc, sep_l);
    let _ = MoveToEx(hdc, 1, layout.header.bottom, None);
    let _ = LineTo(hdc, w / 3, layout.header.bottom);
    let _ = SelectObject(hdc, old_p);
    let _ = DeleteObject(sep_l);

    let sep_r = CreatePen(PS_SOLID, 1, COLORREF(PALETTE.border));
    let old_p = SelectObject(hdc, sep_r);
    let _ = MoveToEx(hdc, w / 3, layout.header.bottom, None);
    let _ = LineTo(hdc, w - 1, layout.header.bottom);
    let _ = SelectObject(hdc, old_p);
    let _ = DeleteObject(sep_r);

    // Outer delicate purple border
    draw_rounded_box(hdc, full, 14, None, PALETTE.border, 1);

    // Logo + title
    let mut title_x = 12;
    if let Some(ref bmp) = st.logo_bmp {
        let ly = (layout.header.bottom - bmp.height) / 2;
        draw_bitmap_alpha(hdc, bmp, 10, ly);
        title_x = 10 + bmp.width + 7;
    }
    draw_text_line(
        hdc,
        RECT {
            left: title_x,
            top: 0,
            right: layout.lbl_spk1.left - 4,
            bottom: layout.header.bottom,
        },
        APP_TITLE,
        PALETTE.title_fg,
        st.hfont_title,
        (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
    );

    // Output 1 & 2 capsules in header
    draw_text_line(
        hdc,
        layout.lbl_spk1,
        "🔊",
        PALETTE.accent_left,
        st.hfont_small,
        (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
    );
    let old_f = SelectObject(hdc, st.hfont_small);
    draw_selector_capsule(
        hdc,
        layout.combo_out1,
        if st.selected_out1_name.is_empty() {
            "Salida principal"
        } else {
            &st.selected_out1_name
        },
        st.hover == HoverTarget::Out1,
        PALETTE.capsule_border_left,
        PALETTE.accent_left,
    );
    draw_selector_capsule(
        hdc,
        layout.combo_out2,
        &st.selected_out2_name,
        st.hover == HoverTarget::Out2,
        PALETTE.capsule_border,
        PALETTE.arrow,
    );
    let _ = SelectObject(hdc, old_f);

    draw_text_line(
        hdc,
        layout.lbl_spk2,
        "+🔊",
        PALETTE.accent_right,
        st.hfont_small,
        (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
    );

    // Minimize & Close pill buttons
    let min_fill = if st.hover == HoverTarget::Minimize {
        Some(PALETTE.capsule_hover)
    } else {
        None
    };
    if let Some(f) = min_fill {
        draw_rounded_box(hdc, layout.btn_min, 10, Some(f), PALETTE.border_soft, 1);
    }
    draw_text_line(
        hdc,
        layout.btn_min,
        "—",
        if st.hover == HoverTarget::Minimize {
            rgb(255, 255, 255)
        } else {
            PALETTE.fg_muted
        },
        st.hfont_bold,
        (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
    );

    if st.hover == HoverTarget::Close {
        draw_rounded_box(
            hdc,
            layout.btn_close,
            10,
            Some(PALETTE.wine_hover),
            PALETTE.wine_hover,
            1,
        );
    }
    draw_text_line(
        hdc,
        layout.btn_close,
        "✕",
        if st.hover == HoverTarget::Close {
            rgb(255, 255, 255)
        } else {
            PALETTE.fg_muted
        },
        st.hfont_bold,
        (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
    );

    // App Left & Right capsule selectors
    let old_f = SelectObject(hdc, st.hfont_ui);
    draw_selector_capsule(
        hdc,
        layout.combo_left,
        if st.selected_left.is_empty() {
            "App izquierda..."
        } else {
            &st.selected_left
        },
        st.hover == HoverTarget::AppLeft,
        PALETTE.capsule_border_left,
        PALETTE.accent_left,
    );
    draw_selector_capsule(
        hdc,
        layout.combo_right,
        if st.selected_right.is_empty() {
            "App derecha..."
        } else {
            &st.selected_right
        },
        st.hover == HoverTarget::AppRight,
        PALETTE.capsule_border_right,
        PALETTE.arrow,
    );
    let _ = SelectObject(hdc, old_f);

    let vl = ((100 - st.slider_val) as f32 / 2.0).round() as i32;
    let vr = ((100 + st.slider_val) as f32 / 2.0).round() as i32;
    draw_text_line(
        hdc,
        layout.lbl_vol_left,
        &format!("{}%", vl),
        PALETTE.accent_left_soft,
        st.hfont_bold,
        (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
    );
    draw_text_line(
        hdc,
        layout.lbl_vol_right,
        &format!("{}%", vr),
        PALETTE.title_fg,
        st.hfont_bold,
        (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
    );

    // Hints [Q] & [E]
    let hl_col = if st.flash_left || st.hover == HoverTarget::HintLeft {
        PALETTE.accent_left_soft
    } else {
        PALETTE.fg_muted
    };
    draw_text_line(
        hdc,
        layout.hint_left,
        "[Q] Play / Pause",
        hl_col,
        st.hfont_small,
        (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
    );

    let hr_col = if st.flash_right || st.hover == HoverTarget::HintRight {
        PALETTE.title_fg
    } else {
        PALETTE.fg_muted
    };
    draw_text_line(
        hdc,
        layout.hint_right,
        "[E] Play / Pause",
        hr_col,
        st.hfont_small,
        (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
    );

    // Refresh button
    if st.hover == HoverTarget::Refresh {
        draw_rounded_box(
            hdc,
            layout.btn_refresh,
            26,
            Some(PALETTE.capsule_hover),
            PALETTE.capsule_border,
            1,
        );
    }
    draw_text_line(
        hdc,
        layout.btn_refresh,
        "↻",
        if st.hover == HoverTarget::Refresh {
            PALETTE.accent_left_soft
        } else {
            PALETTE.fg_muted
        },
        st.hfont_icon,
        (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
    );

    // Crossfader track (Apple Green left / Purple right)
    let lx = layout.crossfader_track.left + 12;
    let rx = layout.crossfader_track.right - 12;
    let cx = (lx + rx) / 2;
    let ty = (layout.crossfader_track.top + layout.crossfader_track.bottom) / 2;

    // End & center ticks
    let draw_tick = |x: i32, half_h: i32, col: u32, width: i32| {
        let p = CreatePen(PS_SOLID, width, COLORREF(col));
        let op = SelectObject(hdc, p);
        let _ = MoveToEx(hdc, x, ty - half_h, None);
        let _ = LineTo(hdc, x, ty + half_h);
        let _ = SelectObject(hdc, op);
        let _ = DeleteObject(p);
    };
    draw_tick(lx, 8, PALETTE.accent_left, 2);
    draw_tick(rx, 8, PALETTE.accent_right, 2);
    draw_tick(cx, 10, PALETTE.border, 2);

    // Base pill track
    let track_r = RECT {
        left: lx,
        top: ty - 4,
        right: rx,
        bottom: ty + 4,
    };
    draw_rounded_box(hdc, track_r, 8, Some(PALETTE.track_bg), PALETTE.border_soft, 1);

    let thumb_x = cx + (((st.slider_val as f32) / 100.0) * (((rx - lx) as f32) / 2.0)).round() as i32;
    if st.slider_val < 0 {
        let fill_r = RECT {
            left: thumb_x,
            top: ty - 4,
            right: cx,
            bottom: ty + 4,
        };
        draw_rounded_box(
            hdc,
            fill_r,
            8,
            Some(PALETTE.accent_left),
            PALETTE.accent_left,
            1,
        );
    } else if st.slider_val > 0 {
        let fill_r = RECT {
            left: cx,
            top: ty - 4,
            right: thumb_x,
            bottom: ty + 4,
        };
        draw_rounded_box(
            hdc,
            fill_r,
            8,
            Some(PALETTE.accent_right),
            PALETTE.accent_right,
            1,
        );
    }

    // Crossfader thumb
    let thumb_r = RECT {
        left: thumb_x - 8,
        top: ty - 12,
        right: thumb_x + 8,
        bottom: ty + 12,
    };
    let thumb_border = if st.slider_val < 0 {
        PALETTE.accent_left_soft
    } else if st.slider_val > 0 {
        PALETTE.title_fg
    } else {
        PALETTE.thumb_border
    };
    draw_rounded_box(hdc, thumb_r, 10, Some(PALETTE.thumb_fill), thumb_border, 2);
    draw_tick(thumb_x, 6, rgb(255, 255, 255), 2);

    // Independent App Left & App Right volume capsules flanking the clean Xross icon
    let draw_app_vol_strip = |card_r: RECT,
                              lbl_r: RECT,
                              slider_r: RECT,
                              pct_r: RECT,
                              label: &str,
                              vol: f32,
                              accent: u32,
                              accent_soft: u32,
                              border_accent: u32,
                              hovered: bool| {
        draw_rounded_box(
            hdc,
            card_r,
            28,
            Some(if hovered {
                PALETTE.capsule_hover
            } else {
                PALETTE.panel_bg
            }),
            if hovered { accent_soft } else { border_accent },
            1,
        );
        draw_text_line(
            hdc,
            lbl_r,
            label,
            accent_soft,
            st.hfont_small,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        let sl = slider_r.left + 7;
        let sr = slider_r.right - 7;
        let sy = (slider_r.top + slider_r.bottom) / 2;
        let strack = RECT {
            left: sl,
            top: sy - 3,
            right: sr,
            bottom: sy + 3,
        };
        draw_rounded_box(hdc, strack, 6, Some(PALETTE.track_bg), PALETTE.border_soft, 1);

        let tx = sl + ((sr - sl) as f32 * vol.clamp(0.0, 1.0)).round() as i32;
        if tx > sl + 2 {
            let fill_r = RECT {
                left: sl,
                top: sy - 3,
                right: tx,
                bottom: sy + 3,
            };
            draw_rounded_box(hdc, fill_r, 6, Some(accent), accent, 1);
        }

        let tr = RECT {
            left: tx - 6,
            top: sy - 6,
            right: tx + 6,
            bottom: sy + 6,
        };
        let pen = CreatePen(PS_SOLID, 2, COLORREF(accent_soft));
        let br = CreateSolidBrush(COLORREF(PALETTE.thumb_fill));
        let op = SelectObject(hdc, pen);
        let ob = SelectObject(hdc, br);
        let _ = RoundRect(hdc, tr.left, tr.top, tr.right, tr.bottom, 12, 12);
        let _ = SelectObject(hdc, ob);
        let _ = SelectObject(hdc, op);
        let _ = DeleteObject(br);
        let _ = DeleteObject(pen);

        draw_text_line(
            hdc,
            pct_r,
            &format!("{}%", (vol * 100.0).round() as i32),
            PALETTE.fg,
            st.hfont_bold,
            (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
        );
    };

    draw_app_vol_strip(
        layout.app_l_card,
        layout.app_l_lbl,
        layout.app_l_slider,
        layout.app_l_pct,
        "App I",
        st.app_left_vol,
        PALETTE.accent_left,
        PALETTE.accent_left_soft,
        PALETTE.capsule_border_left,
        st.hover == HoverTarget::AppLeftVol,
    );

    draw_app_vol_strip(
        layout.app_r_card,
        layout.app_r_lbl,
        layout.app_r_slider,
        layout.app_r_pct,
        "App D",
        st.app_right_vol,
        PALETTE.accent_right,
        PALETTE.title_fg,
        PALETTE.capsule_border_right,
        st.hover == HoverTarget::AppRightVol,
    );

    // Pure clean floating Xross icon in the center (NO circle, NO border, NO text underneath)
    if let Some(ref bmp) = st.xross_bmp {
        let bx = layout.xross_btn.left
            + (layout.xross_btn.right - layout.xross_btn.left - bmp.width) / 2;
        let by = layout.xross_btn.top
            + (layout.xross_btn.bottom - layout.xross_btn.top - bmp.height) / 2;
        draw_bitmap_alpha(hdc, bmp, bx, by);
    } else {
        draw_text_line(
            hdc,
            layout.xross_btn,
            "Xross",
            if st.autoxross_running {
                PALETTE.accent_left_soft
            } else {
                PALETTE.fg
            },
            st.hfont_bold,
            (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
        );
    }

    // Two independent device volume capsule cards (Dispositivo 1 & Dispositivo 2)
    let draw_device_strip = |card_r: RECT,
                             mute_r: RECT,
                             slider_r: RECT,
                             pct_r: RECT,
                             label: &str,
                             enabled: bool,
                             vol: f32,
                             muted: bool,
                             accent: u32,
                             accent_soft: u32,
                             border_accent: u32,
                             mute_hovered: bool| {
        draw_rounded_box(
            hdc,
            card_r,
            32,
            Some(PALETTE.panel_bg),
            if enabled {
                border_accent
            } else {
                PALETTE.border_soft
            },
            1,
        );

        let m_fill = if !enabled {
            Some(PALETTE.capsule_bg)
        } else if muted {
            Some(PALETTE.wine)
        } else if mute_hovered {
            Some(PALETTE.capsule_hover)
        } else {
            Some(PALETTE.capsule_bg)
        };
        let m_border = if !enabled {
            PALETTE.border_soft
        } else if muted {
            PALETTE.wine_hover
        } else {
            border_accent
        };
        draw_rounded_box(hdc, mute_r, 20, m_fill, m_border, 1);

        let m_txt = if !enabled {
            label.to_string()
        } else if muted {
            format!("🔇 {}", label)
        } else {
            format!("🔊 {}", label)
        };
        draw_text_line(
            hdc,
            mute_r,
            &m_txt,
            if !enabled {
                PALETTE.fg_muted
            } else if muted {
                rgb(255, 210, 220)
            } else {
                accent_soft
            },
            st.hfont_small,
            (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
        );

        let sl = slider_r.left + 7;
        let sr = slider_r.right - 7;
        let sy = (slider_r.top + slider_r.bottom) / 2;
        let strack = RECT {
            left: sl,
            top: sy - 3,
            right: sr,
            bottom: sy + 3,
        };
        draw_rounded_box(hdc, strack, 6, Some(PALETTE.track_bg), PALETTE.border_soft, 1);

        let eff = if !enabled || muted { 0.0 } else { vol };
        let tx = sl + ((sr - sl) as f32 * eff).round() as i32;
        if enabled && tx > sl + 2 {
            let fill_r = RECT {
                left: sl,
                top: sy - 3,
                right: tx,
                bottom: sy + 3,
            };
            draw_rounded_box(hdc, fill_r, 6, Some(accent), accent, 1);
        }

        let tr = RECT {
            left: tx - 6,
            top: sy - 6,
            right: tx + 6,
            bottom: sy + 6,
        };
        let pen = CreatePen(
            PS_SOLID,
            2,
            COLORREF(if !enabled || muted {
                PALETTE.border_soft
            } else {
                accent_soft
            }),
        );
        let br = CreateSolidBrush(COLORREF(PALETTE.thumb_fill));
        let op = SelectObject(hdc, pen);
        let ob = SelectObject(hdc, br);
        let _ = RoundRect(hdc, tr.left, tr.top, tr.right, tr.bottom, 12, 12);
        let _ = SelectObject(hdc, ob);
        let _ = SelectObject(hdc, op);
        let _ = DeleteObject(br);
        let _ = DeleteObject(pen);

        let pct_str = if !enabled {
            "--%".to_string()
        } else if muted {
            "0%".to_string()
        } else {
            format!("{}%", (vol * 100.0).round() as i32)
        };
        draw_text_line(
            hdc,
            pct_r,
            &pct_str,
            if !enabled || muted {
                PALETTE.fg_muted
            } else {
                PALETTE.fg
            },
            st.hfont_bold,
            (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
        );
    };

    draw_device_strip(
        layout.dev1_card,
        layout.dev1_mute,
        layout.dev1_slider,
        layout.dev1_pct,
        "Sal 1",
        !st.selected_out1_id.is_empty(),
        st.out1_vol,
        st.out1_muted,
        PALETTE.accent_left,
        PALETTE.accent_left_soft,
        PALETTE.capsule_border_left,
        st.hover == HoverTarget::Out1Mute,
    );

    draw_device_strip(
        layout.dev2_card,
        layout.dev2_mute,
        layout.dev2_slider,
        layout.dev2_pct,
        "Sal 2",
        !st.selected_out2_id.is_empty(),
        st.out2_vol,
        st.out2_muted,
        PALETTE.accent_right,
        PALETTE.title_fg,
        PALETTE.capsule_border_right,
        st.hover == HoverTarget::Out2Mute,
    );

    // Bottom-right resize grip
    draw_text_line(
        hdc,
        layout.resize_grip,
        "◢",
        if st.hover == HoverTarget::ResizeGrip {
            PALETTE.title_fg
        } else {
            PALETTE.border_soft
        },
        st.hfont_small,
        (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
    );
}

fn show_tray_menu(hwnd: HWND) {
    unsafe {
        if let Ok(menu) = CreatePopupMenu() {
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_TRAY_SHOW,
                PCWSTR(to_wide("Mostrar SphereXrossMixer").as_ptr()),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_TRAY_EXIT,
                PCWSTR(to_wide("Salir").as_ptr()),
            );
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
            let _ = DestroyMenu(menu);
        }
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;

    match msg {
        WM_CREATE => {
            apply_rounded_corners(hwnd);
            if let Some(ic) = load_app_icon() {
                let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(0), LPARAM(ic.0 as isize));
                let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(1), LPARAM(ic.0 as isize));
            }
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 246, LWA_ALPHA);
            let state = Box::new(AppState::new(hwnd));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            let _ = SetTimer(hwnd, TIMER_REFRESH_MASTER, 1500, None);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !ptr.is_null() {
                let st = &*ptr;
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let w = (rc.right - rc.left).max(1);
                let h = (rc.bottom - rc.top).max(1);

                // Double-buffered flicker-free paint
                let mem_dc = CreateCompatibleDC(hdc);
                let mem_bm = CreateCompatibleBitmap(hdc, w, h);
                let old_bm = SelectObject(mem_dc, mem_bm);

                render_scene(mem_dc, w, h, st);
                let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);

                let _ = SelectObject(mem_dc, old_bm);
                let _ = DeleteObject(mem_bm);
                let _ = DeleteDC(mem_dc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                if !st.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    st.tracking_mouse = true;
                }

                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let layout = Layout::compute(rc.right, rc.bottom);

                match st.drag {
                    DragMode::WindowMove => {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let nx = st.drag_start_win.left + (pt.x - st.drag_start_pt.x);
                        let ny = st.drag_start_win.top + (pt.y - st.drag_start_pt.y);
                        let _ = SetWindowPos(hwnd, HWND_TOPMOST, nx, ny, 0, 0, SWP_NOSIZE);
                    }
                    DragMode::WindowResize => {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let orig_w = st.drag_start_win.right - st.drag_start_win.left;
                        let orig_h = st.drag_start_win.bottom - st.drag_start_win.top;
                        let nw = (orig_w + (pt.x - st.drag_start_pt.x)).max(MIN_W);
                        let nh = (orig_h + (pt.y - st.drag_start_pt.y)).max(MIN_H);
                        let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, nw, nh, SWP_NOMOVE);
                        st.invalidate();
                    }
                    DragMode::Crossfader => {
                        st.update_crossfader_from_x(x, &layout);
                    }
                    DragMode::AppLeftVol => {
                        st.update_app_left_vol_from_x(x, &layout);
                    }
                    DragMode::AppRightVol => {
                        st.update_app_right_vol_from_x(x, &layout);
                    }
                    DragMode::Out1Volume => {
                        st.update_out1_from_x(x, &layout);
                    }
                    DragMode::Out2Volume => {
                        st.update_out2_from_x(x, &layout);
                    }
                    DragMode::None => {
                        let new_hover = hit_test(&layout, x, y);
                        if new_hover != st.hover {
                            st.hover = new_hover;
                            st.invalidate();
                        }
                        let cur = match new_hover {
                            HoverTarget::ResizeGrip => IDC_SIZENWSE,
                            HoverTarget::None => IDC_ARROW,
                            _ => IDC_HAND,
                        };
                        if let Ok(hcur) = LoadCursorW(None, cur) {
                            SetCursor(hcur);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                st.tracking_mouse = false;
                if st.hover != HoverTarget::None {
                    st.hover = HoverTarget::None;
                    st.invalidate();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let layout = Layout::compute(rc.right, rc.bottom);
                let target = hit_test(&layout, x, y);

                match target {
                    HoverTarget::Close => show_close_dialog(hwnd),
                    HoverTarget::Minimize => {
                        st.in_tray = true;
                        let _ = ShowWindow(hwnd, SW_HIDE);
                        add_tray_icon(hwnd);
                    }
                    HoverTarget::Out1 => {
                        let mut items = vec![NONE_OUT1.to_string()];
                        items.extend(st.outputs.iter().map(|d| d.name.clone()));
                        open_capsule_dropdown(hwnd, DropdownKind::Out1, items, layout.combo_out1);
                    }
                    HoverTarget::Out2 => {
                        let mut items = vec![NONE_OUT2.to_string()];
                        items.extend(st.outputs.iter().map(|d| d.name.clone()));
                        open_capsule_dropdown(hwnd, DropdownKind::Out2, items, layout.combo_out2);
                    }
                    HoverTarget::AppLeft => {
                        st.refresh_apps();
                        open_capsule_dropdown(
                            hwnd,
                            DropdownKind::AppLeft,
                            st.sessions.app_names.clone(),
                            layout.combo_left,
                        );
                    }
                    HoverTarget::AppRight => {
                        st.refresh_apps();
                        open_capsule_dropdown(
                            hwnd,
                            DropdownKind::AppRight,
                            st.sessions.app_names.clone(),
                            layout.combo_right,
                        );
                    }
                    HoverTarget::HintLeft => st.trigger_side_media(true),
                    HoverTarget::HintRight => st.trigger_side_media(false),
                    HoverTarget::Refresh => st.refresh_all(false),
                    HoverTarget::Crossfader => {
                        st.drag = DragMode::Crossfader;
                        SetCapture(hwnd);
                        st.update_crossfader_from_x(x, &layout);
                    }
                    HoverTarget::XrossBtn => st.toggle_autoxross(),
                    HoverTarget::AppLeftVol => {
                        st.drag = DragMode::AppLeftVol;
                        SetCapture(hwnd);
                        st.update_app_left_vol_from_x(x, &layout);
                    }
                    HoverTarget::AppRightVol => {
                        st.drag = DragMode::AppRightVol;
                        SetCapture(hwnd);
                        st.update_app_right_vol_from_x(x, &layout);
                    }
                    HoverTarget::Out1Mute => {
                        if !st.selected_out1_id.is_empty() {
                            st.out1_muted = toggle_device_mute(&st.selected_out1_id);
                            st.invalidate();
                        }
                    }
                    HoverTarget::Out1Slider => {
                        if !st.selected_out1_id.is_empty() {
                            st.drag = DragMode::Out1Volume;
                            SetCapture(hwnd);
                            st.update_out1_from_x(x, &layout);
                        }
                    }
                    HoverTarget::Out2Mute => {
                        if !st.selected_out2_id.is_empty() {
                            st.out2_muted = toggle_device_mute(&st.selected_out2_id);
                            st.invalidate();
                        }
                    }
                    HoverTarget::Out2Slider => {
                        if !st.selected_out2_id.is_empty() {
                            st.drag = DragMode::Out2Volume;
                            SetCapture(hwnd);
                            st.update_out2_from_x(x, &layout);
                        }
                    }
                    HoverTarget::ResizeGrip => {
                        st.drag = DragMode::WindowResize;
                        let _ = GetCursorPos(&mut st.drag_start_pt);
                        let _ = GetWindowRect(hwnd, &mut st.drag_start_win);
                        SetCapture(hwnd);
                    }
                    HoverTarget::None => {
                        if pt_in_rect(layout.header, x, y) {
                            st.drag = DragMode::WindowMove;
                            let _ = GetCursorPos(&mut st.drag_start_pt);
                            let _ = GetWindowRect(hwnd, &mut st.drag_start_win);
                            SetCapture(hwnd);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                if st.drag != DragMode::None {
                    st.drag = DragMode::None;
                    let _ = ReleaseCapture();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK | WM_MBUTTONDOWN => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let layout = Layout::compute(rc.right, rc.bottom);
                if pt_in_rect(layout.crossfader_track, x, y) {
                    st.stop_autoxross();
                    st.set_slider_val(0);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
                if st.hover == HoverTarget::AppLeftVol {
                    let step = if delta > 0 { 0.05 } else { -0.05 };
                    st.app_left_vol = (st.app_left_vol + step).clamp(0.0, 1.0);
                    st.apply_volumes();
                    st.invalidate();
                } else if st.hover == HoverTarget::AppRightVol {
                    let step = if delta > 0 { 0.05 } else { -0.05 };
                    st.app_right_vol = (st.app_right_vol + step).clamp(0.0, 1.0);
                    st.apply_volumes();
                    st.invalidate();
                } else if st.hover == HoverTarget::Out1Slider || st.hover == HoverTarget::Out1Mute {
                    if !st.selected_out1_id.is_empty() {
                        let step = if delta > 0 { 0.05 } else { -0.05 };
                        st.out1_vol = (st.out1_vol + step).clamp(0.0, 1.0);
                        if st.out1_vol > 0.0 {
                            st.out1_muted = false;
                        }
                        set_device_volume(&st.selected_out1_id, st.out1_vol);
                        st.invalidate();
                    }
                } else if st.hover == HoverTarget::Out2Slider || st.hover == HoverTarget::Out2Mute {
                    if !st.selected_out2_id.is_empty() {
                        let step = if delta > 0 { 0.05 } else { -0.05 };
                        st.out2_vol = (st.out2_vol + step).clamp(0.0, 1.0);
                        if st.out2_vol > 0.0 {
                            st.out2_muted = false;
                        }
                        set_device_volume(&st.selected_out2_id, st.out2_vol);
                        st.invalidate();
                    }
                } else {
                    st.stop_autoxross();
                    let step = if delta > 0 { 10 } else { -10 };
                    st.set_slider_val(st.slider_val + step);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let vk = wparam.0 as u32;
                match vk {
                    0x51 => st.trigger_side_media(true),  // 'Q'
                    0x45 => st.trigger_side_media(false), // 'E'
                    0x58 => st.toggle_autoxross(),        // 'X' (4-second auto crossfade!)
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_DROPDOWN_PICKED => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let idx = lparam.0 as usize;
                if let Some(kind) = DropdownKind::from_usize(wparam.0) {
                    match kind {
                        DropdownKind::Out1 => st.on_out1_picked(idx),
                        DropdownKind::Out2 => st.on_out2_picked(idx),
                        DropdownKind::AppLeft => {
                            if let Some(name) = st.sessions.app_names.get(idx).cloned() {
                                st.selected_left = name;
                                if st.mirror.is_running() || !st.selected_out2_id.is_empty() {
                                    st.restart_router();
                                } else {
                                    st.apply_volumes();
                                }
                                st.invalidate();
                            }
                        }
                        DropdownKind::AppRight => {
                            if let Some(name) = st.sessions.app_names.get(idx).cloned() {
                                st.selected_right = name;
                                if st.mirror.is_running() || !st.selected_out2_id.is_empty() {
                                    st.restart_router();
                                } else {
                                    st.apply_volumes();
                                }
                                st.invalidate();
                            }
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                match wparam.0 {
                    TIMER_XROSS => st.tick_autoxross(),
                    TIMER_REFRESH_MASTER => {
                        let mut changed = false;
                        if st.drag != DragMode::Out1Volume && !st.selected_out1_id.is_empty() {
                            let (v1, m1) = get_device_volume_and_mute(&st.selected_out1_id);
                            if (v1 - st.out1_vol).abs() > 0.005 || m1 != st.out1_muted {
                                st.out1_vol = v1;
                                st.out1_muted = m1;
                                changed = true;
                            }
                        }
                        if st.drag != DragMode::Out2Volume && !st.selected_out2_id.is_empty() {
                            let (v2, m2) = get_device_volume_and_mute(&st.selected_out2_id);
                            if (v2 - st.out2_vol).abs() > 0.005 || m2 != st.out2_muted {
                                st.out2_vol = v2;
                                st.out2_muted = m2;
                                changed = true;
                            }
                        }
                        if changed {
                            st.invalidate();
                        }
                    }
                    TIMER_DELAYED_REFRESH_APPS => {
                        let _ = KillTimer(hwnd, TIMER_DELAYED_REFRESH_APPS);
                        st.refresh_apps();
                        st.invalidate();
                    }
                    TIMER_DELAYED_MIRROR => {
                        let _ = KillTimer(hwnd, TIMER_DELAYED_MIRROR);
                        st.restart_router();
                        st.invalidate();
                    }
                    TIMER_FLASH_CLEAR => {
                        let _ = KillTimer(hwnd, TIMER_FLASH_CLEAR);
                        st.flash_left = false;
                        st.flash_right = false;
                        st.invalidate();
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONDBLCLK || ev == WM_LBUTTONUP {
                if !ptr.is_null() {
                    let st = &mut *ptr;
                    st.in_tray = false;
                }
                remove_tray_icon(hwnd);
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            } else if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                CMD_TRAY_SHOW => {
                    if !ptr.is_null() {
                        (*ptr).in_tray = false;
                    }
                    remove_tray_icon(hwnd);
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                }
                CMD_TRAY_EXIT => {
                    if !ptr.is_null() {
                        (*ptr).in_tray = false;
                    }
                    remove_tray_icon(hwnd);
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                    show_close_dialog(hwnd);
                }
                9901 => {
                    // Minimize from close dialog
                    if !ptr.is_null() {
                        (*ptr).in_tray = true;
                    }
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    add_tray_icon(hwnd);
                }
                9902 => {
                    // Confirmed exit & restore
                    if !ptr.is_null() {
                        (*ptr).restore_system_defaults();
                    }
                    remove_tray_icon(hwnd);
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            show_close_dialog(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            remove_tray_icon(hwnd);
            if !ptr.is_null() {
                let mut st = Box::from_raw(ptr);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                st.restore_system_defaults();
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    init_com_sta();

    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class_name = to_wide("SphereXrossMixerMainRS");

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: hinst,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(null_mut()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let x = ((screen_w - INIT_W) / 2).max(0);
        let y = 30;

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(to_wide(APP_TITLE).as_ptr()),
            WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            x,
            y,
            INIT_W,
            INIT_H,
            None,
            None,
            hinst,
            None,
        )
        .expect("No se pudo crear la ventana principal");

        let _ = ShowWindow(hwnd, SW_SHOW);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
