// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The count on the app's icon on Windows ([crate::Main::set_badge]): an overlay on each window's
//! taskbar button (`ITaskbarList3::SetOverlayIcon`), the picture `platform::badge` draws at the
//! small icon's size for the window's DPI, with its text for Narrator. A button the taskbar makes
//! later (a window opened or shown again, Explorer restarted) says so with
//! `TaskbarButtonCreated`, and a window that moves to a monitor of another DPI with
//! `WM_DPICHANGED`: its overlay is set again then.
//!
//! The interface is called through its vtable by slot number as in [super::super::text] (the
//! order of `shobjidl_core.h`).

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Shell::TaskbarList;
use windows_sys::Win32::UI::WindowsAndMessaging::{
  ChangeWindowMessageFilterEx, DestroyIcon, HICON, MSGFLT_ALLOW, RegisterWindowMessageW,
  SM_CXSMICON,
};
use windows_sys::core::{GUID, HRESULT};

use super::super::text::{Com, call, out};
use super::super::{hicon, wide};
use crate::platform::badge;
use crate::tn;

const IID_TASKBAR_LIST3: u128 = 0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf;

// Vtable slots (IUnknown is 0–2): ITaskbarList's HrInit, then ITaskbarList3's SetOverlayIcon
// after ITaskbarList's 4 more, ITaskbarList2's 1 and ITaskbarList3's 9 before it.
const HR_INIT: usize = 3;
const SET_OVERLAY_ICON: usize = 18;

thread_local! {
  /// The taskbar's interface, made for the first count and kept on the main thread.
  static TASKBAR: RefCell<Option<Com>> = const { RefCell::new(None) };
  /// The count shown, for the buttons made later.
  static COUNT: Cell<Option<u32>> = const { Cell::new(None) };
}

fn taskbar() -> Option<Com> {
  TASKBAR.with_borrow_mut(|t| {
    if t.is_none() {
      super::ole();
      let iid = GUID::from_u128(IID_TASKBAR_LIST3);
      let com = out(|p| unsafe {
        CoCreateInstance(&TaskbarList, null_mut(), CLSCTX_INPROC_SERVER, &iid, p)
      })?;
      if unsafe { call!(com, HR_INIT, () -> HRESULT;) } >= 0 {
        *t = Some(com);
      }
    }

    t.clone()
  })
}

/// `TaskbarButtonCreated`, sent to a window as the taskbar makes its button.
pub(in super::super) fn button_created() -> u32 {
  thread_local!(static MSG: u32 = unsafe { RegisterWindowMessageW(wide("TaskbarButtonCreated").as_ptr()) });
  MSG.with(|m| *m)
}

/// Window `hwnd` takes `TaskbarButtonCreated` from Explorer also when the app runs elevated (as
/// administrator), where Windows drops a message from a process of a lower level unless allowed.
pub(in super::super) fn listen(hwnd: HWND) {
  unsafe { ChangeWindowMessageFilterEx(hwnd, button_created(), MSGFLT_ALLOW, null_mut()) };
}

/// `count` on the buttons of windows `hwnds` and those made later.
pub(super) fn set(count: Option<u32>, hwnds: &[HWND]) {
  COUNT.set(count);
  for &hwnd in hwnds {
    show(hwnd, count);
  }
}

/// Window `hwnd`'s button was made, or its DPI changed: it shows the count now, if any.
pub(in super::super) fn again(hwnd: HWND) {
  if let Some(n) = COUNT.get() {
    show(hwnd, Some(n));
  }
}

/// `count` on `hwnd`'s button, or none. Fails quietly for a window with no button (hidden, an
/// overlay), which gets it once it has one.
fn show(hwnd: HWND, count: Option<u32>) {
  let Some(taskbar) = taskbar() else { return };
  let (icon, text) = match count {
    Some(n) => {
      let side = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd)) };
      let icon = hicon(side, &badge::pixels(n, side as u32));
      (icon, wide(&tn!("{n} new notification", "{n} new notifications", n)))
    }
    None => (null_mut(), Vec::new()),
  };

  let text = if text.is_empty() { null() } else { text.as_ptr() };
  // The taskbar keeps a copy of the icon.
  unsafe {
    call!(taskbar, SET_OVERLAY_ICON, (HWND, HICON, *const u16) -> HRESULT; hwnd, icon, text);
    if !icon.is_null() {
      DestroyIcon(icon);
    }
  }
}
