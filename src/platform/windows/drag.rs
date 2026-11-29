// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Drags out of a window ([crate::Ui::draggable]): the one a press began, run by the shell's
//! `SHDoDragDrop` (OLE's `DoDragDrop` with the shell's drop source, which draws the drag image)
//! over a data object of the shell's (`SHCreateDataObject`) holding the files (`CF_HDROP`), the
//! text (`CF_UNICODETEXT`) and the PNG (the registered `PNG`), copy only, so Explorer copies a
//! file. The element's look, as the last frame drew it, is the image, given through
//! `IDragSourceHelper` with the press's point under the pointer.
//!
//! The drag's loop runs the thread's messages until the drop, outside the window's borrow, the
//! window's frames coming from its modal timer meanwhile; OLE takes the mouse capture as it
//! starts, which lets go of the buttons the window held ([super::Window::capture_lost]).
//!
//! The COM interfaces are called through their vtables by slot number as in [super::text] (the
//! order of `objidl.h`, `shobjidl_core.h`).

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{GlobalFree, HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
  BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP,
};
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY};
use windows_sys::Win32::UI::Shell::{
  CLSID_DragDropHelper, DROPFILES, SHCreateDataObject, SHDRAGIMAGE, SHDoDragDrop,
};
use windows_sys::core::{GUID, HRESULT};

use super::text::{Com, call, out};
use super::{modal, wide, with_window};
use crate::cpu::Pixels;
use crate::transfer::Transfer;

const IID_DATA_OBJECT: u128 = 0x0000010e_0000_0000_c000_000000000046;
const IID_DRAG_SOURCE_HELPER: u128 = 0xde5bf786_477a_11d2_839d_00c04fd918d0;

// Vtable slots (IUnknown is 0–2): IDataObject's SetData; IDragSourceHelper's.
const DATA_SET: usize = 7;
const HELPER_FROM_BITMAP: usize = 3;
/// `CLR_NONE`: no colour of the image is transparent but by its alpha.
const NO_KEY: u32 = 0xffff_ffff;

/// Runs the drag window `hwnd`'s press began ([crate::Runtime::take_drag]), if it did, until it
/// drops or is cancelled; whether one began.
pub(super) fn apply(hwnd: HWND) -> bool {
  let asked = with_window(hwnd, |w| {
    let d = w.rt.take_drag()?;
    let px = w.renderer.snapshot_rect(&w.rt.scene, w.rt.size, w.rt.scale, d.rect, d.radii);
    Some((d, px, w.scale))
  });
  let Some((d, px, k)) = asked.flatten() else { return false };
  let Some(data) = data_object(&d.item) else { return true };
  let at = POINT { x: ((d.at.x - d.rect.x) * k) as i32, y: ((d.at.y - d.rect.y) * k) as i32 };
  image(&data, &px, at);

  modal(1);
  let mut effect = 0;
  unsafe { SHDoDragDrop(hwnd, data.ptr(), null_mut(), DROPEFFECT_COPY, &mut effect) };
  modal(-1);
  true
}

/// The shell's data object holding what `t` carries; `None` when the shell gave none.
fn data_object(t: &Transfer) -> Option<Com> {
  let iid = GUID::from_u128(IID_DATA_OBJECT);
  let data = out(|p| unsafe { SHCreateDataObject(null(), 0, null(), null_mut(), &iid, p) })?;
  if !t.files.is_empty() {
    set(&data, CF_HDROP.into(), &drop_files(t));
  }

  if let Some(text) = &t.text {
    let utf16: Vec<u8> = wide(text).iter().flat_map(|c| c.to_le_bytes()).collect();
    set(&data, CF_UNICODETEXT.into(), &utf16);
  }

  if let Some(png) = &t.png {
    set(&data, unsafe { RegisterClipboardFormatW(wide("PNG").as_ptr()) }, png);
  }

  Some(data)
}

/// `CF_HDROP`'s bytes: a `DROPFILES` header, then each path in UTF-16 with its NUL, and a NUL
/// after the last.
fn drop_files(t: &Transfer) -> Vec<u8> {
  let head =
    DROPFILES { pFiles: size_of::<DROPFILES>() as u32, pt: POINT { x: 0, y: 0 }, fNC: 0, fWide: 1 };
  // SAFETY: DROPFILES is plain data of its size.
  let head: [u8; size_of::<DROPFILES>()] = unsafe { std::mem::transmute(head) };
  let paths = t.files.iter().flat_map(|p| p.as_os_str().encode_wide().chain([0]));
  let units = paths.chain([0]).flat_map(u16::to_le_bytes);
  head.into_iter().chain(units).collect()
}

/// Sets `format` of `data` to a copy of `bytes` in global memory, which the object then owns.
fn set(data: &Com, format: u32, bytes: &[u8]) {
  let mem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) };
  let p = unsafe { GlobalLock(mem) }.cast::<u8>();
  if p.is_null() {
    unsafe { GlobalFree(mem) };
    return;
  }

  unsafe {
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    GlobalUnlock(mem);
  }

  let (aspect, tymed) = (DVASPECT_CONTENT, TYMED_HGLOBAL as u32);
  let format =
    FORMATETC { cfFormat: format as u16, dwAspect: aspect, lindex: -1, tymed, ptd: null_mut() };
  let mut medium = STGMEDIUM { tymed, u: STGMEDIUM_0 { hGlobal: mem }, pUnkForRelease: null_mut() };
  let hr = unsafe {
    call!(data, DATA_SET, (*const FORMATETC, *mut STGMEDIUM, i32) -> HRESULT; &format, &mut medium, 1)
  };
  if hr < 0 {
    unsafe { GlobalFree(mem) };
  }
}

/// Gives `data` the drag image `px` (premultiplied BGRA), `at` its pixel under the pointer.
fn image(data: &Com, px: &Pixels, at: POINT) {
  let (clsid, iid) = (CLSID_DragDropHelper, GUID::from_u128(IID_DRAG_SOURCE_HELPER));
  let helper =
    out(|p| unsafe { CoCreateInstance(&clsid, null_mut(), CLSCTX_INPROC_SERVER, &iid, p) });
  let (Some(helper), Some(bmp)) = (helper, bitmap(px)) else { return };
  let size = SIZE { cx: px.w as i32, cy: px.h as i32 };
  let img =
    SHDRAGIMAGE { sizeDragImage: size, ptOffset: at, hbmpDragImage: bmp, crColorKey: NO_KEY };
  let hr = unsafe {
    call!(helper, HELPER_FROM_BITMAP, (*const SHDRAGIMAGE, *mut c_void) -> HRESULT; &img, data.ptr())
  };
  // The helper owns the bitmap once it took it.
  if hr < 0 {
    unsafe { DeleteObject(bmp) };
  }
}

/// A top-down 32-bit DIB of `px`, its colours not premultiplied: the helper multiplies them by
/// their alpha itself.
fn bitmap(px: &Pixels) -> Option<HBITMAP> {
  let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
  info.bmiHeader = BITMAPINFOHEADER {
    biSize: size_of::<BITMAPINFOHEADER>() as u32,
    biWidth: px.w as i32,
    biHeight: -(px.h as i32),
    biPlanes: 1,
    biBitCount: 32,
    biCompression: BI_RGB,
    ..unsafe { std::mem::zeroed() }
  };
  let mut bits = null_mut();
  let bmp =
    unsafe { CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
  if bmp.is_null() || bits.is_null() {
    return None;
  }

  // SAFETY: the section holds `w` × `h` pixels of 4 bytes, rows packed (32 bits are aligned).
  let dst = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), px.w * px.h * 4) };
  for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(px.data.as_chunks::<4>().0) {
    let a = s[3] as u32;
    let un = |c: u8| (c as u32 * 255).checked_div(a).map_or(0, |v| v.min(255) as u8);
    *d = [un(s[0]), un(s[1]), un(s[2]), s[3]];
  }

  Some(bmp)
}
