# Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo
<#
Dumps what UI Automation clients (Narrator, NVDA) see of an app's window in a Windows guest, the
Windows side of scripts/uia-check.py, as scripts/ax-dump.swift is macOS's.

Run on the guest's desktop (a client in SSH's session sees no windows), with the app's pid and
a file of its ops, a line each, `verb [argument]`:

  dump              the window's elements, a line each, indented by depth: control type, "name",
                    states, patterns, [x,y wxh] on screen
  front             the window brought to the front (SetFocus on it), for the keys
  focused           the element with the keyboard focus
  hit Type:Name     the element at that element's centre, as a pointer finds it
  focus Type:Name   SetFocus on it
  invoke Type:Name  its Invoke pattern
  key Keys          SendKeys' keys to the window in front ({TAB}, +{TAB}, {ENTER}, abc)
  sleep Seconds
  events            the focus, structure, name and invoke events seen since the last, then
                    forgotten

uia-dump.ps1 -Id <pid> -Ops <file> -Out <file>
#>
param(
  [Parameter(Mandatory)][int]$Id,
  [Parameter(Mandatory)][string]$Ops,
  [Parameter(Mandatory)][string]$Out
)

$src = @"
using System;
using System.Collections.Concurrent;
using System.Linq;
using System.Text;
using System.Threading;
using System.Windows.Automation;
using System.Windows.Forms;

public static class UiaDump {
  static readonly ConcurrentQueue<string> Seen = new ConcurrentQueue<string>();

  static string Line(AutomationElement e) {
    try {
      var c = e.Current;
      var s = new StringBuilder(c.ControlType.ProgrammaticName.Replace("ControlType.", ""));
      if (c.Name != "") s.Append(" \"" + c.Name + "\"");
      if (!c.IsEnabled) s.Append(" disabled");
      if (c.HasKeyboardFocus) s.Append(" focused");
      if (c.IsPassword) s.Append(" password");
      foreach (var p in e.GetSupportedPatterns())
        s.Append(" +" + p.ProgrammaticName.Replace("PatternIdentifiers.Pattern", ""));
      var r = c.BoundingRectangle;
      if (!r.IsEmpty) s.AppendFormat(" [{0},{1} {2}x{3}]", r.X, r.Y, r.Width, r.Height);
      return s.ToString();
    } catch (ElementNotAvailableException) {
      return "(gone)";
    }
  }

  static void Walk(AutomationElement e, int depth, StringBuilder out_) {
    out_.AppendLine(new string(' ', 2 * depth) + Line(e));
    var w = TreeWalker.RawViewWalker;
    for (var k = w.GetFirstChild(e); k != null; k = w.GetNextSibling(k)) Walk(k, depth + 1, out_);
  }

  static AutomationElement Find(AutomationElement window, string spec) {
    var at = spec.IndexOf(':');
    string type = spec.Substring(0, at), name = spec.Substring(at + 1);
    var all = window.FindAll(TreeScope.Descendants, Condition.TrueCondition).Cast<AutomationElement>();
    var e = all.FirstOrDefault(x =>
      x.Current.ControlType.ProgrammaticName == "ControlType." + type && x.Current.Name == name);
    if (e == null) throw new Exception("no " + spec);
    return e;
  }

  public static string Run(int pid, string[] ops) {
    var cond = new PropertyCondition(AutomationElement.ProcessIdProperty, pid);
    AutomationElement window = null;
    for (var i = 0; i < 40 && window == null; i++) {
      window = AutomationElement.RootElement.FindFirst(TreeScope.Children, cond);
      if (window == null) Thread.Sleep(250);
    }
    if (window == null) return "uia-dump: no window of pid " + pid + "\n";

    Automation.AddAutomationFocusChangedEventHandler((s, a) => {
      var e = s as AutomationElement;
      if (e != null && e.Current.ProcessId == pid) Seen.Enqueue("focus " + Line(e));
    });
    Automation.AddStructureChangedEventHandler(window, TreeScope.Subtree, (s, a) =>
      Seen.Enqueue("structure " + a.StructureChangeType + " " + Line((AutomationElement)s)));
    Automation.AddAutomationEventHandler(InvokePattern.InvokedEvent, window, TreeScope.Subtree,
      (s, a) => Seen.Enqueue("invoked " + Line((AutomationElement)s)));
    Automation.AddAutomationPropertyChangedEventHandler(window, TreeScope.Subtree,
      (s, a) => Seen.Enqueue("name " + Line((AutomationElement)s)), AutomationElement.NameProperty);

    var o = new StringBuilder();
    foreach (var op in ops.Select(x => x.Trim()).Where(x => x != "")) {
      var sp = op.IndexOf(' ');
      string verb = sp < 0 ? op : op.Substring(0, sp), arg = sp < 0 ? "" : op.Substring(sp + 1);
      o.AppendLine("> " + op);
      try {
        switch (verb) {
          case "dump": Walk(window, 0, o); break;
          case "front": window.SetFocus(); break;
          case "focused": o.AppendLine(Line(AutomationElement.FocusedElement)); break;
          case "hit": {
            var r = Find(window, arg).Current.BoundingRectangle;
            var p = new System.Windows.Point(r.X + r.Width / 2, r.Y + r.Height / 2);
            o.AppendLine(Line(AutomationElement.FromPoint(p)));
            break;
          }
          case "focus": Find(window, arg).SetFocus(); break;
          case "invoke":
            ((InvokePattern)Find(window, arg).GetCurrentPattern(InvokePattern.Pattern)).Invoke();
            break;
          case "key": SendKeys.SendWait(arg); break;
          case "sleep": Thread.Sleep((int)(double.Parse(arg) * 1000)); break;
          case "events": {
            string e;
            while (Seen.TryDequeue(out e)) o.AppendLine(e);
            break;
          }
          default: o.AppendLine("uia-dump: no op " + verb); break;
        }
      } catch (Exception ex) {
        o.AppendLine("uia-dump: " + ex.Message);
      }
    }

    Automation.RemoveAllEventHandlers();
    return o.ToString();
  }
}
"@

$refs = "UIAutomationClient", "UIAutomationTypes", "WindowsBase", "System.Windows.Forms"
Add-Type -TypeDefinition $src -ReferencedAssemblies $refs
$text = [UiaDump]::Run($Id, [IO.File]::ReadAllLines($Ops))
# Written whole at the end: the driver waits for the file.
[IO.File]::WriteAllText($Out, $text, [Text.Encoding]::UTF8)
