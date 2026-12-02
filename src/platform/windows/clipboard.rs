// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The clipboard of a window ([WinClipboard]), opened for it: files (`CF_HDROP`: [drop_files],
//! with `Preferred DropEffect` a copy, as Explorer's Copy puts them), plain text
//! (`CF_UNICODETEXT`), HTML (`HTML Format`, its header of byte offsets around the fragment:
//! [cf_html], [fragment]) and an image (the registered `PNG`, as browsers, Office and Paint put
//! it, with a `CF_DIB` beside it for the apps that take only a bitmap: [dib]; a `CF_DIB` alone
//! read as a BMP file: [bmp]), every type in one write; a drag's data object holds the same
//! ([formats]).

use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::System::DataExchange::{EmptyClipboard, IsClipboardFormatAvailable};
use windows_sys::Win32::System::Ole::{CF_HDROP, DROPEFFECT_COPY};
use windows_sys::Win32::UI::Shell::DROPFILES;

use super::app::paste::{self, Open};
use super::{CF_TEXT_UTF16, image, wide};
use crate::clipboard::{Clipboard, Sealed};
use crate::transfer::Transfer;

/// `CF_DIB`: a `BITMAPINFO` and its pixels.
const CF_DIB: u32 = 8;
const HTML: &str = "HTML Format";
const PNG: &str = "PNG";
const EFFECT: &str = "Preferred DropEffect";
/// `BI_BITFIELDS`, `BI_ALPHABITFIELDS`: the masks after a `BITMAPINFOHEADER`, 3 or 4.
const BITFIELDS: [u32; 2] = [3, 6];

/// The system clipboard, opened for the window: one opened for no window has no owner once
/// emptied, and `SetClipboardData` fails then (its docs).
pub struct WinClipboard {
  /// The window's handle, as a number (it never leaves the thread).
  owner: isize,
}

impl WinClipboard {
  pub(super) fn new(owner: HWND) -> Self {
    Self { owner: owner as isize }
  }
}

impl Sealed for WinClipboard {}

impl Clipboard for WinClipboard {
  fn read(&self) -> Option<String> {
    let _open = Open::by(self.owner as HWND)?;
    let bytes = paste::bytes(CF_TEXT_UTF16)?;
    // Another process wrote it: the NUL that ends CF_UNICODETEXT is looked for only within it.
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|u| u16::from_ne_bytes(*u)).collect();
    Some(utf16_text(&units))
  }

  fn read_html(&self) -> Option<String> {
    let _open = Open::by(self.owner as HWND)?;
    fragment(&paste::bytes(paste::format(HTML))?)
  }

  fn read_image(&self) -> Option<Vec<u8>> {
    let _open = Open::by(self.owner as HWND)?;
    let png = paste::format(PNG);
    match unsafe { IsClipboardFormatAvailable(png) } != 0 {
      true => paste::bytes(png),
      false => bmp(&paste::bytes(CF_DIB)?),
    }
  }

  fn write(&mut self, item: Transfer) {
    // Made before the clipboard opens (the PNG decoded): other apps wait for it while it is open.
    let formats = formats(&item);
    let Some(_open) = Open::by(self.owner as HWND) else { return };
    unsafe { EmptyClipboard() };
    for (format, data) in formats {
      paste::set(format, &data);
    }
  }

  fn has_text(&self) -> bool {
    unsafe { IsClipboardFormatAvailable(CF_TEXT_UTF16) != 0 }
  }
}

/// The system clipboard outside a window, through the app's hidden window; `None` while no app
/// runs: a clipboard opened for no window can't be written.
pub fn clipboard() -> Option<impl Clipboard> {
  let host = super::app::host();
  (!host.is_null()).then(|| WinClipboard::new(host))
}

/// The formats of `t` with their bytes, a copy's and a drag's: the files and their copy effect,
/// the text, the HTML, the PNG and a bitmap decoded from it.
pub(super) fn formats(t: &Transfer) -> Vec<(u32, Vec<u8>)> {
  let mut out = Vec::new();
  if !t.files.is_empty() {
    out.push((CF_HDROP.into(), drop_files(t)));
    out.push((paste::format(EFFECT), DROPEFFECT_COPY.to_le_bytes().to_vec()));
  }

  if let Some(text) = &t.text {
    out.push((CF_TEXT_UTF16, paste::utf16_bytes(&wide(text))));
  }

  if let Some(html) = &t.html {
    out.push((paste::format(HTML), cf_html(html)));
  }

  if let Some(file) = &t.png {
    out.push((paste::format(PNG), file.to_vec()));
    if let Ok((w, h, px)) = image::decode(file, u32::MAX) {
      out.push((CF_DIB, dib(w, h, &px)));
    }
  }

  out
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

/// The text of UTF-16 `units` up to the first NUL, or all of them without one.
fn utf16_text(units: &[u16]) -> String {
  let n = units.iter().position(|&u| u == 0).unwrap_or(units.len());
  String::from_utf16_lossy(&units[..n])
}

/// `HTML Format`'s bytes of the fragment `html`: the header's byte offsets (ten digits each, so
/// the header's length is known first), a document around the fragment's markers, a NUL.
fn cf_html(html: &str) -> Vec<u8> {
  let head = |at: [usize; 4]| {
    format!(
      "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
      at[0], at[1], at[2], at[3]
    )
  };
  let (before, after) =
    ("<html><body>\r\n<!--StartFragment-->", "<!--EndFragment-->\r\n</body></html>");
  let start = head([0; 4]).len();
  let fragment = start + before.len();
  let end = fragment + html.len();
  let doc = head([start, end + after.len(), fragment, end]) + before + html + after;
  doc.into_bytes().into_iter().chain([0]).collect()
}

/// The fragment of `HTML Format`'s `data` (its header's `StartFragment` to `EndFragment`), else
/// its document (`StartHTML` to `EndHTML`); `None` without a header that places either. The
/// data may end in a NUL and the allocation's padding.
fn fragment(data: &[u8]) -> Option<String> {
  let data = &data[..data.iter().position(|&b| b == 0).unwrap_or(data.len())];
  let head = String::from_utf8_lossy(&data[..data.len().min(512)]);
  let offset = |key: &str| -> Option<usize> {
    let line = head.lines().take_while(|l| !l.starts_with('<')).find(|l| l.starts_with(key))?;
    line.strip_prefix(key)?.strip_prefix(':')?.trim().parse().ok()
  };
  let span = |from: &str, to: &str| {
    let (a, b) = (offset(from)?, offset(to)?);
    data.get(a..b).map(|s| String::from_utf8_lossy(s).into_owned())
  };
  span("StartFragment", "EndFragment").or_else(|| span("StartHTML", "EndHTML"))
}

/// A `CF_DIB` of `w` × `h` premultiplied RGBA `px`, rows top-down: a `BITMAPINFOHEADER` of 32-bit
/// pixels kept bottom-up (some readers mishandle top-down ones), each over white and opaque, as
/// the apps that read a bitmap ignore its alpha.
fn dib(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
  let mut out = Vec::with_capacity(40 + px.len());
  out.extend(40u32.to_le_bytes());
  out.extend((w as i32).to_le_bytes());
  out.extend((h as i32).to_le_bytes());

  // One plane, 32 bits, BI_RGB, the pixels' size, no resolution, no palette.
  out.extend(1u16.to_le_bytes());
  out.extend(32u16.to_le_bytes());
  out.extend(0u32.to_le_bytes());
  out.extend((px.len() as u32).to_le_bytes());
  out.extend([0; 16]);

  for row in px.chunks_exact(w as usize * 4).rev() {
    for &[r, g, b, a] in row.as_chunks::<4>().0 {
      let white = 255 - a;
      out.extend([b.saturating_add(white), g.saturating_add(white), r.saturating_add(white), 255]);
    }
  }

  out
}

/// The BMP file of a `CF_DIB`: the 14-byte file header, its pixels' offset after the info
/// header, the masks a `BITMAPINFOHEADER` of bit fields has after it, and the palette. `None` for
/// an OS/2 header or a cut one.
fn bmp(dib: &[u8]) -> Option<Vec<u8>> {
  let at = |i: usize, n: usize| -> Option<u32> {
    let b = dib.get(i..i + n)?;
    Some(b.iter().rev().fold(0, |v, &b| v << 8 | b as u32))
  };
  let head = at(0, 4)?;
  let (bits, compression, used) = (at(14, 2)?, at(16, 4)?, at(32, 4)?);
  if head < 40 || dib.len() < head as usize {
    return None;
  }

  let masks = match head == 40 && BITFIELDS.contains(&compression) {
    true => 4 * (3 + (compression == BITFIELDS[1]) as u32),
    false => 0,
  };

  let colors = if used == 0 && bits <= 8 { 1 << bits } else { used };
  let offset = 14 + head + masks + 4 * colors;
  let mut file = b"BM".to_vec();
  file.extend((14 + dib.len() as u32).to_le_bytes());
  file.extend([0; 4]);
  file.extend(offset.to_le_bytes());
  file.extend_from_slice(dib);
  Some(file)
}

#[cfg(test)]
mod tests {
  use std::ptr::{null, null_mut};

  use windows_sys::Win32::System::DataExchange::GetClipboardOwner;
  use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};

  use super::*;

  /// It empties the user's clipboard (every format, not only text), so it runs only when asked:
  /// `cargo test -- --ignored clipboard_round_trips` on a machine whose clipboard can go.
  #[test]
  #[ignore = "empties the system clipboard"]
  fn clipboard_round_trips() {
    // A message-only window owns it, as the app's window does: never shown.
    let class = wide("STATIC");
    let hwnd = unsafe {
      CreateWindowExW(
        0,
        class.as_ptr(),
        null(),
        0,
        0,
        0,
        0,
        0,
        HWND_MESSAGE,
        null_mut(),
        null_mut(),
        null(),
      )
    };
    assert!(!hwnd.is_null());
    let mut c = WinClipboard::new(hwnd);
    c.write("nimbo ✓ 👍".into());
    assert_eq!(c.read().as_deref(), Some("nimbo ✓ 👍"));
    assert_eq!(unsafe { GetClipboardOwner() }, hwnd, "the window owns what it wrote");

    let png = include_bytes!("../../../tests/images/quadrants.png");
    c.write(Transfer::new().html("<b>ünï</b>").text("ünï").png(&png[..]));
    assert_eq!(c.read().as_deref(), Some("ünï"));
    assert_eq!(c.read_html().as_deref(), Some("<b>ünï</b>"));
    assert_eq!(c.read_image().as_deref(), Some(&png[..]));
    let bitmap = Open::by(hwnd).and_then(|_open| paste::bytes(CF_DIB));
    assert!(bitmap.is_some_and(|b| b.len() >= 40 + 64 * 48 * 4), "a bitmap beside the PNG");
    unsafe { DestroyWindow(hwnd) };
  }

  #[test]
  fn clipboard_text_ends_within_its_memory() {
    let ab: Vec<u16> = "ab".encode_utf16().collect();
    assert_eq!(utf16_text(&ab), "ab", "no NUL: the allocation's end");
    assert_eq!(utf16_text(&[0x61, 0, 0x62]), "a");
    assert_eq!(utf16_text(&[]), "");
  }

  /// The header's offsets place the fragment and the document, in bytes of UTF-8; a read takes
  /// the fragment back, past the NUL and the padding.
  #[test]
  fn html_format_places_its_fragment() {
    let html = "<b>Grüße</b> ✓";
    let mut data = cf_html(html);
    let text = String::from_utf8_lossy(&data).into_owned();
    let number = |key: &str| -> usize {
      let at = text.find(key).unwrap() + key.len() + 1;
      text[at..at + 10].parse().unwrap()
    };
    let (start, end) = (number("StartFragment"), number("EndFragment"));
    assert_eq!(&data[start..end], html.as_bytes());
    assert!(data[number("StartHTML")..].starts_with(b"<html>"));
    assert_eq!(number("EndHTML"), data.len() - 1, "the document ends at the NUL");
    data.extend([0; 7]);
    assert_eq!(fragment(&data).as_deref(), Some(html));
  }

  /// Chromium's header, with a document whose markers sit inside it; without the fragment's
  /// offsets, the document; without any, nothing.
  #[test]
  fn html_format_reads_other_apps_headers() {
    let doc = "<html><body><!--StartFragment--><i>x</i><!--EndFragment--></body></html>";
    let head = |frag: bool| {
      let mut h = String::from("Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\n");
      if frag {
        h += "StartFragment:0000000000\r\nEndFragment:0000000000\r\n";
      }

      h
    };
    for frag in [true, false] {
      let n = head(frag).len();
      let mut h = head(frag).replacen("StartHTML:0000000000", &format!("StartHTML:{n:010}"), 1);
      h = h.replacen("EndHTML:0000000000", &format!("EndHTML:{:010}", n + doc.len()), 1);
      let (a, b) = (n + doc.find("<i>").unwrap(), n + doc.find("<!--End").unwrap());
      h = h.replacen("StartFragment:0000000000", &format!("StartFragment:{a:010}"), 1);
      h = h.replacen("EndFragment:0000000000", &format!("EndFragment:{b:010}"), 1);
      let want = if frag { "<i>x</i>" } else { doc };
      assert_eq!(fragment((h + doc).as_bytes()).as_deref(), Some(want));
    }

    assert_eq!(fragment(b"<b>no header</b>"), None);
    assert_eq!(fragment(b"Version:0.9\r\nStartFragment:900\r\nEndFragment:999\r\n"), None);
  }

  /// Bottom-up rows, over white: a transparent pixel is white, an opaque one itself.
  #[test]
  fn a_bitmap_is_bottom_up_over_white() {
    // Top row: opaque red, transparent; bottom row: half green, opaque blue.
    let px = [255, 0, 0, 255, 0, 0, 0, 0, 0, 128, 0, 128, 0, 0, 255, 255];
    let d = dib(2, 2, &px);
    assert_eq!(d.len(), 40 + 16);
    assert_eq!(&d[4..12], &[2, 0, 0, 0, 2, 0, 0, 0], "positive height: bottom-up");
    assert_eq!(&d[40..], &[127, 255, 127, 255, 255, 0, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]);
  }

  /// A DIB as a BMP file: its pixels after the header, the masks of bit fields and a palette,
  /// and WIC reads it.
  #[test]
  fn a_dib_reads_as_a_bmp_file() {
    let d = dib(2, 2, &[9; 16]);
    let file = bmp(&d).unwrap();
    assert_eq!(&file[..2], b"BM");
    assert_eq!(u32::from_le_bytes(file[2..6].try_into().unwrap()) as usize, file.len());
    assert_eq!(u32::from_le_bytes(file[10..14].try_into().unwrap()), 14 + 40);
    let (w, h, px) = image::decode(&file, u32::MAX).unwrap();
    assert_eq!((w, h, px.len()), (2, 2, 16));

    let mut fields = d.clone();
    fields[16] = 3;
    assert_eq!(u32::from_le_bytes(bmp(&fields).unwrap()[10..14].try_into().unwrap()), 14 + 40 + 12);
    let mut indexed = d;
    indexed[14] = 8;
    assert_eq!(
      u32::from_le_bytes(bmp(&indexed).unwrap()[10..14].try_into().unwrap()),
      14 + 40 + 1024
    );
    assert_eq!(bmp(&[40, 0, 0, 0]), None, "cut short");
  }
}
