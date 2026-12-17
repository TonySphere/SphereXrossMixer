use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::core::{
    implement, Error, GUID, HRESULT, IUnknown, Interface, PCWSTR, PROPVARIANT, PWSTR,
};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, BOOL};
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, ActivateAudioInterfaceAsync,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    IAudioRenderClient, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, DEVICE_STATE_ACTIVE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IAgileObject,
    IAgileObject_Impl, BLOB, CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
    STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
};

const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const KSDATAFORMAT_SUBTYPE_PCM: GUID =
    GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);

#[repr(C)]
struct IPolicyConfigVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_mix_format: usize,
    get_device_format: usize,
    reset_device_format: usize,
    set_device_format: usize,
    get_processing_period: usize,
    set_processing_period: usize,
    get_share_mode: usize,
    set_share_mode: usize,
    get_property_value: usize,
    set_property_value: usize,
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, u32) -> HRESULT,
    set_endpoint_visibility: usize,
}

#[repr(C)]
struct IPolicyConfigRaw {
    vtbl: *const IPolicyConfigVtbl,
}

#[derive(Clone, Debug)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn pwstr_to_string_and_free(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = ptr.to_string().unwrap_or_default();
    CoTaskMemFree(Some(ptr.0 as *const c_void));
    s
}

pub fn init_com_sta() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

pub fn set_windows_default_device(device_id: &str) {
    if device_id.is_empty() {
        return;
    }
    unsafe {
        let unk: Result<IUnknown, _> =
            CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL);
        let Ok(unk) = unk else { return };
        let mut raw_ptr: *mut c_void = std::ptr::null_mut();
        let hr = unk.query(&IID_IPOLICY_CONFIG, &mut raw_ptr);
        if hr.is_err() || raw_ptr.is_null() {
            return;
        }
        let policy = &*(raw_ptr as *const IPolicyConfigRaw);
        let wide_id = to_wide(device_id);
        let pcw = PCWSTR(wide_id.as_ptr());
        for role in [
            eConsole.0 as u32,
            eMultimedia.0 as u32,
            eCommunications.0 as u32,
        ] {
            let _ = ((*policy.vtbl).set_default_endpoint)(raw_ptr, pcw, role);
        }
        let _ = ((*policy.vtbl).release)(raw_ptr);
    }
}

pub fn list_output_devices() -> (Vec<AudioOutputDevice>, Option<String>) {
    unsafe {
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return (Vec::new(), None);
        };

        let default_id = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .ok()
            .and_then(|d| d.GetId().ok())
            .map(|p| pwstr_to_string_and_free(p));

        let Ok(collection) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return (Vec::new(), default_id);
        };

        let count = collection.GetCount().unwrap_or(0);
        let mut out = Vec::with_capacity(count as usize);

        for i in 0..count {
            let Ok(dev) = collection.Item(i) else {
                continue;
            };
            let Ok(id_ptr) = dev.GetId() else {
                continue;
            };
            let id = pwstr_to_string_and_free(id_ptr);

            let name = dev
                .OpenPropertyStore(STGM_READ)
                .ok()
                .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName).ok())
                .map(|pv| pv.to_string())
                .unwrap_or_default();

            if !name.is_empty() {
                out.push(AudioOutputDevice { id, name });
            }
        }

        (out, default_id)
    }
}

pub fn get_device_volume_and_mute(device_id: &str) -> (f32, bool) {
    if device_id.is_empty() {
        return (0.0, false);
    }
    unsafe {
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return (0.5, false);
        };
        let wide_id = to_wide(device_id);
        let Ok(dev) = enumerator.GetDevice(PCWSTR(wide_id.as_ptr())) else {
            return (0.5, false);
        };
        let Ok(ep_vol): Result<IAudioEndpointVolume, _> = dev.Activate(CLSCTX_ALL, None) else {
            return (0.5, false);
        };
        let level = ep_vol.GetMasterVolumeLevelScalar().unwrap_or(0.5);
        let muted = ep_vol.GetMute().unwrap_or(BOOL(0)).as_bool();
        (level.clamp(0.0, 1.0), muted)
    }
}

pub fn set_device_volume(device_id: &str, level: f32) {
    if device_id.is_empty() {
        return;
    }
    unsafe {
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return;
        };
        let wide_id = to_wide(device_id);
        let Ok(dev) = enumerator.GetDevice(PCWSTR(wide_id.as_ptr())) else {
            return;
        };
        let Ok(ep_vol): Result<IAudioEndpointVolume, _> = dev.Activate(CLSCTX_ALL, None) else {
            return;
        };
        let clamped = level.clamp(0.0, 1.0);
        let _ = ep_vol.SetMasterVolumeLevelScalar(clamped, std::ptr::null());
        if clamped > 0.0 {
            if let Ok(m) = ep_vol.GetMute() {
                if m.as_bool() {
                    let _ = ep_vol.SetMute(false, std::ptr::null());
                }
            }
        }
    }
}

pub fn set_device_volume_and_mute(device_id: &str, level: f32, muted: bool) {
    if device_id.is_empty() {
        return;
    }
    unsafe {
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return;
        };
        let wide_id = to_wide(device_id);
        let Ok(dev) = enumerator.GetDevice(PCWSTR(wide_id.as_ptr())) else {
            return;
        };
        let Ok(ep_vol): Result<IAudioEndpointVolume, _> = dev.Activate(CLSCTX_ALL, None) else {
            return;
        };
        let _ = ep_vol.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null());
        let _ = ep_vol.SetMute(muted, std::ptr::null());
    }
}

pub fn toggle_device_mute(device_id: &str) -> bool {
    if device_id.is_empty() {
        return false;
    }
    unsafe {
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return false;
        };
        let wide_id = to_wide(device_id);
        let Ok(dev) = enumerator.GetDevice(PCWSTR(wide_id.as_ptr())) else {
            return false;
        };
        let Ok(ep_vol): Result<IAudioEndpointVolume, _> = dev.Activate(CLSCTX_ALL, None) else {
            return false;
        };
        let current = ep_vol.GetMute().unwrap_or(BOOL(0)).as_bool();
        let next = !current;
        let _ = ep_vol.SetMute(next, std::ptr::null());
        next
    }
}

fn process_name_from_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || size == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        let file_name = path.rsplit(['\\', '/']).next().unwrap_or(&path);
        let stripped = file_name
            .strip_suffix(".exe")
            .or_else(|| file_name.strip_suffix(".EXE"))
            .unwrap_or(file_name);
        if stripped.is_empty() {
            None
        } else {
            Some(stripped.to_string())
        }
    }
}

pub struct AudioSessions {
    pub sessions: HashMap<String, Vec<ISimpleAudioVolume>>,
    pub app_pids: HashMap<String, Vec<u32>>,
    pub app_names: Vec<String>,
    pub original_volumes: HashMap<String, f32>,
}

impl AudioSessions {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            app_pids: HashMap::new(),
            app_names: Vec::new(),
            original_volumes: HashMap::new(),
        }
    }

    pub fn refresh(&mut self) {
        self.sessions.clear();
        self.app_pids.clear();
        self.app_names.clear();

        unsafe {
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return;
            };
            let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
                return;
            };
            let Ok(mgr): Result<IAudioSessionManager2, _> = dev.Activate(CLSCTX_ALL, None) else {
                return;
            };
            let Ok(session_enum) = mgr.GetSessionEnumerator() else {
                return;
            };
            let count = session_enum.GetCount().unwrap_or(0);

            for i in 0..count {
                let Ok(ctrl) = session_enum.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                    continue;
                };
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                let Some(name) = process_name_from_pid(pid) else {
                    continue;
                };
                let Ok(vol): Result<ISimpleAudioVolume, _> = ctrl.cast() else {
                    continue;
                };

                if !self.sessions.contains_key(&name) {
                    self.app_names.push(name.clone());
                }
                if !self.original_volumes.contains_key(&name) {
                    let orig = vol.GetMasterVolume().unwrap_or(1.0);
                    self.original_volumes.insert(name.clone(), orig);
                }
                let pid_list = self.app_pids.entry(name.clone()).or_default();
                if !pid_list.contains(&pid) {
                    pid_list.push(pid);
                }
                self.sessions.entry(name).or_default().push(vol);
            }
        }

        self.app_names
            .sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    }

    pub fn get_pids(&self, app_name: &str) -> Vec<u32> {
        self.app_pids.get(app_name).cloned().unwrap_or_default()
    }

    pub fn set_app_volume(&self, app_name: &str, vol: f32) {
        if app_name.is_empty() {
            return;
        }
        let clamped = vol.clamp(0.0, 1.0);
        if let Some(ctrls) = self.sessions.get(app_name) {
            unsafe {
                for ctrl in ctrls {
                    let _ = ctrl.SetMasterVolume(clamped, std::ptr::null());
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn restore_app(&self, app_name: &str) {
        if let Some(&orig) = self.original_volumes.get(app_name) {
            self.set_app_volume(app_name, orig);
        }
    }

    pub fn restore_all(&self) {
        // Restore cached sessions first
        for (app_name, &orig_vol) in &self.original_volumes {
            self.set_app_volume(app_name, orig_vol);
        }

        // Also walk every active render endpoint so apps moved across devices are restored too
        if self.original_volumes.is_empty() {
            return;
        }
        unsafe {
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return;
            };
            let Ok(collection) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
                return;
            };
            let dev_count = collection.GetCount().unwrap_or(0);
            for di in 0..dev_count {
                let Ok(dev) = collection.Item(di) else {
                    continue;
                };
                let Ok(mgr): Result<IAudioSessionManager2, _> = dev.Activate(CLSCTX_ALL, None)
                else {
                    continue;
                };
                let Ok(session_enum) = mgr.GetSessionEnumerator() else {
                    continue;
                };
                let scount = session_enum.GetCount().unwrap_or(0);
                for si in 0..scount {
                    let Ok(ctrl) = session_enum.GetSession(si) else {
                        continue;
                    };
                    let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                        continue;
                    };
                    let pid = ctrl2.GetProcessId().unwrap_or(0);
                    let Some(name) = process_name_from_pid(pid) else {
                        continue;
                    };
                    if let Some(&orig_vol) = self.original_volumes.get(&name) {
                        if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                            let _ = vol.SetMasterVolume(orig_vol.clamp(0.0, 1.0), std::ptr::null());
                        }
                    }
                }
            }
        }
    }
}

pub fn trigger_media_play_pause(app_name: String) {
    if app_name.is_empty() {
        return;
    }
    thread::spawn(move || {
        let target = app_name.to_lowercase();
        let matched = try_winrt_toggle(&target);
        if !matched {
            unsafe {
                keybd_event(0xB3, 0, KEYBD_EVENT_FLAGS(0), 0);
                keybd_event(0xB3, 0, KEYEVENTF_KEYUP, 0);
            }
        }
    });
}

fn try_winrt_toggle(target_name: &str) -> bool {
    let keywords: Vec<&str> = match target_name {
        "brave" => vec!["brave"],
        "youtube music" => vec!["youtube", "ytmusic", "th-ch", "music.youtube"],
        "glassy music" => vec!["glassy", "webview", "electron"],
        _ => vec![target_name],
    };

    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return false;
    };
    let Ok(mgr) = op.get() else {
        return false;
    };
    let Ok(sessions) = mgr.GetSessions() else {
        return false;
    };
    let count = sessions.Size().unwrap_or(0);

    for i in 0..count {
        if let Ok(session) = sessions.GetAt(i) {
            let aid = session
                .SourceAppUserModelId()
                .map(|s| s.to_string().to_lowercase())
                .unwrap_or_default();
            if keywords.iter().any(|k| aid.contains(k)) {
                if let Ok(toggle_op) = session.TryTogglePlayPauseAsync() {
                    let _ = toggle_op.get();
                    return true;
                }
            }
        }
    }

    let first_word = target_name
        .split_whitespace()
        .next()
        .unwrap_or(target_name);
    for i in 0..count {
        if let Ok(session) = sessions.GetAt(i) {
            let aid = session
                .SourceAppUserModelId()
                .map(|s| s.to_string().to_lowercase())
                .unwrap_or_default();
            if !first_word.is_empty() && aid.contains(first_word) {
                if let Ok(toggle_op) = session.TryTogglePlayPauseAsync() {
                    let _ = toggle_op.get();
                    return true;
                }
            }
        }
    }

    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SampleFormat {
    Float32,
    Int16,
    Int32,
}

struct FormatInfo {
    channels: usize,
    sample_rate: u32,
    format: SampleFormat,
}

unsafe fn parse_wave_format(wf: *const WAVEFORMATEX) -> Option<FormatInfo> {
    if wf.is_null() {
        return None;
    }
    let base = &*wf;
    let channels = base.nChannels as usize;
    let sample_rate = base.nSamplesPerSec;
    let bits = base.wBitsPerSample;
    let tag = base.wFormatTag as u32;

    if channels == 0 || sample_rate == 0 {
        return None;
    }

    let fmt = if tag == WAVE_FORMAT_IEEE_FLOAT && bits == 32 {
        SampleFormat::Float32
    } else if tag == 1 && bits == 16 {
        SampleFormat::Int16
    } else if tag == 1 && bits == 32 {
        SampleFormat::Int32
    } else if tag == WAVE_FORMAT_EXTENSIBLE {
        let ext = &*(wf as *const WAVEFORMATEXTENSIBLE);
        let sub = ext.SubFormat;
        if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT && bits == 32 {
            SampleFormat::Float32
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM && bits == 16 {
            SampleFormat::Int16
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM && bits == 32 {
            SampleFormat::Int32
        } else {
            return None;
        }
    } else {
        return None;
    };

    Some(FormatInfo {
        channels,
        sample_rate,
        format: fmt,
    })
}

#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct ActivationHandler(mpsc::Sender<windows::core::Result<IUnknown>>);

impl IAgileObject_Impl for ActivationHandler_Impl {}

#[allow(non_snake_case)]
impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
    fn ActivateCompleted(
        &self,
        activationoperation: Option<&IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let Some(op) = activationoperation else {
            let _ = self.0.send(Err(Error::from_win32()));
            return Ok(());
        };
        let mut hr = HRESULT(0);
        let mut unk: Option<IUnknown> = None;
        unsafe {
            if let Err(e) = op.GetActivateResult(&mut hr, &mut unk) {
                let _ = self.0.send(Err(e));
                return Ok(());
            }
        }
        if hr.is_err() {
            let _ = self.0.send(Err(Error::from(hr)));
            return Ok(());
        }
        match unk {
            Some(u) => {
                let _ = self.0.send(Ok(u));
            }
            None => {
                let _ = self.0.send(Err(Error::from_win32()));
            }
        }
        Ok(())
    }
}

struct ProcessCaptureStream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    queue: VecDeque<f32>,
}

#[repr(C)]
struct BlobPropVariant {
    vt: u16,
    reserved1: u16,
    reserved2: u16,
    reserved3: u16,
    blob: BLOB,
}

const _: () = assert!(std::mem::size_of::<BlobPropVariant>() == std::mem::size_of::<PROPVARIANT>());

impl ProcessCaptureStream {
    unsafe fn open(pid: u32, sample_rate: u32, channels: u16) -> Option<Self> {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };

        let raw_pv = BlobPropVariant {
            vt: VT_BLOB.0,
            reserved1: 0,
            reserved2: 0,
            reserved3: 0,
            blob: BLOB {
                cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                pBlobData: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS) as *mut u8,
            },
        };

        let (tx, rx) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = ActivationHandler(tx).into();

        let op_res = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw_pv as *const BlobPropVariant as *const PROPVARIANT),
            &handler,
        );

        let _op = op_res.ok()?;
        let unk = rx.recv_timeout(Duration::from_secs(3)).ok()?.ok()?;
        let client: IAudioClient = unk.cast().ok()?;

        let block_align = channels * 4;
        let wf = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * block_align as u32,
            nBlockAlign: block_align,
            wBitsPerSample: 32,
            cbSize: 0,
        };

        let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 250_000, 0, &wf, None)
            .ok()?;

        let capture: IAudioCaptureClient = client.GetService().ok()?;
        client.Start().ok()?;

        Some(Self {
            client,
            capture,
            queue: VecDeque::with_capacity(8192),
        })
    }

    unsafe fn drain_packets(&mut self, channels: usize, max_buffered_samples: usize) {
        let mut packet_len = self.capture.GetNextPacketSize().unwrap_or(0);
        while packet_len > 0 {
            let mut data_ptr: *mut u8 = std::ptr::null_mut();
            let mut num_frames: u32 = 0;
            let mut flags: u32 = 0;

            if self
                .capture
                .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                .is_err()
            {
                break;
            }

            let samples = (num_frames as usize) * channels;
            let is_silent = (flags & 0x2) != 0 || data_ptr.is_null();

            if samples > 0 {
                if is_silent {
                    self.queue.extend(std::iter::repeat(0.0).take(samples));
                } else {
                    let slice = std::slice::from_raw_parts(data_ptr as *const f32, samples);
                    self.queue.extend(slice.iter().copied());
                }
            }

            let _ = self.capture.ReleaseBuffer(num_frames);

            if self.queue.len() > max_buffered_samples {
                let drop_count = self.queue.len() - max_buffered_samples;
                self.queue.drain(..drop_count);
            }

            packet_len = self.capture.GetNextPacketSize().unwrap_or(0);
        }
    }
}

impl Drop for ProcessCaptureStream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

pub struct AudioMirror {
    running: Arc<AtomicBool>,
    gain_left: Arc<AtomicU32>,
    gain_right: Arc<AtomicU32>,
    dj_mode_active: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl AudioMirror {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            gain_left: Arc::new(AtomicU32::new(0.5_f32.to_bits())),
            gain_right: Arc::new(AtomicU32::new(0.5_f32.to_bits())),
            dj_mode_active: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn is_dj_mode(&self) -> bool {
        self.running.load(Ordering::Relaxed) && self.dj_mode_active.load(Ordering::Relaxed)
    }

    pub fn set_gains(&self, left: f32, right: f32) {
        self.gain_left
            .store(left.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.gain_right
            .store(right.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        self.dj_mode_active.store(false, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }

    pub fn start(
        &mut self,
        target_device_id: String,
        left_pids: Vec<u32>,
        right_pids: Vec<u32>,
        gain_l: f32,
        gain_r: f32,
    ) {
        self.stop();
        if target_device_id.is_empty() {
            return;
        }
        self.set_gains(gain_l, gain_r);
        let running = Arc::new(AtomicBool::new(true));
        let gl = Arc::clone(&self.gain_left);
        let gr = Arc::clone(&self.gain_right);
        let dj_flag = Arc::clone(&self.dj_mode_active);
        self.running = Arc::clone(&running);

        let want_dj = !left_pids.is_empty() || !right_pids.is_empty();
        dj_flag.store(want_dj, Ordering::SeqCst);

        self.handle = Some(thread::spawn(move || {
            run_audio_router(target_device_id, left_pids, right_pids, gl, gr, running, dj_flag);
        }));
    }
}

impl Drop for AudioMirror {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_audio_router(
    target_id: String,
    left_pids: Vec<u32>,
    right_pids: Vec<u32>,
    gain_left: Arc<AtomicU32>,
    gain_right: Arc<AtomicU32>,
    running: Arc<AtomicBool>,
    dj_flag: Arc<AtomicBool>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let want_dj = !left_pids.is_empty() || !right_pids.is_empty();
        let mut ran_dj = false;

        if want_dj {
            if let Ok(true) = run_process_dj_mixer(
                &target_id,
                &left_pids,
                &right_pids,
                &gain_left,
                &gain_right,
                &running,
            ) {
                ran_dj = true;
            }
        }

        if !ran_dj && running.load(Ordering::Relaxed) {
            dj_flag.store(false, Ordering::SeqCst);
            let _ = run_endpoint_loopback_fallback(&target_id, &running);
        }

        running.store(false, Ordering::SeqCst);
        dj_flag.store(false, Ordering::SeqCst);
        CoUninitialize();
    }
}

/// True DJ Software Mixer: captures App Left & App Right via Windows 11 Per-Process Loopback,
/// applies the crossfader gains in software inside Rust (without touching Windows Volume Mixer),
/// and outputs the mixed stereo signal to Salida 2 (external speaker).
unsafe fn run_process_dj_mixer(
    target_id: &str,
    left_pids: &[u32],
    right_pids: &[u32],
    gain_left: &Arc<AtomicU32>,
    gain_right: &Arc<AtomicU32>,
    running: &Arc<AtomicBool>,
) -> windows::core::Result<bool> {
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let wide_target = to_wide(target_id);
    let dst_dev: IMMDevice = enumerator.GetDevice(PCWSTR(wide_target.as_ptr()))?;
    let ren_client: IAudioClient = dst_dev.Activate(CLSCTX_ALL, None)?;
    let ren_wf = ren_client.GetMixFormat()?;
    let Some(out_fmt) = parse_wave_format(ren_wf) else {
        CoTaskMemFree(Some(ren_wf as *const c_void));
        return Ok(false);
    };

    let sample_rate = out_fmt.sample_rate;
    let cap_channels = 2u16;

    // Open per-process loopback capture streams matching target device sample rate!
    let mut left_caps: Vec<ProcessCaptureStream> = Vec::new();
    for &pid in left_pids {
        if let Some(cap) = ProcessCaptureStream::open(pid, sample_rate, cap_channels) {
            left_caps.push(cap);
        }
    }
    let mut right_caps: Vec<ProcessCaptureStream> = Vec::new();
    for &pid in right_pids {
        if let Some(cap) = ProcessCaptureStream::open(pid, sample_rate, cap_channels) {
            right_caps.push(cap);
        }
    }

    if left_caps.is_empty() && right_caps.is_empty() {
        CoTaskMemFree(Some(ren_wf as *const c_void));
        return Ok(false);
    }

    let ren_init = ren_client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 350_000, 0, ren_wf, None);
    CoTaskMemFree(Some(ren_wf as *const c_void));
    ren_init?;

    let ren_buf_frames = ren_client.GetBufferSize()?;
    let render: IAudioRenderClient = ren_client.GetService()?;
    ren_client.Start()?;

    let max_buf_samples = ((sample_rate as usize) / 10) * (cap_channels as usize); // ~100ms cap
    let mut mix_buf: Vec<f32> = Vec::with_capacity(4096);

    while running.load(Ordering::Relaxed) {
        for c in &mut left_caps {
            c.drain_packets(cap_channels as usize, max_buf_samples);
        }
        for c in &mut right_caps {
            c.drain_packets(cap_channels as usize, max_buf_samples);
        }

        let max_avail_frames = left_caps
            .iter()
            .chain(right_caps.iter())
            .map(|c| c.queue.len() / (cap_channels as usize))
            .max()
            .unwrap_or(0);

        if max_avail_frames == 0 {
            thread::sleep(Duration::from_millis(3));
            continue;
        }

        let padding = ren_client.GetCurrentPadding().unwrap_or(ren_buf_frames);
        let free_frames = ren_buf_frames.saturating_sub(padding) as usize;
        let frames_to_write = max_avail_frames.min(free_frames);

        if frames_to_write == 0 {
            thread::sleep(Duration::from_millis(2));
            continue;
        }

        let gl = f32::from_bits(gain_left.load(Ordering::Relaxed));
        let gr = f32::from_bits(gain_right.load(Ordering::Relaxed));

        mix_buf.clear();
        mix_buf.resize(frames_to_write * out_fmt.channels, 0.0);

        for f in 0..frames_to_write {
            let mut sum_l_ch0 = 0.0f32;
            let mut sum_l_ch1 = 0.0f32;
            for c in &mut left_caps {
                if c.queue.len() >= 2 {
                    sum_l_ch0 += c.queue.pop_front().unwrap_or(0.0);
                    sum_l_ch1 += c.queue.pop_front().unwrap_or(0.0);
                }
            }

            let mut sum_r_ch0 = 0.0f32;
            let mut sum_r_ch1 = 0.0f32;
            for c in &mut right_caps {
                if c.queue.len() >= 2 {
                    sum_r_ch0 += c.queue.pop_front().unwrap_or(0.0);
                    sum_r_ch1 += c.queue.pop_front().unwrap_or(0.0);
                }
            }

            let out0 = (sum_l_ch0 * gl + sum_r_ch0 * gr).clamp(-1.0, 1.0);
            let out1 = (sum_l_ch1 * gl + sum_r_ch1 * gr).clamp(-1.0, 1.0);

            for oc in 0..out_fmt.channels {
                mix_buf[f * out_fmt.channels + oc] = if oc == 0 {
                    out0
                } else if oc == 1 {
                    out1
                } else {
                    0.5 * (out0 + out1)
                };
            }
        }

        if let Ok(out_ptr) = render.GetBuffer(frames_to_write as u32) {
            let total = frames_to_write * out_fmt.channels;
            write_samples(out_ptr, &mix_buf[..total], out_fmt.format);
            let _ = render.ReleaseBuffer(frames_to_write as u32, 0);
        }
    }

    let _ = ren_client.Stop();
    Ok(true)
}

unsafe fn write_samples(out_ptr: *mut u8, src: &[f32], fmt: SampleFormat) {
    match fmt {
        SampleFormat::Float32 => {
            let dst = std::slice::from_raw_parts_mut(out_ptr as *mut f32, src.len());
            dst.copy_from_slice(src);
        }
        SampleFormat::Int16 => {
            let dst = std::slice::from_raw_parts_mut(out_ptr as *mut i16, src.len());
            for (d, &s) in dst.iter_mut().zip(src.iter()) {
                *d = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
        }
        SampleFormat::Int32 => {
            let dst = std::slice::from_raw_parts_mut(out_ptr as *mut i32, src.len());
            for (d, &s) in dst.iter_mut().zip(src.iter()) {
                *d = (s.clamp(-1.0, 1.0) * 2147483647.0) as i32;
            }
        }
    }
}

unsafe fn run_endpoint_loopback_fallback(
    target_id: &str,
    running: &Arc<AtomicBool>,
) -> windows::core::Result<()> {
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;

    let src_dev: IMMDevice = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
    let src_id = pwstr_to_string_and_free(src_dev.GetId()?);
    if src_id.eq_ignore_ascii_case(target_id) {
        return Ok(());
    }

    let wide_target = to_wide(target_id);
    let dst_dev: IMMDevice = enumerator.GetDevice(PCWSTR(wide_target.as_ptr()))?;

    let cap_client: IAudioClient = src_dev.Activate(CLSCTX_ALL, None)?;
    let ren_client: IAudioClient = dst_dev.Activate(CLSCTX_ALL, None)?;

    let cap_wf = cap_client.GetMixFormat()?;
    let ren_wf = ren_client.GetMixFormat()?;

    let (Some(in_fmt), Some(out_fmt)) = (parse_wave_format(cap_wf), parse_wave_format(ren_wf))
    else {
        CoTaskMemFree(Some(cap_wf as *const c_void));
        CoTaskMemFree(Some(ren_wf as *const c_void));
        return Ok(());
    };

    let cap_init = cap_client.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK,
        250_000,
        0,
        cap_wf,
        None,
    );
    let ren_init = ren_client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 400_000, 0, ren_wf, None);

    CoTaskMemFree(Some(cap_wf as *const c_void));
    CoTaskMemFree(Some(ren_wf as *const c_void));

    cap_init?;
    ren_init?;

    let ren_buf_frames = ren_client.GetBufferSize()?;
    let capture: IAudioCaptureClient = cap_client.GetService()?;
    let render: IAudioRenderClient = ren_client.GetService()?;

    cap_client.Start()?;
    ren_client.Start()?;

    let mut f32_in: Vec<f32> = Vec::with_capacity(4096);
    let mut f32_out: Vec<f32> = Vec::with_capacity(4096);

    while running.load(Ordering::Relaxed) {
        let mut packet_len = capture.GetNextPacketSize().unwrap_or(0);
        if packet_len == 0 {
            thread::sleep(Duration::from_millis(3));
            continue;
        }

        while packet_len > 0 && running.load(Ordering::Relaxed) {
            let mut data_ptr: *mut u8 = std::ptr::null_mut();
            let mut num_frames: u32 = 0;
            let mut flags: u32 = 0;

            if capture
                .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                .is_err()
            {
                break;
            }

            let frames = num_frames as usize;
            let is_silent = (flags & 0x2) != 0 || data_ptr.is_null();

            f32_in.clear();
            f32_in.resize(frames * in_fmt.channels, 0.0);

            if !is_silent && frames > 0 {
                match in_fmt.format {
                    SampleFormat::Float32 => {
                        let slice = std::slice::from_raw_parts(
                            data_ptr as *const f32,
                            frames * in_fmt.channels,
                        );
                        f32_in.copy_from_slice(slice);
                    }
                    SampleFormat::Int16 => {
                        let slice = std::slice::from_raw_parts(
                            data_ptr as *const i16,
                            frames * in_fmt.channels,
                        );
                        for (dst, &src) in f32_in.iter_mut().zip(slice.iter()) {
                            *dst = src as f32 / 32768.0;
                        }
                    }
                    SampleFormat::Int32 => {
                        let slice = std::slice::from_raw_parts(
                            data_ptr as *const i32,
                            frames * in_fmt.channels,
                        );
                        for (dst, &src) in f32_in.iter_mut().zip(slice.iter()) {
                            *dst = src as f32 / 2147483648.0;
                        }
                    }
                }
            }

            let _ = capture.ReleaseBuffer(num_frames);

            if frames > 0 {
                let out_frames = if in_fmt.sample_rate == out_fmt.sample_rate {
                    frames
                } else {
                    ((frames as f64) * (out_fmt.sample_rate as f64)
                        / (in_fmt.sample_rate as f64))
                        .round()
                        .max(1.0) as usize
                };

                f32_out.clear();
                f32_out.resize(out_frames * out_fmt.channels, 0.0);

                for of in 0..out_frames {
                    let src_pos = if out_frames > 1 && frames > 1 {
                        (of as f64) * ((frames - 1) as f64) / ((out_frames - 1) as f64)
                    } else {
                        0.0
                    };
                    let idx0 = (src_pos.floor() as usize).min(frames - 1);
                    let idx1 = (idx0 + 1).min(frames - 1);
                    let frac = (src_pos - idx0 as f64) as f32;

                    for oc in 0..out_fmt.channels {
                        let ic = if oc < in_fmt.channels { oc } else { 0 };
                        let s0 = f32_in[idx0 * in_fmt.channels + ic];
                        let s1 = f32_in[idx1 * in_fmt.channels + ic];
                        f32_out[of * out_fmt.channels + oc] = s0 + (s1 - s0) * frac;
                    }
                }

                let padding = ren_client.GetCurrentPadding().unwrap_or(ren_buf_frames);
                let avail = ren_buf_frames.saturating_sub(padding) as usize;
                let write_frames = out_frames.min(avail);

                if write_frames > 0 {
                    if let Ok(out_ptr) = render.GetBuffer(write_frames as u32) {
                        let total_samples = write_frames * out_fmt.channels;
                        write_samples(out_ptr, &f32_out[..total_samples], out_fmt.format);
                        let _ = render.ReleaseBuffer(write_frames as u32, 0);
                    }
                }
            }

            packet_len = capture.GetNextPacketSize().unwrap_or(0);
        }
    }

    let _ = cap_client.Stop();
    let _ = ren_client.Stop();
    Ok(())
}
