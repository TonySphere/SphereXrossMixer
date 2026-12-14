import os
import sys
import asyncio
import threading
import ctypes
import tkinter as tk
from tkinter import ttk, messagebox
import numpy as np
import pyaudiowpatch as pyaudio
import comtypes
from comtypes import GUID, HRESULT, COMMETHOD
from ctypes.wintypes import LPCWSTR, DWORD
from pycaw.pycaw import AudioUtilities
from pycaw.constants import DEVICE_STATE, EDataFlow
import pystray
from PIL import Image, ImageDraw, ImageTk

try:
    from winrt.windows.media.control import GlobalSystemMediaTransportControlsSessionManager as MediaManager
    HAS_WINRT = True
except Exception:
    HAS_WINRT = False

NOMBRE_APP = "SphereXrossMixer"

def resource_path(filename):
    base = getattr(sys, "_MEIPASS", os.path.dirname(os.path.abspath(__file__)))
    return os.path.join(base, filename)

CLSID_PolicyConfigClient = GUID("{870af99c-171d-4f9e-af0d-e63df40c2bc9}")
IID_IPolicyConfig = GUID("{f8679f50-850a-41cf-9c72-430f290290c8}")
class IPolicyConfig(comtypes.IUnknown):
    _iid_ = IID_IPolicyConfig
    _methods_ = [
        COMMETHOD([], HRESULT, "GetMixFormat", (["in"], LPCWSTR, "pszDeviceName"), (["out"], ctypes.c_void_p, "ppFormat")),
        COMMETHOD([], HRESULT, "GetDeviceFormat", (["in"], LPCWSTR, "pszDeviceName"), (["in"], ctypes.c_int, "bDefault"), (["out"], ctypes.c_void_p, "ppFormat")),
        COMMETHOD([], HRESULT, "ResetDeviceFormat", (["in"], LPCWSTR, "pszDeviceName")),
        COMMETHOD([], HRESULT, "SetDeviceFormat", (["in"], LPCWSTR, "pszDeviceName"), (["in"], ctypes.c_void_p, "pEndpointFormat"), (["in"], ctypes.c_void_p, "MixFormat")),
        COMMETHOD([], HRESULT, "GetProcessingPeriod", (["in"], LPCWSTR, "pszDeviceName"), (["in"], ctypes.c_int, "bDefault"), (["out"], ctypes.c_void_p, "pmftDefaultPeriod"), (["out"], ctypes.c_void_p, "pmftMinimumPeriod")),
        COMMETHOD([], HRESULT, "SetProcessingPeriod", (["in"], LPCWSTR, "pszDeviceName"), (["in"], ctypes.c_void_p, "pmftPeriod")),
        COMMETHOD([], HRESULT, "GetShareMode", (["in"], LPCWSTR, "pszDeviceName"), (["out"], ctypes.c_void_p, "pMode")),
        COMMETHOD([], HRESULT, "SetShareMode", (["in"], LPCWSTR, "pszDeviceName"), (["in"], ctypes.c_void_p, "pMode")),
        COMMETHOD([], HRESULT, "GetPropertyValue", (["in"], LPCWSTR, "pszDeviceName"), (["in"], ctypes.c_void_p, "key"), (["out"], ctypes.c_void_p, "pv")),
        COMMETHOD([], HRESULT, "SetPropertyValue", (["in"], LPCWSTR, "pszDeviceName"), (["in"], ctypes.c_void_p, "key"), (["in"], ctypes.c_void_p, "pv")),
        COMMETHOD([], HRESULT, "SetDefaultEndpoint", (["in"], LPCWSTR, "pszDeviceName"), (["in"], DWORD, "role")),
        COMMETHOD([], HRESULT, "SetEndpointVisibility", (["in"], LPCWSTR, "pszDeviceName"), (["in"], ctypes.c_int, "bVisible")),
    ]

def set_windows_default_device(device_id):
    if not device_id:
        return
    try:
        comtypes.CoInitialize()
        policy = comtypes.CoCreateInstance(CLSID_PolicyConfigClient, IPolicyConfig, comtypes.CLSCTX_ALL)
        for role in (0, 1, 2):
            policy.SetDefaultEndpoint(device_id, role)
    except Exception:
        pass
class ModernCrossfader:
    def __init__(self, root):
        self.root = root
        self.root.title(NOMBRE_APP)
        self.root.overrideredirect(True)
        self.root.attributes("-topmost", True)
        self.root.attributes("-alpha", 0.96)
        self.bg_color, self.header_color, self.border_color = "#09090b", "#121215", "#27272a"
        self.track_color, self.accent_left, self.accent_right = "#1f1f23", "#84cc16", "#a855f7"
        self.thumb_fill, self.thumb_border = "#18181b", "#e4e4e7"
        self.root.configure(bg=self.border_color)
        self.width, self.height, self.min_width, self.min_height = 560, 200, 460, 190
        x_pos = (self.root.winfo_screenwidth() // 2) - (self.width // 2)
        self.root.geometry(f"{self.width}x{self.height}+{x_pos}+30")
        self.container = tk.Frame(self.root, bg=self.bg_color)
        self.container.pack(fill="both", expand=True, padx=1, pady=1)

        self.sessions, self.devices_map = {}, {}
        self.original_volumes = {}
        self.original_default_id = None
        self.slider_val = 0
        self.mirror_running, self.mirror_thread = False, None
        self.autoxross_running = False
        self.autoxross_after_id = None
        self.tray_icon = None
        self.header_logo_tk = None
        self.win_icon_tk = None
        self.xross_btn_tk = None
        self.tray_pil_img = None

        self.load_custom_assets()
        self.capture_initial_state()
        self.setup_styles()
        self.build_ui()
        self.refresh_all()
        self.root.protocol("WM_DELETE_WINDOW", self.confirm_close)
    def remove_dark_bg(self, pil_img, threshold=32):
        img = pil_img.convert("RGBA")
        arr = np.array(img, dtype=np.int16)
        if np.mean(arr[:, :, 3]) < 240:
            bbox = img.getbbox()
            return img.crop(bbox) if bbox else img
        mask = (arr[:, :, 0] < threshold) & (arr[:, :, 1] < threshold) & (arr[:, :, 2] < threshold)
        h, w = mask.shape
        visited = np.zeros_like(mask, dtype=bool)
        stack = [(0, x) for x in range(w) if mask[0, x]] + [(h-1, x) for x in range(w) if mask[h-1, x]]
        while stack:
            y, x = stack.pop()
            if 0 <= y < h and 0 <= x < w and not visited[y, x] and mask[y, x]:
                visited[y, x] = True
                stack.extend([(y-1, x), (y+1, x), (y, x-1), (y, x+1)])
        arr[visited, 3] = 0
        out = Image.fromarray(arr.astype(np.uint8), "RGBA")
        bbox = out.getbbox()
        return out.crop(bbox) if bbox else out

    def load_custom_assets(self):
        logo_p = resource_path("logo.png")
        if os.path.exists(logo_p):
            try:
                raw_logo = self.remove_dark_bg(Image.open(logo_p))
                self.tray_pil_img = raw_logo.resize((64, 64), Image.LANCZOS)
                self.header_logo_tk = ImageTk.PhotoImage(raw_logo.resize((24, 24), Image.LANCZOS))
                self.win_icon_tk = ImageTk.PhotoImage(raw_logo.resize((32, 32), Image.LANCZOS))
                self.root.iconphoto(True, self.win_icon_tk)
            except Exception:
                pass
        xross_p = resource_path("xross_btn.png")
        if os.path.exists(xross_p):
            try:
                raw_x = self.remove_dark_bg(Image.open(xross_p), threshold=28)
                ratio = 44 / raw_x.height
                new_w = max(44, int(raw_x.width * ratio))
                self.xross_btn_tk = ImageTk.PhotoImage(raw_x.resize((new_w, 44), Image.LANCZOS))
            except Exception:
                pass

    def capture_initial_state(self):
        try:
            def_dev = AudioUtilities.GetSpeakers()
            if def_dev:
                self.original_default_id = def_dev.id
        except Exception:
            pass
    def setup_styles(self):
        s = ttk.Style()
        s.theme_use("clam")
        s.configure("Dark.TCombobox", fieldbackground="#141417", background="#1f1f23", foreground="#f4f4f5",
                    arrowcolor="#a1a1aa", bordercolor="#27272a", lightcolor="#141417", darkcolor="#141417", padding=4)
        s.map("Dark.TCombobox", fieldbackground=[("readonly", "#141417")],
              selectbackground=[("readonly", "#141417")], selectforeground=[("readonly", "#ffffff")])

    def build_ui(self):
        header = tk.Frame(self.container, bg=self.header_color, height=34)
        header.pack(fill="x", side="top")
        header.pack_propagate(False)
        header.bind("<ButtonPress-1>", self.start_move)
        header.bind("<B1-Motion>", self.do_move)

        if self.header_logo_tk:
            badge = tk.Label(header, image=self.header_logo_tk, bg=self.header_color)
            badge.pack(side="left", padx=(8, 6))
        else:
            badge = tk.Canvas(header, width=16, height=16, bg=self.header_color, highlightthickness=0)
            badge.pack(side="left", padx=(10, 6))
            badge.create_arc(2, 2, 14, 14, start=90, extent=180, fill=self.accent_left, outline="")
            badge.create_arc(2, 2, 14, 14, start=270, extent=180, fill=self.accent_right, outline="")
        badge.bind("<ButtonPress-1>", self.start_move)
        badge.bind("<B1-Motion>", self.do_move)

        lbl_title = tk.Label(header, text=NOMBRE_APP, bg=self.header_color, fg="#f4f4f5", font=("Segoe UI", 9, "bold"))
        lbl_title.pack(side="left")
        lbl_title.bind("<ButtonPress-1>", self.start_move)
        lbl_title.bind("<B1-Motion>", self.do_move)

        btn_close = tk.Label(header, text="✕", bg=self.header_color, fg="#71717a", font=("Segoe UI", 9, "bold"), cursor="hand2", width=3)
        btn_close.pack(side="right", fill="y")
        btn_close.bind("<Button-1>", lambda e: self.confirm_close())
        btn_close.bind("<Enter>", lambda e: btn_close.config(bg="#dc2626", fg="#ffffff"))
        btn_close.bind("<Leave>", lambda e: btn_close.config(bg=self.header_color, fg="#71717a"))

        btn_min = tk.Label(header, text="—", bg=self.header_color, fg="#71717a", font=("Segoe UI", 9, "bold"), cursor="hand2", width=3)
        btn_min.pack(side="right", fill="y")
        btn_min.bind("<Button-1>", lambda e: self.minimize_to_tray())
        btn_min.bind("<Enter>", lambda e: btn_min.config(bg="#27272a", fg="#ffffff"))
        btn_min.bind("<Leave>", lambda e: btn_min.config(bg=self.header_color, fg="#71717a"))

        self.combo_out2 = ttk.Combobox(header, width=17, state="readonly", style="Dark.TCombobox", font=("Segoe UI", 8))
        self.combo_out2.pack(side="right", padx=(0, 6), pady=3)
        self.combo_out2.bind("<<ComboboxSelected>>", self.on_second_output_changed)

        lbl_spk2 = tk.Label(header, text="+🔊", bg=self.header_color, fg=self.accent_right, font=("Segoe UI", 8, "bold"))
        lbl_spk2.pack(side="right", padx=(6, 3))

        self.combo_out = ttk.Combobox(header, width=17, state="readonly", style="Dark.TCombobox", font=("Segoe UI", 8))
        self.combo_out.pack(side="right", padx=(0, 2), pady=3)
        self.combo_out.bind("<<ComboboxSelected>>", self.on_output_changed)

        lbl_spk1 = tk.Label(header, text="🔊", bg=self.header_color, fg=self.accent_left, font=("Segoe UI", 8))
        lbl_spk1.pack(side="right", padx=(0, 3))
        top = tk.Frame(self.container, bg=self.bg_color)
        top.pack(fill="x", padx=10, pady=(10, 2))

        left_col = tk.Frame(top, bg=self.bg_color)
        left_col.pack(side="left")
        left_row = tk.Frame(left_col, bg=self.bg_color)
        left_row.pack(anchor="w")
        self.combo_left = ttk.Combobox(left_row, width=17, state="readonly", style="Dark.TCombobox", font=("Segoe UI", 9))
        self.combo_left.pack(side="left")
        self.combo_left.bind("<<ComboboxSelected>>", lambda e: self.apply_volumes())
        self.lbl_vol_left = tk.Label(left_row, text="50%", bg=self.bg_color, fg=self.accent_left, font=("Segoe UI", 9, "bold"), width=5)
        self.lbl_vol_left.pack(side="left", padx=(4, 0))
        self.lbl_hint_left = tk.Label(left_col, text="[Q] Play / Pause", bg=self.bg_color, fg="#71717a", font=("Segoe UI", 7, "bold"), cursor="hand2")
        self.lbl_hint_left.pack(anchor="w", pady=(2, 0))
        self.lbl_hint_left.bind("<Button-1>", lambda e: self.trigger_media("left"))

        right_col = tk.Frame(top, bg=self.bg_color)
        right_col.pack(side="right")
        right_row = tk.Frame(right_col, bg=self.bg_color)
        right_row.pack(anchor="e")
        self.combo_right = ttk.Combobox(right_row, width=17, state="readonly", style="Dark.TCombobox", font=("Segoe UI", 9))
        self.combo_right.pack(side="right")
        self.combo_right.bind("<<ComboboxSelected>>", lambda e: self.apply_volumes())
        self.lbl_vol_right = tk.Label(right_row, text="50%", bg=self.bg_color, fg=self.accent_right, font=("Segoe UI", 9, "bold"), width=5)
        self.lbl_vol_right.pack(side="right", padx=(0, 4))
        self.lbl_hint_right = tk.Label(right_col, text="[E] Play / Pause", bg=self.bg_color, fg="#71717a", font=("Segoe UI", 7, "bold"), cursor="hand2")
        self.lbl_hint_right.pack(anchor="e", pady=(2, 0))
        self.lbl_hint_right.bind("<Button-1>", lambda e: self.trigger_media("right"))

        btn_refresh = tk.Label(top, text="↻", bg=self.bg_color, fg="#a1a1aa", font=("Segoe UI", 12, "bold"), cursor="hand2")
        btn_refresh.pack(side="top", pady=4)
        btn_refresh.bind("<Button-1>", lambda e: self.refresh_all())
        btn_refresh.bind("<Enter>", lambda e: btn_refresh.config(fg="#ffffff"))
        btn_refresh.bind("<Leave>", lambda e: btn_refresh.config(fg="#a1a1aa"))

        mid = tk.Frame(self.container, bg=self.bg_color)
        mid.pack(fill="x", padx=8, pady=(2, 0))

        self.canvas = tk.Canvas(mid, height=34, bg=self.bg_color, highlightthickness=0, cursor="hand2")
        self.canvas.pack(fill="x", expand=True)
        self.canvas.bind("<Button-1>", lambda e: self.update_from_mouse(e.x))
        self.canvas.bind("<B1-Motion>", lambda e: self.update_from_mouse(e.x))
        self.canvas.bind("<Double-Button-1>", self.reset_center)
        self.canvas.bind("<Button-2>", self.reset_center)
        self.canvas.bind("<Configure>", lambda e: self.draw_slider())

        bottom = tk.Frame(self.container, bg=self.bg_color)
        bottom.pack(fill="both", expand=True, padx=8, pady=(0, 6))

        if self.xross_btn_tk:
            self.btn_autoxross = tk.Label(bottom, image=self.xross_btn_tk, bg=self.bg_color, cursor="hand2")
            self.btn_autoxross.pack(side="top")
            self.btn_autoxross.bind("<Button-1>", lambda e: self.toggle_autoxross())
        else:
            self.btn_autoxross = tk.Canvas(bottom, width=86, height=40, bg=self.bg_color, highlightthickness=0, cursor="hand2")
            self.btn_autoxross.pack(side="top")
            self.draw_3d_xross_fallback(False)
            self.btn_autoxross.bind("<Button-1>", lambda e: self.toggle_autoxross())

        self.root.bind("<MouseWheel>", self.on_mouse_wheel)
        self.root.bind("<KeyPress-q>", lambda e: self.trigger_media("left"))
        self.root.bind("<KeyPress-Q>", lambda e: self.trigger_media("left"))
        self.root.bind("<KeyPress-e>", lambda e: self.trigger_media("right"))
        self.root.bind("<KeyPress-E>", lambda e: self.trigger_media("right"))

        grip = tk.Label(bottom, text="◢", bg=self.bg_color, fg="#52525b", font=("Segoe UI", 8), cursor="size_nw_se")
        grip.place(relx=1.0, rely=1.0, anchor="se")
        grip.bind("<ButtonPress-1>", self.start_resize)
        grip.bind("<B1-Motion>", self.do_resize)
        grip.bind("<Enter>", lambda e: grip.config(fg="#a1a1aa"))
        grip.bind("<Leave>", lambda e: grip.config(fg="#52525b"))
    def draw_3d_xross_fallback(self, active):
        c = self.btn_autoxross
        if not isinstance(c, tk.Canvas): return
        c.delete("all")
        c.create_polygon(24, 6, 34, 6, 43, 18, 52, 6, 62, 6, 49, 22, 63, 37, 52, 37, 43, 25, 34, 37, 23, 37, 37, 22,
                         fill="#18181b", outline="#e4e4e7", width=2)
        c.create_line(26, 8, 43, 21, fill=self.accent_left, width=4)
        c.create_line(60, 8, 43, 21, fill=self.accent_right, width=4)
        c.create_line(26, 35, 43, 21, fill=self.accent_right, width=4)
        c.create_line(60, 35, 43, 21, fill=self.accent_left, width=4)
        c.create_text(43, 21, text="Xross", fill="#ffffff" if not active else self.accent_left, font=("Segoe UI", 9, "bold"))

    def draw_rounded_rect(self, x1, y1, x2, y2, r, **kwargs):
        pts = [x1+r, y1, x2-r, y1, x2, y1, x2, y1+r, x2, y2-r, x2, y2, x2-r, y2, x1+r, y2, x1, y2, x1, y2-r, x1, y1+r, x1, y1]
        return self.canvas.create_polygon(pts, smooth=True, **kwargs)

    def draw_slider(self):
        self.canvas.delete("all")
        w = self.canvas.winfo_width() if self.canvas.winfo_width() > 1 else self.width - 28
        h = self.canvas.winfo_height() if self.canvas.winfo_height() > 1 else 34
        ty, lx, rx, cx = h // 2, 16, w - 16, w // 2
        self.canvas.create_line(lx, ty-8, lx, ty+8, fill=self.accent_left, width=1.5)
        self.canvas.create_line(rx, ty-8, rx, ty+8, fill=self.accent_right, width=1.5)
        self.canvas.create_line(cx, ty-10, cx, ty+10, fill="#52525b", width=2)
        self.canvas.create_line(lx, ty, rx, ty, fill=self.track_color, width=7, capstyle="round")
        thumb_x = cx + (self.slider_val / 100.0) * ((rx - lx) / 2)
        if self.slider_val < 0:
            self.canvas.create_line(thumb_x, ty, cx, ty, fill=self.accent_left, width=7, capstyle="round")
        elif self.slider_val > 0:
            self.canvas.create_line(cx, ty, thumb_x, ty, fill=self.accent_right, width=7, capstyle="round")
        x1, y1, x2, y2 = thumb_x - 7, ty - 12, thumb_x + 7, ty + 12
        border = self.accent_left if self.slider_val < 0 else (self.accent_right if self.slider_val > 0 else self.thumb_border)
        self.draw_rounded_rect(x1, y1, x2, y2, r=4, fill=self.thumb_fill, outline=border, width=1.5)
        self.canvas.create_line(thumb_x, y1+5, thumb_x, y2-5, fill="#ffffff", width=1.5)

    def update_from_mouse(self, event_x):
        self.stop_autoxross()
        w = self.canvas.winfo_width()
        lx, rx, cx = 16, w - 16, w // 2
        if rx - lx <= 0: return
        clamped = max(lx, min(rx, event_x))
        raw = ((clamped - cx) / ((rx - lx) / 2)) * 100
        self.slider_val = 0 if abs(raw) < 4 else int(round(raw))
        self.draw_slider()
        self.apply_volumes()

    def on_mouse_wheel(self, event):
        if isinstance(event.widget, ttk.Combobox): return
        self.stop_autoxross()
        step = 10 if event.delta > 0 else -10
        self.slider_val = max(-100, min(100, self.slider_val + step))
        self.draw_slider()
        self.apply_volumes()

    def reset_center(self, event=None):
        self.stop_autoxross()
        self.slider_val = 0
        self.draw_slider()
        self.apply_volumes()
    def toggle_autoxross(self):
        if self.autoxross_running:
            self.stop_autoxross()
            return
        self.autoxross_running = True
        self.draw_3d_xross_fallback(True)
        start_val = float(self.slider_val)
        target_val = 100.0 if start_val <= 0 else -100.0
        steps, interval_ms = 80, 50
        delta = (target_val - start_val) / steps
        self._step_autoxross(start_val, target_val, delta, 0, steps, interval_ms)

    def _step_autoxross(self, current, target, delta, step_idx, total_steps, interval_ms):
        if not self.autoxross_running: return
        if step_idx >= total_steps:
            self.slider_val = int(round(target))
            self.draw_slider()
            self.apply_volumes()
            self.stop_autoxross()
            return
        next_val = current + delta
        self.slider_val = int(round(next_val))
        self.draw_slider()
        self.apply_volumes()
        self.autoxross_after_id = self.root.after(
            interval_ms, self._step_autoxross, next_val, target, delta, step_idx + 1, total_steps, interval_ms
        )

    def stop_autoxross(self):
        self.autoxross_running = False
        if self.autoxross_after_id:
            try: self.root.after_cancel(self.autoxross_after_id)
            except Exception: pass
            self.autoxross_after_id = None
        self.draw_3d_xross_fallback(False)

    def trigger_media(self, side):
        app_name = self.combo_left.get() if side == "left" else self.combo_right.get()
        lbl = self.lbl_hint_left if side == "left" else self.lbl_hint_right
        color = self.accent_left if side == "left" else self.accent_right
        if not app_name: return
        lbl.config(fg=color)
        self.root.after(220, lambda: lbl.config(fg="#71717a"))
        threading.Thread(target=self._send_play_pause, args=(app_name.lower(),), daemon=True).start()

    def _send_play_pause(self, target_name):
        matched = False
        if HAS_WINRT:
            try:
                async def toggle():
                    mgr = await MediaManager.request_async()
                    for session in mgr.get_sessions():
                        aid = (session.source_app_user_model_id or "").lower()
                        if target_name in aid:
                            await session.try_toggle_play_pause_async()
                            return True
                    return False
                loop = asyncio.new_event_loop()
                matched = loop.run_until_complete(toggle())
                loop.close()
            except Exception: matched = False
        if not matched:
            ctypes.windll.user32.keybd_event(0xB3, 0, 0, 0)
            ctypes.windll.user32.keybd_event(0xB3, 0, 2, 0)

    def refresh_outputs(self):
        self.devices_map.clear()
        out_names = []
        try:
            default_dev = AudioUtilities.GetSpeakers()
            default_id = default_dev.id if default_dev else None
            devices = AudioUtilities.GetAllDevices(data_flow=EDataFlow.eRender.value, device_state=DEVICE_STATE.ACTIVE.value)
            current_name = None
            for dev in devices:
                if dev.FriendlyName:
                    self.devices_map[dev.FriendlyName] = dev.id
                    out_names.append(dev.FriendlyName)
                    if dev.id == default_id: current_name = dev.FriendlyName
            self.combo_out["values"] = out_names
            if current_name: self.combo_out.set(current_name)
            prev2 = self.combo_out2.get()
            self.combo_out2["values"] = ["Ninguna (Solo 1 salida)"] + out_names
            if prev2 in self.combo_out2["values"]: self.combo_out2.set(prev2)
            else: self.combo_out2.set("Ninguna (Solo 1 salida)")
        except Exception: pass

    def on_output_changed(self, event=None):
        dev_id = self.devices_map.get(self.combo_out.get())
        if dev_id:
            set_windows_default_device(dev_id)
            self.root.after(250, self.refresh_apps)
            if self.mirror_running:
                self.root.after(300, self.on_second_output_changed)

    def on_second_output_changed(self, event=None):
        self.stop_mirror()
        target = self.combo_out2.get()
        if target and target != "Ninguna (Solo 1 salida)" and target != self.combo_out.get():
            self.mirror_running = True
            self.mirror_thread = threading.Thread(target=self._audio_mirror_worker, args=(target,), daemon=True)
            self.mirror_thread.start()

    def stop_mirror(self):
        self.mirror_running = False

    def _audio_mirror_worker(self, target_name):
        p = pyaudio.PyAudio()
        in_stream = out_stream = None
        try:
            wasapi = p.get_host_api_info_by_type(pyaudio.paWASAPI)
            default_spk = p.get_device_info_by_index(wasapi["defaultOutputDevice"])
            loopback = next((d for d in p.get_loopback_device_info_generator() if default_spk["name"] in d["name"]), None)
            target_dev = next((p.get_device_info_by_index(i) for i in range(p.get_device_count())
                               if p.get_device_info_by_index(i)["hostApi"] == wasapi["index"]
                               and p.get_device_info_by_index(i)["maxOutputChannels"] > 0
                               and not p.get_device_info_by_index(i).get("isLoopbackDevice", False)
                               and target_name[:20].lower() in p.get_device_info_by_index(i)["name"].lower()), None)
            if not loopback or not target_dev: return
            in_rate, out_rate = int(loopback["defaultSampleRate"]), int(target_dev["defaultSampleRate"])
            in_ch, out_ch = min(int(loopback["maxInputChannels"]), 2), min(int(target_dev["maxOutputChannels"]), 2)
            out_stream = p.open(format=pyaudio.paInt16, channels=out_ch, rate=out_rate, output=True, output_device_index=target_dev["index"], frames_per_buffer=64)
            def callback(in_data, frame_count, time_info, status):
                if out_stream and self.mirror_running:
                    try:
                        data = np.frombuffer(in_data, dtype=np.int16).reshape(-1, in_ch)
                        if in_ch != out_ch:
                            data = np.repeat(data, out_ch, axis=1) if out_ch > in_ch else data[:, :out_ch]
                        if in_rate != out_rate:
                            new_len = int(round(len(data) * out_rate / in_rate))
                            data = data[np.linspace(0, len(data) - 1, new_len).astype(np.int32)]
                        out_stream.write(data.astype(np.int16).tobytes())
                    except Exception: pass
                return (None, pyaudio.paContinue)
            in_stream = p.open(format=pyaudio.paInt16, channels=in_ch, rate=in_rate, input=True, input_device_index=loopback["index"], frames_per_buffer=64, stream_callback=callback)
            in_stream.start_stream()
            while self.mirror_running and in_stream.is_active():
                threading.Event().wait(0.2)
        except Exception: pass
        finally:
            if in_stream:
                try: in_stream.stop_stream(); in_stream.close()
                except Exception: pass
            if out_stream:
                try: out_stream.close()
                except Exception: pass
            p.terminate()

    def refresh_apps(self):
        prev_l, prev_r = self.combo_left.get(), self.combo_right.get()
        self.sessions.clear()
        names = []
        for s in AudioUtilities.GetAllSessions():
            if s.Process:
                name = s.Process.name().replace(".exe", "")
                if name not in self.sessions:
                    self.sessions[name] = []
                    names.append(name)
                if name not in self.original_volumes:
                    try: self.original_volumes[name] = s.SimpleAudioVolume.GetMasterVolume()
                    except Exception: self.original_volumes[name] = 1.0
                self.sessions[name].append(s.SimpleAudioVolume)
        names.sort(key=str.lower)
        self.combo_left["values"] = names
        self.combo_right["values"] = names
        if prev_l in names: self.combo_left.set(prev_l)
        if prev_r in names: self.combo_right.set(prev_r)

    def refresh_all(self):
        self.refresh_outputs()
        self.refresh_apps()

    def set_app_volume(self, app_name, vol):
        for ctrl in self.sessions.get(app_name, []):
            try: ctrl.SetMasterVolume(vol, None)
            except Exception: pass

    def apply_volumes(self):
        v = self.slider_val
        vl, vr = (100 - v) / 200.0, (100 + v) / 200.0
        self.lbl_vol_left.config(text=f"{int(round(vl * 100))}%")
        self.lbl_vol_right.config(text=f"{int(round(vr * 100))}%")
        self.set_app_volume(self.combo_left.get(), vl)
        self.set_app_volume(self.combo_right.get(), vr)

    def create_tray_image(self):
        if self.tray_pil_img: return self.tray_pil_img
        img = Image.new("RGBA", (64, 64), (9, 9, 11, 255))
        draw = ImageDraw.Draw(img)
        draw.pieslice([8, 8, 56, 56], start=90, end=270, fill=(132, 204, 22, 255))
        draw.pieslice([8, 8, 56, 56], start=270, end=90, fill=(168, 85, 247, 255))
        return img

    def minimize_to_tray(self):
        self.root.withdraw()
        menu = pystray.Menu(pystray.MenuItem("Mostrar SphereXrossMixer", self.restore_from_tray, default=True),
                            pystray.MenuItem("Salir", self.tray_quit))
        self.tray_icon = pystray.Icon(NOMBRE_APP, self.create_tray_image(), NOMBRE_APP, menu)
        threading.Thread(target=self.tray_icon.run, daemon=True).start()

    def restore_from_tray(self, icon=None, item=None):
        if self.tray_icon:
            try: self.tray_icon.stop()
            except Exception: pass
            self.tray_icon = None
        self.root.after(0, self.root.deiconify)

    def tray_quit(self, icon=None, item=None):
        if self.tray_icon:
            try: self.tray_icon.stop()
            except Exception: pass
            self.tray_icon = None
        self.root.after(0, self.confirm_close)

    def confirm_close(self):
        self.root.deiconify()
        if messagebox.askyesno("Cerrar SphereXrossMixer", "¿De verdad quieres cerrar SphereXrossMixer?\nSe restaurarán los volúmenes y salidas originales de Windows.", parent=self.root):
            self.on_close()

    def restore_system_defaults(self):
        for app_name, orig_vol in self.original_volumes.items():
            self.set_app_volume(app_name, orig_vol)
        if self.original_default_id:
            set_windows_default_device(self.original_default_id)

    def start_move(self, e): self._dx, self._dy = e.x, e.y
    def do_move(self, e): self.root.geometry(f"+{self.root.winfo_x() - self._dx + e.x}+{self.root.winfo_y() - self._dy + e.y}")
    def start_resize(self, e): self._rx, self._ry, self._sw, self._sh = e.x_root, e.y_root, self.root.winfo_width(), self.root.winfo_height()
    def do_resize(self, e): self.root.geometry(f"{max(self.min_width, self._sw + (e.x_root - self._rx))}x{max(self.min_height, self._sh + (e.y_root - self._ry))}")
    def on_close(self):
        self.stop_autoxross()
        self.stop_mirror()
        self.restore_system_defaults()
        self.root.destroy()

if __name__ == "__main__":
    root = tk.Tk()
    app = ModernCrossfader(root)
    root.mainloop()
