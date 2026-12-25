# Paste restore

A paste of the app's own gives the user's clipboard back whole, images and every type, and says on stderr (`nimbo: paste: …`, one line) each time it gives back none or only part of it. Reported from a dictation app (nimbo 0.2.2, macOS 27.3): an image on the clipboard gone after a paste, and the pasted text sometimes left on the clipboard; nothing in its log.

## Measured

macOS 27.2 (nimbo-mac), the snapshot, offer and restore of `SystemClipboard` from a nimbo app started by launchd; first reads:

| Copied from | Types | Snapshot | Restore |
|---|---|---|---|
| ⌃⇧⌘3 screenshot | public.png 3.6 MB | 0.4 ms | whole |
| Preview, 1920×1080 PNG | png + dyn | 3 ms | whole |
| Preview, 5120×2880 PNG | png 11 MB + dyn | 6 ms | whole |
| Safari, Copy Image (5K) | tiff 44 MB, flat-rtfd 11 MB, webarchive 11 MB, html | 63 ms | whole |
| Finder, a file | file-url, utf16/utf8 text, icns | 3 ms | whole |

Local apps that write their data at the copy give it back whole and fast; none comes near `READ_WAIT` (1 s).

Ubuntu 26.04 GNOME (nimbo-gnome, Wayland, the RemoteDesktop portal's clipboard), a GTK 3 app's `set_image` of a 5120×2880 PNG, which encodes each of its 19 types at the read:

- per type: tiff 1.77 s (44 MB), bmp ×3 1.8 s each (44 MB), webp 0.42 s, png 0.40 s (9.9 MB), jpeg 0.08 s, the ico types 0.08 s and empty; 9.8 s and 220 MB for all;
- with the 500 ms per type: 4.8 s, 6 types missing (tiff, the bmps), the rest restored; png comes last in the owner's list.
- An empty clipboard whose owner the portal never told: both text types missing, `unreadable`, so the text stays.

A real paste (⌘V into a Safari text area, a 2.9 s deadline as the dictation app gives, nimbo 0.2.2 against this branch), with stand-ins for the apps that hand their data out late:

| Clipboard | 0.2.2 | This branch |
|---|---|---|
| 5K PNG promised, given 1.5 s after the read (Universal Clipboard, a remote desktop) | snapshot `None` at 1.0 s: the image gone, the text stays, nothing said | read in 1.5 s, the image back byte for byte |
| the same, given after 2.4 s | (as above) | read in 2.4 s, the image back |
| the same, given after 8 s | (as above) | `nimbo: paste: the clipboard is not given back, the text stays on it: the app that copied it gave no data within 2.6 s` |
| a screenshot, and the pasted text written back 0.3 s after it appears (a remote desktop's clipboard sync) | the restore sees another app's write and skips it: the image gone, the text stays, nothing said | the text written back is the paste's: the image back |

So both symptoms are one path each, silent: the snapshot's 1 s limit (an app that answers later), and the restore skipped when an app writes the text back.

## Checklist

- [x] Slow promise (as Universal Clipboard, a remote desktop) and an echo of the text (a remote desktop's clipboard sync) on nimbo-mac
- [x] `Snapshot::missing` names the types; each skip and partial restore logged
- [x] The read waits up to the caller's deadline, not a fixed 1 s / 500 ms
- [ ] Windows and Linux: same skip paths, same fix
- [ ] make check, make test, VM runs, pr-gate, PR
