// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo
// Spike: registers, enables, selects and lists input sources, and sends text to the spike IM.

import Carbon
import Foundation

func prop(_ s: TISInputSource, _ k: CFString) -> AnyObject? {
  guard let p = TISGetInputSourceProperty(s, k) else { return nil }
  return Unmanaged<AnyObject>.fromOpaque(p).takeUnretainedValue()
}

func id(_ s: TISInputSource) -> String { prop(s, kTISPropertyInputSourceID) as! String }

func sources(_ all: Bool) -> [TISInputSource] {
  TISCreateInputSourceList(nil, all)?.takeRetainedValue() as? [TISInputSource] ?? []
}

func find(_ i: String) -> TISInputSource {
  guard let s = sources(true).first(where: { id($0) == i }) else { print("no source \(i)"); exit(2) }
  return s
}

func flag(_ s: TISInputSource, _ k: CFString) -> String { (prop(s, k) as? Bool ?? false) ? "1" : "0" }

func now() -> Double { Double(DispatchTime.now().uptimeNanoseconds) / 1e6 }

let a = CommandLine.arguments
switch a.count > 1 ? a[1] : "" {
case "list":
  for s in sources(a.count > 2 && a[2] == "all") {
    let cat = (prop(s, kTISPropertyInputSourceCategory) as? String ?? "").replacingOccurrences(of: "TISCategory", with: "")
    let type = (prop(s, kTISPropertyInputSourceType) as? String ?? "").replacingOccurrences(of: "TISType", with: "")
    print("\(id(s)) cat=\(cat) type=\(type) enabled=\(flag(s, kTISPropertyInputSourceIsEnabled)) selected=\(flag(s, kTISPropertyInputSourceIsSelected)) canSelect=\(flag(s, kTISPropertyInputSourceIsSelectCapable)) canEnable=\(flag(s, kTISPropertyInputSourceIsEnableCapable))")
  }
case "current":
  print("keyboard=\(id(TISCopyCurrentKeyboardInputSource().takeRetainedValue())) layout=\(id(TISCopyCurrentKeyboardLayoutInputSource().takeRetainedValue()))")
case "register": print("register=\(TISRegisterInputSource(URL(fileURLWithPath: a[2]) as CFURL))")
case "enable": print("enable=\(TISEnableInputSource(find(a[2])))")
case "disable": print("disable=\(TISDisableInputSource(find(a[2])))")
case "select": print("select=\(TISSelectInputSource(find(a[2])))")
case "deselect": print("deselect=\(TISDeselectInputSource(find(a[2])))")
case "send":
  // send <port> <cmd> [text]; \n in text becomes a newline
  guard let port = CFMessagePortCreateRemote(nil, a[2] as CFString) else { print("error=no-port"); exit(3) }
  let text = a.count > 4 ? a[4].replacingOccurrences(of: "\\n", with: "\n") : ""
  var reply: Unmanaged<CFData>?
  let t0 = now()
  let st = CFMessagePortSendRequest(port, 0, "\(a[3])\n\(text)".data(using: .utf8)! as CFData, 2, 5, CFRunLoopMode.defaultMode.rawValue, &reply)
  let t1 = now()
  let r = reply.map { String(data: $0.takeRetainedValue() as Data, encoding: .utf8)! } ?? "-"
  print("status=\(st) roundtrip=\(String(format: "%.1f", t1 - t0)) \(r)")
default:
  print("usage: ctl list [all] | current | register <path> | enable|disable|select|deselect <id> | send <port> <cmd> [text]")
}
