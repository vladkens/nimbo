// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The displays on Windows ([crate::system::displays]): the monitors `EnumDisplayMonitors` lists,
//! each rect and work area in pixels over its own effective DPI, named by the display
//! configuration's target (the monitor's EDID name); their changes from `WM_DISPLAYCHANGE` and the
//! work area's `WM_SETTINGCHANGE` to the shell's window ([changed]).

use std::ptr::{null, null_mut};

use windows_sys::Win32::Devices::Display::{
  DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
  DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
  DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo,
  GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows_sys::Win32::Foundation::{LPARAM, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
  EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
  MONITORINFOF_PRIMARY, SPI_SETWORKAREA, WM_DISPLAYCHANGE, WM_SETTINGCHANGE,
};
use windows_sys::core::BOOL;

use crate::geom::Rect;
use crate::system::{Change, Display, notice};

/// The monitors, the primary first.
pub fn displays() -> Vec<Display> {
  let mut monitors: Vec<HMONITOR> = Vec::new();
  let list = &mut monitors as *mut Vec<HMONITOR> as LPARAM;
  // SAFETY: the callback pushes onto the list, which outlives the call.
  unsafe { EnumDisplayMonitors(null_mut(), null(), Some(each), list) };
  let names = names();
  let mut out: Vec<(bool, Display)> =
    monitors.into_iter().filter_map(|m| display(m, &names)).collect();
  out.sort_by_key(|(primary, _)| !primary);
  out.into_iter().map(|(_, d)| d).collect()
}

unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
  // SAFETY: the list `displays` handed in.
  unsafe { (*(list as *mut Vec<HMONITOR>)).push(m) };
  1
}

/// Monitor `m`, and whether it is the primary; named by `names`' entry for its device.
fn display(m: HMONITOR, names: &[(String, String)]) -> Option<(bool, Display)> {
  let mut info = MONITORINFOEXW::default();
  info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
  if unsafe { GetMonitorInfoW(m, &mut info.monitorInfo) } == 0 {
    return None;
  }

  let (mut x, mut y) = (96, 96);
  unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
  let k = x.max(1) as f32 / 96.0;
  let rect = |r: RECT| {
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    Rect::new(r.left as f32 / k, r.top as f32 / k, w / k, h / k)
  };

  let device = text(&info.szDevice);
  let name = names.iter().find(|(d, _)| *d == device).map_or(device.clone(), |n| n.1.clone());
  let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
  let (frame, visible_frame) = (rect(info.monitorInfo.rcMonitor), rect(info.monitorInfo.rcWork));
  Some((primary, Display { name, frame, visible_frame, scale: k }))
}

/// The active paths' GDI device (`\\.\DISPLAY1`) and their monitor's own name, where it has one.
fn names() -> Vec<(String, String)> {
  let (mut np, mut nm) = (0, 0);
  if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) } != 0 {
    return Vec::new();
  }

  let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
  let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
  let (pp, mp) = (paths.as_mut_ptr(), modes.as_mut_ptr());
  let found =
    unsafe { QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, pp, &mut nm, mp, null_mut()) };
  if found != 0 {
    return Vec::new();
  }

  paths.truncate(np as usize);
  let header = |t, size: usize, adapter, id| DISPLAYCONFIG_DEVICE_INFO_HEADER {
    r#type: t,
    size: size as u32,
    adapterId: adapter,
    id,
  };
  let name = |p: &DISPLAYCONFIG_PATH_INFO| {
    let (s, t) = (p.sourceInfo, p.targetInfo);
    let size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>();
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
      header: header(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size, s.adapterId, s.id),
      ..Default::default()
    };
    let size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>();
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
      header: header(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size, t.adapterId, t.id),
      ..Default::default()
    };
    // SAFETY: each packet's header says its type and size.
    let ok = unsafe {
      DisplayConfigGetDeviceInfo(&mut source.header) == 0
        && DisplayConfigGetDeviceInfo(&mut target.header) == 0
    };
    let friendly = text(&target.monitorFriendlyDeviceName);
    (ok && !friendly.is_empty()).then(|| (text(&source.viewGdiDeviceName), friendly))
  };
  paths.iter().filter_map(name).collect()
}

/// A NUL-terminated UTF-16 buffer's text.
fn text(w: &[u16]) -> String {
  String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())])
}

/// Told by every top-level window, the shell's among them: nothing to register.
pub fn watch() -> Result<(), String> {
  Ok(())
}

/// A message to the shell's window: a display came, went or changed, or a work area did.
pub(super) fn changed(msg: u32, wp: WPARAM) {
  if msg == WM_DISPLAYCHANGE || msg == WM_SETTINGCHANGE && wp == SPI_SETWORKAREA as WPARAM {
    notice(Change::Displays);
  }
}
