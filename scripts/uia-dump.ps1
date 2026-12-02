# Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo
<#
Dumps what UI Automation clients (Narrator, NVDA) see of an app's window in a Windows guest, the
Windows side of scripts/uia-check.py, as scripts/ax-dump.swift is macOS's.

Run on the guest's desktop (a client in SSH's session sees no windows), with the app's pid and
a file of its ops, a line each, `verb [argument]`:

  dump              the window's elements, a line each, indented by depth: control type, "name",
                    states, = value, patterns, [x,y wxh] on screen
  front             the window brought to the front (SetFocus on it), for the keys
  focused           the element with the keyboard focus
  hit Type:Name     the element at that element's centre, as a pointer finds it
  focus Type:Name   SetFocus on it
  invoke Type:Name  its Invoke pattern
  toggle Type:Name  its Toggle pattern
  select Type:Name  its SelectionItem's Select
  addsel Type:Name, removesel Type:Name   its SelectionItem's AddToSelection, RemoveFromSelection
  close Type:Name   its Window pattern's Close
  alive             whether the app still runs
  expand Type:Name, collapse Type:Name    its ExpandCollapse pattern
  scrollinto Type:Name                    its ScrollItem's ScrollIntoView
  setvalue Type:Name=Text                 its Value's SetValue (\n a line break)
  setrange Type:Name=Number               its RangeValue's SetValue
  scroll Type:Name=Percent                its Scroll's vertical SetScrollPercent
  text Type:Name    its Text pattern: the text, the selection, the words and lines a range
                    moves by, the bounding rectangles of the whole
  seltext Type:Name=Start,Length          a range of its text, by characters, selected
  showtext Type:Name=Start,Length         that range scrolled into view, its top at the top
  key Keys          SendKeys' keys to the window in front ({TAB}, +{TAB}, {ENTER}, abc)
  sleep Seconds
  events            the events seen since the last, then forgotten: the focus, structure,
                    invoke, selection, menu, window, text, live region and notification events
                    and the changes of the name, the states, the values and the scroll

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
using System.Windows.Automation.Text;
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
      object v;
      if (e.TryGetCurrentPattern(TogglePattern.Pattern, out v))
        s.Append(" " + ((TogglePattern)v).Current.ToggleState);
      if (e.TryGetCurrentPattern(ExpandCollapsePattern.Pattern, out v))
        s.Append(" " + ((ExpandCollapsePattern)v).Current.ExpandCollapseState);
      if (e.TryGetCurrentPattern(SelectionItemPattern.Pattern, out v) &&
          ((SelectionItemPattern)v).Current.IsSelected) s.Append(" selected");
      if (e.TryGetCurrentPattern(SelectionPattern.Pattern, out v) &&
          ((SelectionPattern)v).Current.CanSelectMultiple) s.Append(" multiple");
      if (e.TryGetCurrentPattern(ValuePattern.Pattern, out v))
        s.Append(" = \"" + ((ValuePattern)v).Current.Value + "\"");
      if (e.TryGetCurrentPattern(RangeValuePattern.Pattern, out v)) {
        var r_ = ((RangeValuePattern)v).Current;
        s.AppendFormat(" = {0} in {1}..{2} by {3}", r_.Value, r_.Minimum, r_.Maximum, r_.SmallChange);
      }
      if (e.TryGetCurrentPattern(ScrollPattern.Pattern, out v)) {
        var r_ = ((ScrollPattern)v).Current;
        s.AppendFormat(" scrolled {0:0.#}% of {1:0.#}%", r_.VerticalScrollPercent, r_.VerticalViewSize);
      }
      if (c.IsOffscreen) s.Append(" offscreen");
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
    var all = window.FindAll(TreeScope.Subtree, Condition.TrueCondition).Cast<AutomationElement>();
    var e = all.FirstOrDefault(x =>
      x.Current.ControlType.ProgrammaticName == "ControlType." + type && x.Current.Name == name);
    if (e == null) throw new Exception("no " + spec);
    return e;
  }

  static T Pat<T>(AutomationElement window, string spec, AutomationPattern p) {
    return (T)Find(window, spec).GetCurrentPattern(p);
  }

  /// The units a range moves by, from the start: each one's text, quoted, up to 40.
  static string Units(TextPattern t, TextUnit u) {
    var r = t.DocumentRange.Clone();
    r.MoveEndpointByRange(TextPatternRangeEndpoint.End, r, TextPatternRangeEndpoint.Start);
    var all = new StringBuilder();
    for (var i = 0; i < 40; i++) {
      r.ExpandToEnclosingUnit(u);
      all.Append(" \"" + r.GetText(-1).Replace("\n", "\\n") + "\"");
      // The last moves to the end, an empty range there.
      if (r.Move(u, 1) == 0 || r.CompareEndpoints(TextPatternRangeEndpoint.Start,
          t.DocumentRange, TextPatternRangeEndpoint.End) == 0) break;
    }
    return all.ToString();
  }

  static void Text(TextPattern t, StringBuilder o) {
    var doc = t.DocumentRange;
    o.AppendLine("text \"" + doc.GetText(-1).Replace("\n", "\\n") + "\"");
    foreach (var s in t.GetSelection()) o.AppendLine("selection \"" + s.GetText(-1) + "\"");
    o.AppendLine("words" + Units(t, TextUnit.Word));
    o.AppendLine("lines" + Units(t, TextUnit.Line));
    o.AppendLine("rects " + string.Join(" ", doc.GetBoundingRectangles().Select(r =>
      string.Format("[{0},{1} {2}x{3}]", r.X, r.Y, r.Width, r.Height))));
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
      (s, a) => Seen.Enqueue("property " + a.Property.ProgrammaticName.Split('.').Last()
        .Replace("Property", "") + " " + a.NewValue + ": " + Line((AutomationElement)s)),
      AutomationElement.NameProperty, TogglePattern.ToggleStateProperty,
      ExpandCollapsePattern.ExpandCollapseStateProperty, ValuePattern.ValueProperty,
      RangeValuePattern.ValueProperty, SelectionItemPattern.IsSelectedProperty,
      ScrollPattern.VerticalScrollPercentProperty);
    var named = new[] {
      Tuple.Create(SelectionItemPattern.ElementSelectedEvent, "selected"),
      Tuple.Create(AutomationElement.MenuOpenedEvent, "menu opened"),
      Tuple.Create(AutomationElement.MenuClosedEvent, "menu closed"),
      Tuple.Create(WindowPattern.WindowOpenedEvent, "window opened"),
      Tuple.Create(WindowPattern.WindowClosedEvent, "window closed"),
      Tuple.Create(TextPattern.TextChangedEvent, "text changed"),
      Tuple.Create(TextPattern.TextSelectionChangedEvent, "text selection changed"),
    }.ToList();
    // Newer than .NET Framework's first UIAutomationClient: by reflection, when it has them.
    foreach (var f in new[] { "LiveRegionChangedEvent", "NotificationEvent" }) {
      var ev = typeof(AutomationElement).GetField(f);
      if (ev != null) named.Add(Tuple.Create((AutomationEvent)ev.GetValue(null), f.Replace("Event", "")));
    }
    foreach (var t in named) {
      var what = t.Item2;
      Automation.AddAutomationEventHandler(t.Item1, window, TreeScope.Subtree, (s, a) => {
        var said = a.GetType().GetProperty("DisplayString");
        var text = said == null ? "" : " \"" + said.GetValue(a) + "\"";
        Seen.Enqueue(what + text + ": " + Line((AutomationElement)s));
      });
    }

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
          case "toggle": Pat<TogglePattern>(window, arg, TogglePattern.Pattern).Toggle(); break;
          case "select":
            Pat<SelectionItemPattern>(window, arg, SelectionItemPattern.Pattern).Select();
            break;
          case "addsel":
            Pat<SelectionItemPattern>(window, arg, SelectionItemPattern.Pattern).AddToSelection();
            break;
          case "removesel":
            Pat<SelectionItemPattern>(window, arg, SelectionItemPattern.Pattern).RemoveFromSelection();
            break;
          case "close": Pat<WindowPattern>(window, arg, WindowPattern.Pattern).Close(); break;
          case "alive": {
            bool up;
            try { up = !System.Diagnostics.Process.GetProcessById(pid).HasExited; }
            catch (ArgumentException) { up = false; }
            o.AppendLine(up ? "alive" : "exited");
            break;
          }
          case "expand":
            Pat<ExpandCollapsePattern>(window, arg, ExpandCollapsePattern.Pattern).Expand();
            break;
          case "collapse":
            Pat<ExpandCollapsePattern>(window, arg, ExpandCollapsePattern.Pattern).Collapse();
            break;
          case "scrollinto":
            Pat<ScrollItemPattern>(window, arg, ScrollItemPattern.Pattern).ScrollIntoView();
            break;
          case "setvalue": {
            var kv = arg.Split(new[] { '=' }, 2);
            Pat<ValuePattern>(window, kv[0], ValuePattern.Pattern).SetValue(kv[1].Replace("\\n", "\n"));
            break;
          }
          case "setrange": {
            var kv = arg.Split(new[] { '=' }, 2);
            Pat<RangeValuePattern>(window, kv[0], RangeValuePattern.Pattern).SetValue(double.Parse(kv[1]));
            break;
          }
          case "scroll": {
            var kv = arg.Split(new[] { '=' }, 2);
            Pat<ScrollPattern>(window, kv[0], ScrollPattern.Pattern)
              .SetScrollPercent(ScrollPattern.NoScroll, double.Parse(kv[1]));
            break;
          }
          case "text": Text(Pat<TextPattern>(window, arg, TextPattern.Pattern), o); break;
          case "seltext":
          case "showtext": {
            var kv = arg.Split(new[] { '=' }, 2);
            var at = kv[1].Split(',').Select(int.Parse).ToArray();
            var r = Pat<TextPattern>(window, kv[0], TextPattern.Pattern).DocumentRange.Clone();
            r.MoveEndpointByRange(TextPatternRangeEndpoint.End, r, TextPatternRangeEndpoint.Start);
            r.Move(TextUnit.Character, at[0]);
            r.MoveEndpointByUnit(TextPatternRangeEndpoint.End, TextUnit.Character, at[1]);
            if (verb == "seltext") r.Select(); else r.ScrollIntoView(true);
            o.AppendLine((verb == "seltext" ? "selected" : "shown") + " \"" + r.GetText(-1) + "\"");
            break;
          }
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
try {
  Add-Type -TypeDefinition $src -ReferencedAssemblies $refs -ErrorAction Stop
  $text = [UiaDump]::Run($Id, [IO.File]::ReadAllLines($Ops))
} catch {
  # The driver prints the file: a compile error shows there.
  $text = "uia-dump: " + ($_ | Out-String)
}
# Written whole at the end: the driver waits for the file.
[IO.File]::WriteAllText($Out, $text, [Text.Encoding]::UTF8)
