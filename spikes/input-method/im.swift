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
    // Only into the app that was in front when the text came.
    if let p = pending { finish(clientID() == p.target ? insert(p.text) : "error=other-client") }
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

func insert(_ text: String) -> String {
  guard let c = current, let client = c.client() else { return "error=no-client" }
  let t0 = now()
  // The length before and after, a hint only: IMK reports nothing, and a client that applies
  // the insert later (Safari) still shows the old length, so grew=0 is not a loss.
  let before = client.length()
  let sel = client.selectedRange()
  client.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
  let t1 = now()
  let replaced = sel.location == NSNotFound ? 0 : sel.length
  let grew = client.length() - before + replaced
  return "client=\(c.clientID()) insert=\(ms(t0, t1)) grew=\(grew)/\(text.utf16.count) sel=\(sel.location)+\(sel.length)"
}

// Keyboard-type flow: select self, insert once IMK activates us for the client, select the
// previous source again. Asynchronous: IMK's activation never arrives inside the port callback
// (a nested run loop there waits the whole timeout), so the result goes to the log.
struct Pending { let text: String; let target: String?; let prev: TISInputSource; let prevID: String; let t0: Double; let t1: Double; let st: OSStatus }
var pending: Pending?
var generation = 0
let warmWait = 0.03

func switchInsert(_ text: String) -> String {
  // One at a time: a second one would capture the IM itself as the layout to restore.
  if pending != nil { return "error=busy" }
  let t0 = now()
  let target = NSWorkspace.shared.frontmostApplication?.bundleIdentifier
  let prev = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
  let prevID = sourceID(prev)
  guard let me = source(srcID) else { return "error=no-self" }
  // Already selected: no new activation comes.
  if prevID == srcID || isSelected(me), current != nil { return insert(text) }
  let st = TISSelectInputSource(me)
  pending = Pending(text: text, target: target, prev: prev, prevID: prevID, t0: t0, t1: now(), st: st)
  generation += 1
  let g = generation
  // IMK often skips the activation after a quick reselect and keeps the old session alive
  // (yappy reuses such a "warm" controller too): use it if it belongs to the frontmost app.
  DispatchQueue.main.asyncAfter(deadline: .now() + warmWait) {
    guard g == generation, pending != nil, let c = current,
      c.clientID() == target else { return }
    finish("warm " + insert(text))
  }
  DispatchQueue.main.asyncAfter(deadline: .now() + 1) { if g == generation { finish("error=no-activation") } }
  return "queued select=\(ms(t0, now()))(\(st))"
}

func finish(_ r: @autoclosure () -> String) {
  guard let p = pending, let me = source(srcID) else { return }
  pending = nil
  let t2 = now()
  let res = r()
  let t3 = now()
  let st2 = isPalette ? TISDeselectInputSource(me) : TISSelectInputSource(p.prev)
  let t4 = now()
  let after = sourceID(TISCopyCurrentKeyboardInputSource().takeRetainedValue())
  log("switch \(res) select=\(ms(p.t0, p.t1))(\(p.st)) activate=\(ms(p.t1, t2)) restore=\(ms(t3, t4))(\(st2)) total=\(ms(p.t0, t4)) prev=\(p.prevID) now=\(after)")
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
