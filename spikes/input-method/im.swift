// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo
// Spike: an IMK input method that commits text sent over a CFMessagePort.
// One binary, two bundles: a keyboard-type source (switch mode) and a palette source.

import Carbon
import Cocoa
import InputMethodKit

let info = Bundle.main.infoDictionary!
let connName = info["InputMethodConnectionName"] as! String
let srcID = info["TISInputSourceID"] as! String
let portName = info["WavoPortName"] as! String
let logPath = NSHomeDirectory() + "/Library/Logs/\(srcID).log"

func now() -> Double { Double(DispatchTime.now().uptimeNanoseconds) / 1e6 }
func ms(_ a: Double, _ b: Double) -> String { String(format: "%.1f", b - a) }

func log(_ s: String) {
  let line = "\(Date().timeIntervalSince1970) \(s)\n"
  if let h = FileHandle(forWritingAtPath: logPath) {
    h.seekToEndOfFile(); h.write(line.data(using: .utf8)!); h.closeFile()
  } else {
    FileManager.default.createFile(atPath: logPath, contents: line.data(using: .utf8))
  }
}

var current: Controller?
var activations = 0

@objc(WavoController)
class Controller: IMKInputController {
  override func activateServer(_ sender: Any!) {
    current = self
    activations += 1
    log("activate \(clientID())")
  }

  override func deactivateServer(_ sender: Any!) {
    log("deactivate \(clientID())")
    if current === self { current = nil }
  }

  // Never take a key: typing stays the layout's.
  override func handle(_ event: NSEvent!, client sender: Any!) -> Bool { false }
  override func recognizedEvents(_ sender: Any!) -> Int { 0 }

  func clientID() -> String { (client()?.bundleIdentifier()) ?? "?" }
}

func source(_ id: String) -> TISInputSource? {
  let f = [kTISPropertyInputSourceID as String: id] as CFDictionary
  guard let l = TISCreateInputSourceList(f, true)?.takeRetainedValue() as? [TISInputSource] else { return nil }
  return l.first
}

func sourceID(_ s: TISInputSource) -> String {
  Unmanaged<CFString>.fromOpaque(TISGetInputSourceProperty(s, kTISPropertyInputSourceID)).takeUnretainedValue() as String
}

let isPalette = (info["InputMethodType"] as? String) == "palette"

func isSelected(_ s: TISInputSource) -> Bool {
  let v = Unmanaged<CFBoolean>.fromOpaque(TISGetInputSourceProperty(s, kTISPropertyInputSourceIsSelected)).takeUnretainedValue()
  return CFBooleanGetValue(v)
}

// Spins the run loop until `done` or the timeout; IMK's messages arrive meanwhile.
func wait(_ timeout: Double, _ done: () -> Bool) -> Bool {
  let end = now() + timeout
  while !done() {
    if now() > end { return false }
    CFRunLoopRunInMode(.defaultMode, 0.002, true)
  }
  return true
}

func insert(_ text: String) -> String {
  guard let c = current, let client = c.client() else { return "error=no-client" }
  let t0 = now()
  client.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
  return "client=\(c.clientID()) insert=\(ms(t0, now()))"
}

// Keyboard-type flow: select self, wait for the client's activation, insert, select the previous one.
func switchInsert(_ text: String) -> String {
  let t0 = now()
  let prev = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
  let prevID = sourceID(prev)
  guard let me = source(srcID) else { return "error=no-self" }
  // Already selected: no new activation comes.
  if prevID == srcID || isSelected(me), current != nil { return insert(text) }
  let before = activations
  let st = TISSelectInputSource(me)
  let t1 = now()
  let ok = wait(1000) { activations > before && current != nil }
  let t2 = now()
  let r = ok ? insert(text) : "error=no-activation"
  let t3 = now()
  // A palette sits beside the layout: deselect it instead of reselecting the layout.
  let st2 = isPalette ? TISDeselectInputSource(me) : TISSelectInputSource(prev)
  let t4 = now()
  let after = sourceID(TISCopyCurrentKeyboardInputSource().takeRetainedValue())
  return "\(r) select=\(ms(t0, t1))(\(st)) activate=\(ms(t1, t2)) restore=\(ms(t3, t4))(\(st2)) total=\(ms(t0, t4)) prev=\(prevID) now=\(after)"
}

func handleCommand(_ msg: String) -> String {
  let parts = msg.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: false)
  let cmd = String(parts[0])
  let text = parts.count > 1 ? String(parts[1]) : ""
  switch cmd {
  case "insert": return insert(text)
  case "switch": return switchInsert(text)
  case "status":
    let kb = sourceID(TISCopyCurrentKeyboardInputSource().takeRetainedValue())
    return "client=\(current?.clientID() ?? "-") activations=\(activations) keyboard=\(kb)"
  default: return "error=unknown"
  }
}

let callback: CFMessagePortCallBack = { _, _, data, _ in
  let msg = data.map { String(data: $0 as Data, encoding: .utf8) ?? "" } ?? ""
  let reply = handleCommand(msg)
  // Never the text itself: it may come from a password field.
  log("cmd \(msg.prefix { $0 != "\n" }) len=\(msg.count) -> \(reply)")
  return Unmanaged.passRetained(reply.data(using: .utf8)! as CFData)
}

let app = NSApplication.shared
let server = IMKServer(name: connName, bundleIdentifier: Bundle.main.bundleIdentifier)
guard let port = CFMessagePortCreateLocal(nil, portName as CFString, callback, nil, nil) else {
  log("port \(portName) taken"); exit(1)
}
CFRunLoopAddSource(CFRunLoopGetMain(), CFMessagePortCreateRunLoopSource(nil, port, 0), .commonModes)
log("started \(srcID) server=\(server != nil)")
withExtendedLifetime(server) { app.run() }
