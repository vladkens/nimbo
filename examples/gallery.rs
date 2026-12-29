// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A catalog of nimbo's building blocks, each beside its SwiftUI counterpart: a sidebar of every
//! block by group (layout, text, controls, form, list, containers, presentation, modifiers) and a
//! page for the one chosen, with the SwiftUI line, the nimbo line and the block live in its
//! variants (enabled and disabled, small and large where it has sizes), in the system's light or
//! dark; in a window, the menu bar the menu bar block counts and the system's sleep, lock, network
//! and displays, which their blocks list. The same table makes `docs/api.md` and its pictures
//! (`make api-shots`), each shot staged as a person would ([stage]). After the table, a Canvas
//! page draws into the frame (shapes, text in fonts and scripts) and shows the raw pointer and
//! keys.
//!
//! `cargo run --release --example gallery [-- <block>] [--shot <file.png>]`: with a block's slug
//! the window is that block's variants alone, as high as they are; `--page <block>` opens the
//! gallery on its page, `canvas` on the Canvas page; `pace` is the pacing scene `make pace`
//! measures; `--api` prints `docs/api.md`, `--list` the slugs.
//!
//! The table is in [blocks], the blocks built live in a module per group in [pages], the Canvas
//! page and the pacing scene in [canvas].

// A Windows app, not a console one: no terminal opens with its window.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod blocks {
  //! The gallery's table: every building block by group, with SwiftUI's line and nimbo's call;
  //! the sidebar, the pages and `docs/api.md` are made from it, with the block's whole code cut
  //! from its own ([super::code]).

  /// A building block: its group, name, SwiftUI's line and nimbo's call, taken from its code with
  /// `…` for what it leaves out.
  pub struct Block {
    pub group: &'static str,
    pub name: &'static str,
    pub swiftui: &'static str,
    pub call: &'static str,
  }

  impl Block {
    /// Its name in lowercase with dashes: its picture's file name and its argument.
    pub fn slug(&self) -> String {
      let s: String =
        self.name.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
      s.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
    }
  }

  const fn b(
    group: &'static str,
    name: &'static str,
    swiftui: &'static str,
    call: &'static str,
  ) -> Block {
    Block { group, name, swiftui, call }
  }

  pub const GROUPS: [&str; 9] = [
    "Layout",
    "Text",
    "Controls",
    "Form",
    "List",
    "Charts",
    "Containers",
    "Presentation",
    "Modifiers",
  ];

  #[rustfmt::skip]
pub const BLOCKS: &[Block] = &[
  b("Layout", "Row", "HStack(alignment: .top, spacing: 8) { … }", "ui.row(Style::new().gap(8.0).align(Align::Start, Align::Start), |ui| { … })"),
  b("Layout", "Column", "VStack(alignment: .leading, spacing: 6) { … }", "ui.col(Style::new().gap(6.0).align(Align::Start, Align::Start), |ui| { … })"),
  b("Layout", "Grid", "Grid(horizontalSpacing: 6, verticalSpacing: 6) { GridRow { … } }; .gridCellColumns(2)", "ui.grid(3, Style::new().w(px(132.0)).gap(6.0), |ui| {\n  ui.span(2).row(key, |ui| …);\n})"),
  b("Layout", "Spacer", "HStack { Text(\"Notes\"); Spacer(); Button(\"Share\") { … } }", "ui.text(\"Notes\", t.label());\nui.spacer();\nui.button(\"Share\");"),
  b("Layout", "Divider", "HStack { Text(\"Cut\"); Divider(); Text(\"Copy\") }; VStack { …; Divider(); … }", "ui.row(…, |ui| { … ui.divider(); … })\nui.col(…, |ui| { … ui.divider(); … })"),
  b("Layout", "Scroll view", "ScrollView(.vertical) { … }", "ui.scroll_area(Style::new().scroll(Axes::VERTICAL), |ui| { … })"),
  b("Layout", "Scroll anchor", "ScrollView { LazyVStack { … } }.defaultScrollAnchor(.bottom)", "ui.default_scroll_anchor(UnitPoint::BOTTOM).scroll_area(area, |ui| { … })"),
  b("Layout", "Scroll to", "ScrollViewReader { proxy in Button(\"Top\") { proxy.scrollTo(42, anchor: .top) }; ScrollView { … } }", "if ui.button(\"Top\").clicked {\n  ui.reveal_item(rows, 41, Some(UnitPoint::TOP));\n}"),
  b("Layout", "Content margins", "ScrollView { … }.contentMargins(.top, 28).contentMargins(.bottom, 8)", "ui.content_margins([28.0, 0.0, 8.0, 0.0], ContentMarginPlacement::Automatic)\n  .scroll_area(area, |ui| { … })"),
  b("Layout", "Overlay", ".overlay(alignment: .topTrailing) { … }", "ui.float(Float::parent().attach(at).anchor(at).offset(-4.0, 4.0)).el(dot)"),
  b("Layout", "Box", "Text(\"Inbox\").padding(.horizontal, 12).frame(width: 180, height: 32, alignment: .leading).background(.quaternary, in: .rect(cornerRadius: 8)).overlay { RoundedRectangle(cornerRadius: 8).stroke(.separator) }", "let s = Style::new().w(px(180.0)).h(px(32.0)).pad_xy(12.0, 0.0).align(Align::Start, Align::Center);\nui.row(s.radius(8.0).border(1.0, t.line()).bg(t.raised()), |ui| ui.text(\"Inbox\", t.label()))"),
  b("Text", "Text", "Text(\"Title\").font(.headline).foregroundStyle(.secondary)", "ui.text(\"Title\", TextStyle::new(t.bold(), t.text()))"),
  b("Text", "Localized text", "Text(\"Keep the history\"); String(localized: \"\\(name) is not on disk\")", "ui.text(t!(\"Keep the history\"), …)\nui.text(t!(\"{name} is not on disk\", name), …)"),
  b("Text", "Time and relative date", "Text(now, format: .dateTime.hour().minute()); Text(then, format: .relative(presentation: .named))", "f.format_time(at, TimeStyle::Shortened)\nthen.relative(now, RelativePresentation::Named)"),
  b("Text", "Line limit", "Text(path).lineLimit(1).truncationMode(.middle)", "ui.text(path, t.body().truncation(TruncationMode::Middle))"),
  b("Text", "Underline", "Text(\"WER\").underline(pattern: .dot)", "ui.text(n, t.label().underline(LinePattern::Dot))"),
  b("Text", "Monospaced digits", "Text(amount).font(.body.monospacedDigit())", "ui.text(amount, t.label().font(t.font().monospaced_digit()))"),
  b("Text", "Styled text", "Text(\"fn \").foregroundStyle(.pink).bold() + Text(\"main\").italic(); Text(attributedString).textSelection(.enabled)", "prose.push(\"in bold\", a.weight(Weight::Bold)).push(\"italic\", a.italic());\nui.text(&prose, t.body())"),
  b("Text", "Selectable text", "Text(log).textSelection(.enabled); Text(\"Read the [docs](https://…)\")", "ui.selectable_text(\"Select this text and copy it.\", t.body())\nlinked.push_link(\"docs\", url, a.color(t.link()).underline(LinePattern::Solid))"),
  b("Text", "Selection area", "NSTextView(isEditable: false, textContainerInset: …), a press anywhere in it selecting", "ui.selection_area(area.border(1.0, t.line()), |ui| ui.selectable_text(\"Drag from anywhere in the box.\", t.body()))"),
  b("Text", "Link", "Link(\"Learn more\", destination: url)", "ui.link(\"Learn more…\")"),
  b("Text", "Image", "Image(systemName: \"gear\")", "ui.icon(icon.stroke(1.6), 20.0, t.text())"),
  b("Text", "Label content", "Label { Text(title) } icon: { Image(systemName: \"folder\") }; configuration.label in a style", "let labels: [Content; 3] = [Icon::FOLDER.into(), \"Data folder\".into(), Icon::INFO.into()];\nlabel.build(ui, t.label())"),
  b("Text", "Photo", "Image(nsImage: NSImage(data: file)!).resizable().aspectRatio(contentMode: .fill).frame(width: 80, height: 80).clipped()", "ui.aspect_ratio(ContentMode::Fill).image(photo, square)"),
  b("Controls", "Button", "Button(\"Save\") { … }.buttonStyle(.borderedProminent)", "ui.button_style(&BorderedProminentButtonStyle).button(\"Prominent\")"),
  b("Controls", "Button role", "Button(\"Delete\", role: .destructive) { … }", "Button::new(\"Delete\").role(ButtonRole::Destructive).show(ui)"),
  b("Controls", "Icon button", "Button { Image(systemName: \"trash\") }.buttonStyle(.borderless)", "ui.icon_button(Icon::TRASH)"),
  b("Controls", "Labeled icon", "Image(\"fetch\", label: Text(\"Fetch\"))", "const FETCH: Icon = Icon::new(\"M5 12a7 7 0 0 1 12.2-4.7…\").label(t!(\"Fetch\"));\nui.icon_button(FETCH)"),
  b("Controls", "Button style", "HStack { Button(\"Cut\") { … }; Button(\"Copy\") { … } }.buttonStyle(.borderless)", "ui.button_style(&BorderlessButtonStyle).row(row, |ui| { … })"),
  b("Controls", "Custom button style", "struct Pill: ButtonStyle { func makeBody(configuration: Configuration) -> some View { configuration.label.padding(…).background(…) } }", "impl ButtonStyle for Pill {\n  fn make_body(&self, ui: &mut Ui, mut c: ButtonConfiguration) { … }\n}"),
  b("Controls", "Switch", "Toggle(\"Live\", isOn: $live)", "ui.toggle(&mut self.live, \"Live\")"),
  b("Controls", "Check box", "Toggle(\"Wrap\", isOn: $wrap).toggleStyle(.checkbox)", "ui.toggle_style(&CheckboxToggleStyle).toggle(&mut self.wrap, \"Wrap\")"),
  b("Controls", "Mixed check box", "Toggle(sources: $rows, isOn: \\.isOn) { Text(\"All\") }.toggleStyle(.checkbox)", "ui.toggle_sources(self.boxes.iter_mut(), \"All\")"),
  b("Controls", "Button toggle", "Toggle(\"Bold\", isOn: $bold).toggleStyle(.button)", "ui.toggle_style(&ButtonToggleStyle).toggle(&mut self.bold, \"Bold\")"),
  b("Controls", "Toggle style", "VStack { Toggle(\"Wrap\", …); Toggle(\"Numbers\", …) }.toggleStyle(.checkbox)", "ui.toggle_style(&CheckboxToggleStyle).col(Style::new().gap(6.0), |ui| { … })"),
  b("Controls", "Custom toggle style", "struct Dot: ToggleStyle { func makeBody(configuration: Configuration) -> some View { HStack { Circle()…; configuration.label } } }", "impl ToggleStyle for Dot {\n  fn make_body(&self, ui: &mut Ui, mut c: ToggleConfiguration) { … }\n}"),
  b("Controls", "Slider", "Slider(value: $zoom, in: 0...200)", "ui.slider(&mut self.zoom, 0.0..=200.0)"),
  b("Controls", "Slider steps", "Slider(value: $level, in: 10...90, step: 10) { … } tick: { v in SliderTick(v) { … } }", "Slider::new(&mut self.level, 10.0..=90.0).step(10.0).show(ui)"),
  b("Controls", "Slider style", "Slider(value: $zoom, in: 0...200) (SwiftUI has no slider style)", "ui.slider_style(&PlainSliderStyle).col(Style::new().w(grow()), |ui| { … })"),
  b("Controls", "Custom slider style", "struct Meter: ProgressViewStyle { … } (SwiftUI has no slider style)", "impl SliderStyle for Meter {\n  fn make_body(&self, ui: &mut Ui, c: SliderConfiguration) { … }\n}"),
  b("Controls", "Picker", "Picker(\"Size\", selection: $size) { …; Divider(); … }", "Picker::new(&mut self.size).options(&SIZES).show(ui)"),
  b("Controls", "Segmented picker", "Picker(…) { … }.pickerStyle(.segmented)", "ui.picker_style(&SegmentedPickerStyle).picker(&mut self.view, &views)"),
  b("Controls", "Radio group", "Picker(…) { … }.pickerStyle(.radioGroup); .horizontalRadioGroupLayout()", "ui.picker_style(&RadioGroupPickerStyle).picker(&mut self.size, &SIZES)\nui.picker_style(&RadioGroupPickerStyle).horizontal_radio_group_layout().picker(…)"),
  b("Controls", "Picker style", "VStack { Picker(…) { … } }.pickerStyle(.inline); Picker(…) { … }", "ui.picker_style(&InlinePickerStyle).row(row, |ui| { … })"),
  b("Controls", "Custom picker style", "struct Chips: PickerStyle (SwiftUI's is closed: its styles are the system's)", "impl PickerStyle for Chips {\n  fn make_body(&self, ui: &mut Ui, mut c: PickerConfiguration) { … }\n}"),
  b("Controls", "Text field", "TextField(\"Name\", text: $name)", "ui.text_field(&mut self.name, \"Name\")"),
  b("Controls", "Multi-line field", "TextField(\"Notes\", text: $notes, axis: .vertical)", "TextField::new(&mut self.notes, \"Notes\").axis(Axis::Vertical).show(ui)"),
  b("Controls", "Spell checking", "TextEditor(text: $draft) (checks by default; SwiftUI has no spell checking modifier)", "ui.spell_checking(true).text_field(&mut self.subject, \"Subject\")"),
  b("Controls", "Invalid field", "TextField(\"Port\", text: $port) (SwiftUI has no invalid state; an app draws its own)", "let error = port_error(&self.listen);\nui.invalid(error).text_field(&mut self.listen, \"Port\")"),
  b("Controls", "Secure field", "SecureField(\"Password\", text: $key)", "ui.secure_field(&mut self.key, \"Password\")"),
  b("Controls", "Keychain", "SecItemAdd(query, nil); SecItemCopyMatching(query, &item); SecItemDelete(query) (Security; SwiftUI has none)", "keychain::set(\"com.example.gallery\", \"ann\", &self.key)\nkeychain::get(\"com.example.gallery\", \"ann\")\nkeychain::delete(\"com.example.gallery\", \"ann\")"),
  b("Controls", "Search field", ".searchable(text: $query)", "ui.search_field(&mut self.query, \"Search\")"),
  b("Controls", "Token field", ".searchable(text: $typed, tokens: $to) { Text($0.name) }; NSTokenField with its delegate's displayStringForRepresentedObject, representedObjectForEditingString", "let rows = people(&self.typing, &self.to);\nTokenField::new(&mut self.to, &mut self.typing, \"To\", |a: &String| name_of(a))\n  .tokenize(address).suggestions(&rows).show(ui)"),
  b("Controls", "Text input suggestions", "TextField(\"City\", text: $city).textInputSuggestions { ForEach(cities) { Text($0.name).textInputCompletion($0.name) } }", "let rows = cities(&self.place);\nTextField::new(&mut self.place, \"City\").suggestions(&rows).show(ui)"),
  b("Controls", "Field accessories", "TextField(…).overlay(alignment: .trailing) { Text(\"USD\") } (SwiftUI has no accessory slot)", "TextField::new(&mut self.amount, \"Amount\").leading(\"$\").trailing(\"USD\").show(ui)"),
  b("Controls", "Date picker", "DatePicker(\"Start\", selection: $start, in: ...end, displayedComponents: .date)", "DatePicker::new(&mut self.start).range(..=end).show(ui)"),
  b("Controls", "Date picker style", "DatePicker(…).datePickerStyle(.field)", "ui.date_picker_style(&FieldDatePickerStyle).date_picker(&mut self.start)"),
  b("Controls", "Graphical date picker", "DatePicker(\"Start\", selection: $start, in: ...end, displayedComponents: .date).datePickerStyle(.graphical)", "let picker = DatePicker::new(&mut self.start).range(..=end);\npicker.show(ui.date_picker_style(&GraphicalDatePickerStyle))"),
  b("Controls", "Character palette", "NSApp.orderFrontCharacterPalette(nil), Edit ▸ Emoji & Symbols (AppKit; SwiftUI has none)", "ui.character_palette()"),
  b("Controls", "Text field style", "VStack { TextField(\"Name\", text: $name); TextField(\"City\", text: $city) }.textFieldStyle(.plain)", "ui.text_field_style(&PlainTextFieldStyle).col(col, |ui| { … })"),
  b("Controls", "Custom text field style", "struct Underline: TextFieldStyle { func _body(configuration: TextField<_Label>) -> some View { configuration.padding(…).overlay(alignment: .bottom) { … } } }", "impl TextFieldStyle for Underline {\n  fn make_body(&self, ui: &mut Ui, mut c: TextFieldConfiguration) { … c.is_invalid() … f.get_invalid() … }\n} // ui.text_field_style(&Underline).search_field(…) too"),
  b("Controls", "Progress", "ProgressView(value: 0.42)", "ui.progress(Some(0.42))"),
  b("Controls", "Activity", "ProcessInfo.processInfo.beginActivity(options: .idleDisplaySleepDisabled, reason: \"Playing a video\") (Foundation; SwiftUI has none)", "let display = ActivityOptions::IDLE_DISPLAY_SLEEP_DISABLED;\nself.awake = self.playing.then(|| activity::begin(display, \"Playing a video\"))"),
  b("Controls", "Spinner", "ProgressView()", "ui.spinner()"),
  b("Controls", "Badge", ".badge(\"New\")", "ui.badge(\"New\", Tone::Accent)"),
  b("Controls", "Hotkey recorder", "KeyboardShortcut (SwiftUI has no recorder)", "ui.hotkey_recorder(&mut self.hotkey)"),
  b("Controls", "Control behavior", "Button(action:) { … }.buttonStyle(MyStyle()), a look of the app's own", "let b = ui.button_behavior(id);\nui.control(&b).canvas(s, move |f, r| { … })"),
  b("Controls", "Help marks", "Image(systemName: \"info.circle\").help(tip); HelpLink { … }", "ui.help(…).info_button()\nui.help(…).help_button()"),
  b("Form", "Section", "Section { … } header: { … } footer: { … }", "let section = Section::new(head).footer(\"Kept until you clear it.\");\nui.form_section(&fs, section, |ui| { … })"),
  b("Form", "Group box", "HStack { GroupBox(\"Screen time\") { Text(\"7h 42m\") }; GroupBox(\"Most used\") { … } }", "ui.group_box(&fs, \"Screen time\", |ui| { … });\nui.group_box(&fs, \"Most used\", |ui| { … })"),
  b("Form", "Form row", "LabeledContent { Toggle(isOn: $on) {} } label: { Text(title); Text(subtitle) }", "FormRow::new(\"Open at login\").caption(\"Starts with your Mac, in the menu bar.\")\nui.form_row(&fs, row, |ui| ui.toggle(&mut self.on, ()))"),
  b("Form", "Composed label", "label: { Text(name); Text(\"New\").badge(…) }", "let label = |ui: &mut Ui, s: TextStyle| {\n  ui.text(\"gigaam-v3\", s.line_limit(1)); … ui.badge(\"Recommended\", Tone::Accent);\n};"),
  b("Form", "Row tile", "Label { Text(title) } icon: { Image(systemName: \"folder\") }", "let row = FormRow::new(\"Data folder\").caption(\"~/Library/Application Support\");\nui.form_row(&fs, row.tile(Icon::FOLDER), |ui| ui.button(\"Show\"))"),
  b("Form", "Invalid row", "LabeledContent(\"Port\") { TextField(…) }; Text(error).foregroundStyle(.red) under it (System Settings' message; SwiftUI has no invalid state)", "let error = port_error(&self.listen);\nui.invalid(error).form_row(&fs, FormRow::new(\"Port\"), |ui| ui.text_field(&mut self.listen, \"\"))"),
  b("Form", "Row footer", "Section { VStack { Toggle(…); Slider(…) } }", "let footer = |ui: &mut Ui, _: TextStyle| { … };\nlet row = FormRow::new(&name).caption(\"Only on battery.\").footer(footer);\nui.form_row(&fs, row, |ui| ui.toggle(&mut self.on, ()))"),
  b("Form", "Disclosure", "DisclosureGroup(\"Other models\") { … }", "let row = FormRow::new(\"Other models\").caption(\"2 more\");\nui.form_disclosure(&fs, row, |ui| { … })"),
  b("Form", "Toolbar tabs", "TabView(selection: $page) { General().tabItem { Label(\"General\", systemImage: \"gear\") }.tag(Page.general) } in a Settings scene", "let tabs = [Tag::new(0, \"General\").icon(Icon::GEAR), …];\nui.toolbar_tabs(&fs, &mut self.tab, &tabs)"),
  b("Form", "Footer", "HelpLink { … } at a pane's end", "ui.help(\"Help on these settings\").form_footer(&fs, |ui| _ = ui.button(\"Reset All…\"))"),
  b("Form", "About", "Bundle.main.infoDictionary?[\"CFBundleShortVersionString\"]; NSApp.orderFrontStandardAboutPanel(options: [.credits: credits]); ProcessInfo.processInfo.operatingSystemVersionString; URL.documentsDirectory", "AppInfo::new(\"com.example.gallery\", \"Gallery\").version(env!(\"CARGO_PKG_VERSION\")).credits(&CREDITS)\nos::pretty_name(); os::version()\npaths::documents(); paths::logs_dir(id); paths::temp_dir()"),
  b("List", "List", "List(items, selection: $sel) { … }", "let list = List::new(40, 22.0).multi().selection(&mut self.rows);\nlist.show(ui, |ui, row| …)"),
  b("List", "List selection", "List(crew, selection: $picked) { Text($0.name) }.onChange(of: picked) { name = … }", "let list = List::new(CREW.len(), 22.0).key(&key).selection(&mut self.crew);\nif list.show(ui, |ui, row| …).changed { self.crew_name = …self.crew.selected()… }"),
  b("List", "List sections", "Section(header:) in a List; .listStyle(…)", "let list = List::new(6, 30.0).sections(&[0, 3], 24.0, &head);\nlist.show(ui.list_style(&InsetGroupedListStyle), |ui, row| { … })"),
  b("List", "List style", "List(items, selection: $sel) { … }.listStyle(.plain)", "let plain = List::new(40, 22.0).style(frame).selection(plain_rows);\nplain.show(ui.list_style(&PlainListStyle), |ui, row| { … })"),
  b("List", "Custom list style", "struct Stripes: ListStyle (SwiftUI's has no public makeBody)", "impl ListStyle for Stripes {\n  fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: ListConfiguration<'_, 'a>) { … }\n}"),
  b("List", "List behavior", "List(rows, selection: $sel) { … }.listRowBackground(…)", "let b = ui.list_behavior(id, ListRows::new(40, 22.0), &mut self.own_rows, &key);\nui.list_rows(&b, |ui, i, k| { … })"),
  b("Charts", "Bar chart", "Chart(hours) { BarMark(x: .value(\"Hour\", $0.hour), y: .value(\"Minutes\", $0.minutes)).annotation(position: .top) { … } }.chartXSelection(value: $hour)", "ui.chart(style, |c| { let at = c.x_selection(&mut self.hour); … })\nc.bar_mark(x..x + 1.0, m).opacity(0.45)\nc.bar_mark(…).annotation(AnnotationPosition::Top, …)"),
  b("Charts", "Line chart", "Chart(readings) { LineMark(x: .value(\"Hour\", $0.hour), y: .value(\"°C\", $0.celsius), series: …); RuleMark(x: selected).annotation(position: .bottom) { … } }.chartYAxis { AxisMarks(position: .leading) }", "c.x_scale(0.0..24.0).y_axis(AxisMarks::automatic().position(AxisMarkPosition::Leading));\nc.line_mark(x, y).series(part);\nc.rule_mark_x(x).annotation(AnnotationPosition::Bottom, …)"),
  b("Containers", "Tabs", "TabView { … }", "Tabs::new(&mut self.tab, &[\"General\", \"Advanced\"]).show(ui, |ui, i| { … })"),
  b("Containers", "Split", "HSplitView { … }", "Split::new(Axis::Horizontal).ratio(&mut self.side).show(ui, |ui, pane| { … })"),
  b("Containers", "Navigation split", "NavigationSplitView { Sidebar().navigationSplitViewColumnWidth(min: 80, ideal: 104, max: 180) } detail: { … }", "let split = Split::navigation().ratio(&mut self.side).min(80.0, 80.0);\nsplit.max(180.0, f32::INFINITY).show(ui, |ui, pane| { … })"),
  b("Containers", "Navigation stack", "NavigationStack(path: $path) { List { NavigationLink(name, value: i) }.navigationDestination(for: Int.self) { … } }", "ui.navigation_stack(&self.path.clone(), |ui| match self.path.last().copied() { … })\nif ui.navigation_bar(title, |ui| …).clicked { self.path.pop(); }"),
  b("Containers", "Custom split style", "struct Groove: SplitStyle (SwiftUI's split views have no style; AppKit's NSSplitView.dividerStyle)", "impl SplitStyle for Groove {\n  fn make_body(&self, ui: &mut Ui, c: SplitConfiguration) { … }\n}"),
  b("Containers", "Toolbar", "Detail().toolbar { ToolbarItem(placement: .principal) { … }; ToolbarItem(placement: .primaryAction) { … } } in a NavigationSplitView", "ui.toolbar(|ui| …)\nui.toolbar_item(ToolbarItemPlacement::Principal, |ui| ui.label(\"Notes\"))\nui.toolbar_item(ToolbarItemPlacement::PrimaryAction, |ui| { … })"),
  b("Containers", "Navigation title", "Detail().navigationTitle(\"Activity\").toolbarTitleDisplayMode(.inlineLarge)", "ui.toolbar_title_display_mode(ToolbarTitleDisplayMode::InlineLarge)\n  .navigation_title(\"Activity\")"),
  b("Containers", "Unified toolbar", ".windowToolbarStyle(.unified)", "ui.window_toolbar_style(WindowToolbarStyle::Unified)"),
  b("Containers", "Disclosure group", "DisclosureGroup(\"Remotes\", isExpanded: $open) { … }", "DisclosureGroup::new(\"Remotes\").expanded(&mut self.remotes).show(ui, |ui| { … })"),
  b("Containers", "Custom disclosure style", "struct Caps: DisclosureGroupStyle { func makeBody(configuration: Configuration) -> some View { … } }", "impl DisclosureGroupStyle for Caps {\n  fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: DisclosureGroupConfiguration<'_, 'a>) { … }\n}"),
  b("Containers", "Menu", "Menu(\"Actions\") { Button(…) }", "ui.menu(\"Actions\", |ui| {\n  ui.menu_item(\"Copy\");\n})"),
  b("Containers", "Icon menu", "Menu { Button(…) } label: { Image(systemName: \"gearshape\") }", "ui.menu(Icon::GEAR, |ui| {\n  ui.menu_item(\"Copy\");\n})"),
  b("Containers", "Menu indicator", "HStack { Menu(\"Actions\") { … }; Menu { … } label: { Image(systemName: \"ellipsis.circle\") } }.menuIndicator(.hidden)", "ui.menu_indicator(Visibility::Hidden).row(Style::new().gap(10.0), |ui| {\n  ui.menu(\"Actions\", …); ui.menu(Icon::MORE, …);\n})"),
  b("Containers", "Custom menu style", "struct Flat: MenuStyle { func makeBody(configuration: Configuration) -> some View { Menu(configuration) } } (SwiftUI's styles the button; the menu is the system's)", "impl MenuStyle for Flat { fn make_item(&self, ui: &mut Ui, c: MenuItemConfiguration) { … } }\nui.menu_style(&Flat).menu(\"Actions\", |ui| { … })"),
  b("Containers", "Lazy column", "ScrollView { LazyVStack { ForEach(0..<1000) { i in … } } }", "ui.lazy_col(Style::new(), 1000, |i| i, row)"),
  b("Containers", "Scroll behavior", "ScrollView { … }.scrollIndicators(.hidden).onScrollGeometryChange(…) { … }", "let b = ui.scroll_behavior(id, Axes::VERTICAL);\nui.with_id(b.thumb(Axis::Vertical)).float(at).el(thumb)"),
  b("Containers", "Scroll indicators", "NSScroller.knobStyle = .light (AppKit; SwiftUI has none)", "let red = ScrollerKnob::DARK.color(alpha(t.danger(), 0.6));\nui.set_environment(Some(red))"),
  b("Containers", "Stack queries", "Divider() follows its stack's axis (SwiftUI has no API for it)", "let (axis, n) = (ui.parent_axis(), ui.child_count());"),
  b("Presentation", "Alert", ".alert(\"Save the changes?\", isPresented: $closing) { Button(\"Save\") { … }; Button(\"Don't Save\", role: .destructive) { … }; Button(\"Cancel\", role: .cancel) {} } message: { … }.dialogSuppressionToggle(isSuppressed: $suppressed)", "let alert = Alert::new(\"Save the changes?\").button(\"Save\", ButtonRole::Confirm, Close::Save)…;\nalert.suppression_toggle(\"Don't ask again\").show(ui, &mut self.closing)\nmain.alert(alert, move |main, a| …)"),
  b("Presentation", "Dialog", ".alert(\"Delete?\", isPresented: $ask) { Button(\"Delete\", role: .destructive) }, drawn in the window", "Dialog::new(\"Delete the file?\").button(\"Delete\", ButtonRole::Destructive).show(ui, &mut self.ask)"),
  b("Presentation", "Dialog field", ".alert(\"Rename\", isPresented: $renaming) { TextField(\"Name\", text: $name); Button(\"Rename\") { … }.disabled(name.isEmpty) }, drawn in the window", "let d = Dialog::new(\"Rename the document\").text_field(&mut self.rename, \"Name\");\nlet d = d.button(\"Rename\", ButtonRole::Confirm).disabled(off);\nd.show(ui.invalid(error), &mut self.renaming)"),
  b("Presentation", "File importer", ".fileImporter(isPresented: $pick, allowedContentTypes: [.folder], allowsMultipleSelection: true) { result in … }", "ui.file_dialog(FileDialog::folder(\"Add Folders\").multiple(true))"),
  b("Presentation", "Popover", ".popover(isPresented: $naming) { TextField(\"Name\", text: $name) }", "let r = ui.button(\"Untitled\");\nui.popover(r.id, &mut self.naming, |ui| { ui.text_field(&mut self.new_name, \"Name\"); })"),
  b("Presentation", "Context menu", ".contextMenu { Button(\"Copy\", systemImage: \"doc.on.doc\") { … } }", "let copy = Item::button(Action::Copy, \"Copy\").icon(Icon::COPY);\nui.context_menu(r.id, || Menu::new(vec![copy, …]))"),
  b("Presentation", "Menu bar", ".commands { CommandMenu(\"Track\") { Button(\"Play\", systemImage: \"play.fill\") { … } }; CommandGroup(replacing: .newItem) { … } }; Settings { … }", "main.set_commands(&Gallery::menu_bar(), …)"),
  b("Presentation", "App attention", "let r = NSApp.requestUserAttention(.criticalRequest); NSApp.cancelUserAttentionRequest(r) (AppKit; SwiftUI has none)", "let r = main.request_attention(UserAttentionType::Critical);\nmain.cancel_attention_request(r?)"),
  b("Presentation", "App icon badge", "NSApp.dockTile.badgeLabel = \"3\" (AppKit; SwiftUI's .badge(3) is a tab's)", "main.set_badge(Some(self.unread))"),
  b("Presentation", "App icon", "NSApp.applicationIconImage = NSImage(data: file) (AppKit; iOS's UIApplication.shared.setAlternateIconName(\"Dawn\"); SwiftUI has none)", "let icon = (self.app_icon > 0).then_some(APP_ICONS[self.app_icon].1);\nself.on_main(move |main| main.set_icon(icon));"),
  b("Presentation", "Notification", "let c = UNMutableNotificationContent(); c.title = \"Export finished\"; c.body = \"…\"; UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: \"export\", content: c, trigger: nil)) (UserNotifications; SwiftUI has none)", "let n = Notification::new(\"Export finished\").body(\"…\").id(\"export\");\nself.posted = match notification::post(n) { … }"),
  b("Presentation", "Permissions", "AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt: true]) (ApplicationServices); AVCaptureDevice.authorizationStatus(for: .audio) (AVFoundation); SwiftUI has none", "permissions::accessibility(); permissions::request_accessibility()\npermissions::microphone()\npermissions::open_pane(Pane::Microphone)"),
  b("Presentation", "Global hotkey", "RegisterEventHotKey(…) (Carbon), an event tap (CGEvent.tapCreate) for a modifier alone; SwiftUI's .keyboardShortcut works only in the app", "let mut keys = Hotkeys::new(move |edge| { … });\nlet space = Hotkey::Shortcut(Shortcut::char(' ').option());\nkeys.set(&[Some(space)]).and_then(|()| keys.start())"),
  b("Presentation", "Paste into an app", "NSPasteboard.general.setString(text, forType: .string); CGEvent(keyboardEventSource: nil, virtualKey: 9, keyDown: true) with .maskCommand, posted (ApplicationServices; SwiftUI has none)", "let target = focus::current();\npaste::text(\"Hello from the gallery\", Paste::new(target))"),
  b("Presentation", "Insert into an app", "IMKServer(name: connection, bundleIdentifier: id); client.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0)) in an IMKInputController (InputMethodKit); TISEnableInputSource(source) (Carbon); SwiftUI has none", "let im = InputMethod::bundled()?;\nim.install(); im.enable()\nim.insert(\"Hello from the gallery\")"),
  b("Presentation", "Launch at login", "SMAppService.mainApp.register(); SMAppService.mainApp.status (ServiceManagement; SwiftUI has none)", "autostart::set(&APP, self.login)\nautostart::state(&APP)"),
  b("Presentation", "Close request", "func windowShouldClose(_ sender: NSWindow) -> Bool { !edited } (AppKit's NSWindowDelegate; SwiftUI has none); window.close()", "Event::CloseRequest if self.unsaved => { self.asking_close = true; true }\nif alert.show(ui, &mut self.asking_close)… { ui.window().close() }"),
  b("Presentation", "Quit request", "func applicationShouldTerminate(_:) -> NSApplication.TerminateReply { .terminateLater }; NSApp.reply(toApplicationShouldTerminate: false) (AppKit; SwiftUI has none)", "main.on_quit_request(move |main| { main.alert(alert, |main, a| …); false })\nmain.quit() or main.cancel_quit()\nmain.set_warn_before_quitting(on)"),
  b("Presentation", "Frame autosave", "window.setFrameAutosaveName(\"gallery\") (AppKit's NSWindow); .defaultPosition(.top)", "Config::new(\"Gallery\", w, h).frame_autosave_name(\"gallery\").default_position(UnitPoint::TOP)"),
  b("Presentation", "Window control", ".navigationTitle(title); window.center(), .miniaturize(nil), .zoom(nil), .toggleFullScreen(nil) (AppKit's NSWindow; SwiftUI has none)", "ui.window().set_title(&self.title);\nif ui.button(\"Zoom\").clicked { ui.window().zoom(); }\nlet s = ui.window().state();"),
  b("Presentation", "Window level", ".windowLevel(.floating) (macOS 15+); window.level = .floating (AppKit's NSWindow)", "Config::new(\"Note\", 240.0, 160.0).window_level(WindowLevel::Floating)\nui.window().set_level(WindowLevel::Floating)"),
  b("Presentation", "Open URL", ".onOpenURL { url in … }", "main.on_open(|main, items: &[Opened]| …)"),
  b("Presentation", "Clipboard", "NSPasteboard.general.writeObjects([image, html]); .data(forType: .png); .string(forType: .html) (AppKit; SwiftUI's PasteButton takes one type)", "ui.clipboard().write(Transfer::new().png(SUNSET_PNG).html(COPIED_HTML).text(COPIED_TEXT));\nlet (image, html) = (cb.read_image(), cb.read_html());"),
  b("Presentation", "Preferred color scheme", ".preferredColorScheme(.dark), NSApp.appearance = NSAppearance(named: .darkAqua)", "main.set_color_scheme(Some(ColorScheme::Dark))"),
  b("Presentation", "Tooltip", ".help(\"Saves it\")", "ui.help(\"Saves it\").button(\"Save\")"),
  b("Presentation", "Menu bar extra", "MenuBarExtra(\"Gallery\", systemImage: \"square.grid.2x2\") { … }.menuBarExtraStyle(.window)", "tray.on_click(|main, _, icon| _ = main.open(&Config::new(\"Gallery\", 260.0, 136.0).tray_window(icon), Extra));"),
  b("Presentation", "Overlay card", "NSPanel(contentRect: …, styleMask: [.borderless, .nonactivatingPanel], …), its level .statusBar, ignoresMouseEvents false, under statusItem.button?.window?.frame, an NSPopover's look, isMovableByWindowBackground (AppKit; SwiftUI's .allowsHitTesting is a view's)", "let cfg = Config::new(\"Card\", 372.0, 130.0).overlay(Anchor::Icon(icon));\nmain.open(&cfg.allows_hit_testing(true), Card)\nui.drags_window().callout(ui.tray_icon().map(…), card)"),
  b("Presentation", "Custom help style", ".help(\"Saves it\") (SwiftUI has no help style)", "impl HelpStyle for Note { … }\nui.help_style(&Note);\nui.help(\"Saves it\").button(\"Save\")"),
  b("Modifiers", "Disabled", ".disabled(true)", "ui.disabled(true).button(\"Save\")"),
  b("Modifiers", "Control size", ".controlSize(.small)", "ui.control_size(ControlSize::Small).button(\"Save\")"),
  b("Modifiers", "Frame", "Text(\"Celsius\").frame(minWidth: 64, alignment: .leading); TextField(\"\", text: $celsius).frame(width: 90); TextField(\"Name\", text: $name).frame(maxWidth: 80)", "ui.min_frame(64.0, None).label(\"Celsius\")\nui.frame(px(90.0), None).text_field(&mut self.celsius, \"\")\nui.max_frame(80.0, None).text_field(&mut self.name, \"Name\")"),
  b("Modifiers", "Accessibility label", ".accessibilityLabel(\"Reset\")", "ui.a11y_label(\"Reset\").icon_button(Icon::RESET)"),
  b("Modifiers", "Keyboard shortcut", "Button(\"Count\") { … }.keyboardShortcut(\"k\", modifiers: .command)", "Binding::new(Shortcut::char('k').cmd(), Command::Action(\"count\"))\nui.keymap(KEYS).with_id(id).row(…)\nif ui.command(id) == Some(Command::Action(\"count\")) { … }"),
  b("Modifiers", "Environment", ".environment(\\.tint, .green) { … }; @Environment(\\.tint) var tint", "impl EnvironmentValue for Tint { … }\nui.environment(Tint(t.success())).row(row, |ui| …)\nui.environment_value::<Tint>().0"),
  b("Modifiers", "App storage", "@AppStorage(\"wrap\") var wrap = true; Toggle(\"Wrap lines\", isOn: $wrap)", "const WRAP: AppStorage<bool> = AppStorage::new(\"wrap\", true);\nui.app_storage(&WRAP, |ui, on| ui.toggle(on, \"Wrap lines\"))"),
  b("Modifiers", "Group", "Group { Button(\"Save\"); Toggle(…) }.disabled(true)", "ui.disabled(true).group(|ui| { … })"),
  b("Modifiers", "Identity", "Box().id(item.id); .allowsHitTesting(false)", "ui.with_id(id).row(tile, |ui| { … })"),
  b("Modifiers", "Focus and pointer", ".focusable(); .pointerStyle(.link)", "ui.focusable(true).pointer_style(Cursor::Pointer).row(tile, |ui| { … })"),
  b("Modifiers", "Pointer visibility", ".pointerVisibility(.hidden); NSCursor.setHiddenUntilMouseMoves(true)", "ui.pointer_style(Cursor::Hidden).row(area, |ui| …)\nui.hide_pointer_until_mouse_moves()"),
  b("Modifiers", "Widget parts", ".environment(\\.isEnabled, true); .help(tip) on a part", "ui.environment(Enabled(true)).button(\"Undo\")\nlet tip = ui.help(\"Always enabled\").take_help();"),
  b("Modifiers", "Frame request", "TimelineView(.animation) { context in … }", "ui.request_frame();\nlet now = ui.now().as_secs_f32();"),
  b("Modifiers", "Timer", "let timer = Timer.publish(every: 1, on: .main, in: .common).autoconnect(); .onReceive(timer) { _ in seconds += 1 }", "if self.counting {\n  self.seconds += ui.timer(Id::of(\"seconds\"), Duration::from_secs(1));\n}"),
  b("Modifiers", "Accessibility pair", ".accessibilityLabeledPair(role: .label, id: \"volume\", in: ns)", "ui.a11y_labeled_pair(LabeledPairRole::Label, pair, |ui| ui.label(\"Volume\"))\nui.a11y_labeled_pair(LabeledPairRole::Content, pair, |ui| { … })"),
  b("Modifiers", "Accessibility announcement", "AccessibilityNotification.Announcement(\"Sent\").post()", "AccessibilityNotification::Announcement(\"Sent\".into()).post(ui)"),
  b("Modifiers", "Updates frequently", ".accessibilityAddTraits(.updatesFrequently)", "ui.a11y_add_traits(AccessibilityTraits::UPDATES_FREQUENTLY).text(level, s)"),
  b("Modifiers", "Controls theme", "@Environment(\\.controlActiveState) var state", "let c = ui.controls_theme();"),
  b("Modifiers", "Color scheme", "@Environment(\\.colorScheme) var colorScheme", "ui.color_scheme().is_dark()"),
  b("Modifiers", "Reduce motion", "@Environment(\\.accessibilityReduceMotion) var reduceMotion", "ui.accessibility_reduce_motion()"),
  b("Modifiers", "System changes", ".onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.willSleepNotification)) { _ in … }; NWPathMonitor().pathUpdateHandler", "main.watch(&[Change::Sleep, Change::Wake, Change::ScreenLock, Change::Network], …)\nEvent::System(Change::Network) => self.online = system::online()"),
  b("Modifiers", "Displays", "NSScreen.screens: .frame, .visibleFrame, .backingScaleFactor, .localizedName; NSApplication.didChangeScreenParametersNotification (AppKit; SwiftUI's DisplayProxy is a placement's)", "for d in system::displays() { … d.visible_frame … }\nEvent::System(Change::Displays) => self.displays = system::displays()"),
  b("Modifiers", "Draggable", ".draggable(fileURL); .draggable(\"Hello\"); .draggable(image)", "ui.draggable(sunset_file()).row(chip, |ui| { … })\nui.draggable(\"Hello from nimbo\").row(chip, |ui| …)\nui.draggable(Transfer::new().png(SUNSET_PNG)).image(photo, …)"),
];
}
pub mod code {
  //! The code each block shows, cut from this file so it is the code that runs: the body of the
  //! block's closure, coloured as Xcode colours Rust, in its light and dark palettes.

  use nimbo::{AttributedString, Attributes, Weight, rgb};

  /// This file, which the code is cut from.
  const SOURCE: &str = include_str!("gallery.rs");

  /// Where block `name`'s arm is in this file: its first and last lines, counted from 1, and its
  /// indent; `None` without such an arm.
  fn arm(name: &str) -> Option<(usize, usize, usize)> {
    let head = format!("\"{name}\" => Self::variants(ui, Shown::");
    let lines: Vec<&str> = SOURCE.lines().collect();
    let at =
      lines.iter().position(|l| l.trim_start().starts_with(&head) && l.ends_with("|ui| {"))?;
    let indent = lines[at].len() - lines[at].trim_start().len();
    let end = format!("{:indent$}}}),", "");
    let last = at + lines[at..].iter().position(|l| *l == end)?;
    Some((at + 1, last + 1, indent))
  }

  /// The lines of block `name`'s arm in this file, from 1: what the page's link shows.
  pub fn lines(name: &str) -> Option<(usize, usize)> {
    arm(name).map(|(a, b, _)| (a, b))
  }

  /// The code of block `name`: the body of its arm's closure, from the line
  /// `"<name>" => Self::variants(ui, Shown::…, |ui| {` to the `}),` under it, out of its indent;
  /// `None` without such an arm.
  pub fn of(name: &str) -> Option<String> {
    let (first, last, indent) = arm(name)?;
    let body = SOURCE.lines().skip(first).take(last - first - 1);
    let body: Vec<_> = body.map(|l| l.get(indent + 2..).unwrap_or("").trim_end()).collect();
    Some(body.join("\n"))
  }

  /// The words Rust keeps, coloured as keywords.
  const KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "dyn", "else", "enum", "false", "fn", "for", "if", "impl",
    "in", "let", "loop", "match", "move", "mut", "pub", "ref", "return", "self", "Self", "static",
    "struct", "trait", "true", "type", "use", "where", "while",
  ];

  /// What a token is, each coloured its own way.
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum Kind {
    Plain,
    Keyword,
    Str,
    Number,
    Comment,
    Type,
    Call,
    Macro,
  }

  /// Xcode's Default (Light) and Default (Dark): keywords, strings, numbers, comments, other type
  /// names, other function names, macros.
  const LIGHT: [u32; 7] = [0x9b2393, 0xc41a16, 0x1c00cf, 0x5d6c79, 0x0b4f79, 0x326d74, 0x643820];
  const DARK: [u32; 7] = [0xfc5fa3, 0xfc6a5d, 0xd0bf69, 0x6c7986, 0x5dd8ff, 0x67b7a4, 0xfd8f3f];

  /// `code` in its tokens, each with its kind.
  pub fn tokens(code: &str) -> impl Iterator<Item = (&str, Kind)> {
    let mut rest = code;
    std::iter::from_fn(move || {
      if rest.is_empty() {
        return None;
      }

      let (len, kind) = token(rest);
      let (t, after) = rest.split_at(len);
      rest = after;
      Some((t, kind))
    })
  }

  /// `code` coloured for a light or dark ground; the text's own colour is the plain one.
  pub fn colour(code: &str, dark: bool) -> AttributedString {
    let palette = if dark { DARK } else { LIGHT };
    let ink = |i: usize| Attributes::new().color(rgb(palette[i]));
    let mut out = AttributedString::new();
    for (text, kind) in tokens(code) {
      let a = match kind {
        Kind::Plain => Attributes::new(),
        Kind::Keyword => ink(0).weight(Weight::Semibold),
        Kind::Str => ink(1),
        Kind::Number => ink(2),
        Kind::Comment => ink(3),
        Kind::Type => ink(4),
        Kind::Call => ink(5),
        Kind::Macro => ink(6),
      };

      out.push(text, a);
    }

    out
  }

  /// The first token of `s`, which is not empty: its length in bytes and kind.
  fn token(s: &str) -> (usize, Kind) {
    let b = s.as_bytes();
    let run = |from: usize, f: &dyn Fn(u8) -> bool| {
      from + b[from..].iter().position(|&c| !f(c)).unwrap_or(b.len() - from)
    };
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    match b[0] {
      b'/' if b.get(1) == Some(&b'/') => (run(0, &|c| c != b'\n'), Kind::Comment),
      b'"' => {
        // To the closing quote, past escaped ones.
        let mut i = 1;
        while i < b.len() && b[i] != b'"' {
          i += if b[i] == b'\\' { 2 } else { 1 };
        }

        ((i + 1).min(b.len()), Kind::Str)
      }

      // A character ('k', '\n'), not a lifetime ('a).
      b'\'' => match (b.get(1), b.get(2), b.get(3)) {
        (Some(b'\\'), _, Some(b'\'')) => (4, Kind::Str),
        (Some(_), Some(b'\''), _) => (3, Kind::Str),
        _ => (run(1, &word), Kind::Plain),
      },
      c if c.is_ascii_digit() => {
        // Digits, a fraction's point (not a range's `..`) and a suffix.
        let mut i = run(0, &word);
        if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
          i = run(i + 1, &word);
        }

        (i, Kind::Number)
      }

      c if word(c) => {
        let n = run(0, &word);
        let next = s[n..].trim_start().as_bytes().first().copied();
        let kind = match (&s[..n], next) {
          (w, _) if KEYWORDS.contains(&w) => Kind::Keyword,
          (_, Some(b'!')) if b.get(n) == Some(&b'!') => return (n + 1, Kind::Macro),
          (w, _) if w.starts_with(|c: char| c.is_ascii_uppercase()) => Kind::Type,
          (_, Some(b'(')) => Kind::Call,
          _ if s[n..].starts_with("::<") => Kind::Call,
          _ => Kind::Plain,
        };

        (n, kind)
      }

      // One character, UTF-8 whole.
      _ => (s.chars().next().map_or(1, char::len_utf8), Kind::Plain),
    }
  }
}

#[path = "common/example.rs"]
mod example;
mod pages {
  //! The blocks built live, a module per group: [Gallery::demo] builds the one shown in its
  //! variants.

  mod charts {
    //! The chart blocks: minutes by the hour, the bar under the pointer with its figure; a day's
    //! readings, broken where they stop and read on the axes where the pointer is.

    use nimbo::{AnnotationPosition, AxisMarkPosition, AxisMarks, Style, Ui, grow, px};

    use super::{Gallery, Shown};

    /// Minutes of each hour of a day.
    const MINUTES: [f32; 24] = [
      0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 12.0, 38.0, 52.0, 47.0, 55.0, 20.0, 44.0, 58.0, 60.0,
      51.0, 33.0, 18.0, 26.0, 41.0, 22.0, 8.0, 0.0,
    ];

    /// A reading each half hour, none from 13:00 to 17:00: the hour and °C.
    fn readings() -> Vec<(f32, f32)> {
      let at = |i: u16| f32::from(i) / 2.0;
      let warm = |h: f32| 21.0 + 2.2 * ((h - 9.0) / 24.0 * std::f32::consts::TAU).sin();
      (0..=48).map(at).filter(|h| !(13.0..=17.0).contains(h)).map(|h| (h, warm(h))).collect()
    }

    fn clock(h: f32) -> String {
      format!("{:02}:{:02}", h as u32, (h.fract() * 60.0).round() as u32)
    }

    impl Gallery {
      pub(super) fn charts(&mut self, ui: &mut Ui, name: &str) {
        let style = Style::new().w(grow()).h(px(170.0));
        match name {
          "Bar chart" => Self::variants(ui, Shown::Alone, |ui| {
            let hour = &mut self.hour;
            ui.id("hours").chart(style, |c| {
              let at = c.x_selection(hour).map(|x| x as usize);

              let hours = AxisMarks::values([0.0, 6.0, 12.0, 18.0]);
              c.x_axis(hours.format(|h| format!("{:02}", h as u32)));
              let quarters = AxisMarks::values([0.0, 15.0, 30.0, 45.0, 60.0]);
              c.y_axis(quarters.position(AxisMarkPosition::Leading));

              for (i, m) in MINUTES.into_iter().enumerate() {
                let x = i as f32;
                let bar = c.bar_mark(x..x + 1.0, m);
                if at.is_some_and(|a| a != i) {
                  bar.opacity(0.45);
                }

                if at == Some(i) && m > 0.0 {
                  let figure = format!("{i:02}:00 – {:02}:00\n{m:.0} min", (i + 1) % 24);
                  bar.annotation(AnnotationPosition::Top, figure);
                }
              }
            });
          }),

          "Line chart" => Self::variants(ui, Shown::Alone, |ui| {
            let reading = &mut self.reading;
            ui.id("readings").chart(style, |c| {
              let at = c.x_selection(reading);
              let hours = AxisMarks::values([0.0, 6.0, 12.0, 18.0, 24.0]).format(clock);
              c.x_scale(0.0..24.0).x_axis(hours);
              c.y_axis(AxisMarks::automatic().position(AxisMarkPosition::Leading));
              let gap = c.rectangle_mark(13.0..17.0, ..).corner_radius(4.0);
              gap.annotation(AnnotationPosition::Overlay, "No signal\n4h");

              let points = readings();
              let near = |x: f32| move |p: &&(f32, f32)| ((p.0 - x).abs() * 100.0) as u32;
              let near = at.and_then(|x| points.iter().min_by_key(near(x)));
              if let Some((x, y)) = near {
                c.rule_mark_x(*x).annotation(AnnotationPosition::Bottom, clock(*x));
                c.rule_mark_y(*y).annotation(AnnotationPosition::Leading, format!("{y:.1}"));
              }

              for (x, y) in &points {
                // Before the gap and after it: two lines.
                let part = u32::from(*x > 13.0);
                c.line_mark(*x, *y).series(part);
              }

              if let Some((x, y)) = near {
                c.point_mark(*x, *y).symbol_size(9.0);
              }
            });
          }),

          _ => {}
        }
      }
    }
  }

  mod containers {
    //! The container blocks, built live: tabs, splits and a split style of the gallery's, pages
    //! pushed on a navigation stack, toolbars, disclosure groups, menus with and without their
    //! indicator, a lazy column, scrolling of the app's own and stack queries.

    use nimbo::{
      Align, Axes, Axis, DisclosureGroup, DisclosureGroupConfiguration, DisclosureGroupStyle,
      Float, FormRow, FormStyle, Icon, Id, MenuItemConfiguration, MenuStyle, ScrollBar,
      ScrollerKnob, Split, SplitConfiguration, SplitStyle, Style, Tabs, TextStyle,
      ToolbarItemPlacement, ToolbarTitleDisplayMode, Ui, UnitPoint, Visibility, Weight,
      WindowToolbarStyle, alpha, grow, px,
    };

    use super::{Gallery, Shown};

    impl Gallery {
      /// The live container block `name`.
      pub(super) fn containers(&mut self, ui: &mut Ui, name: &str) {
        match name {
          "Tabs" => Self::variants(ui, Shown::Plain, |ui| {
            ui.col(Style::new().w(px(300.0)).h(px(90.0)), |ui| {
              Tabs::new(&mut self.tab, &["General", "Advanced"]).show(ui, |ui, i| {
                ui.label(["The general page", "The advanced page"][i]);
              });
            });
          }),

          // Two panes in a frame, each with its share, the line between them to drag.
          "Split" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let frame = Style::new().w(px(300.0)).h(px(72.0)).radius(8.0).pad(1.0).clip();
            let side = self.side;
            ui.row(frame.border(1.0, t.line()).bg(t.bg()), |ui| {
              Split::new(Axis::Horizontal).ratio(&mut self.side).show(ui, |ui, pane| {
                let (name, share) = [("Sidebar", side), ("Content", 1.0 - side)][pane];
                // Rounded as the frame, whose clip is square.
                let ground = match pane {
                  0 => Style::new().radii([7.0, 0.0, 0.0, 7.0]).bg(t.panel()),
                  _ => Style::new().radii([0.0, 7.0, 7.0, 0.0]).bg(t.bg()),
                };

                ui.col(ground.w(grow()).h(grow()).pad(10.0), |ui| {
                  ui.label(format_args!("{name} · {:.0}%", share * 100.0))
                });
              });
            });
          }),

          "Navigation split" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let frame = Style::new().w(px(300.0)).h(px(72.0)).radius(8.0).pad(1.0).clip();
            ui.row(frame.border(1.0, t.line()).bg(t.bg()), |ui| {
              let split = Split::navigation().ratio(&mut self.side).min(80.0, 80.0);
              split.max(180.0, f32::INFINITY).show(ui, |ui, pane| {
                // Rounded as the frame, whose clip is square.
                let ground = match pane {
                  0 => Style::new().radii([7.0, 0.0, 0.0, 7.0]).bg(t.panel()),
                  _ => Style::new().radii([0.0, 7.0, 7.0, 0.0]).bg(t.bg()),
                };

                ui.col(ground.w(grow()).h(grow()).pad(10.0), |ui| {
                  ui.label(["Sidebar", "Detail"][pane])
                });
              });
            });
          }),

          // Two documents in a section, each row's chevron opening its page over them; the page's
          // back button pops it, the list as it was.
          "Navigation stack" => Self::variants(ui, Shown::Alone, |ui| {
            const DOCUMENTS: [&str; 2] = ["Report", "Budget"];
            let (t, fs) = (ui.theme(), FormStyle::plates(&ui.theme()));
            let frame = Style::new().w(px(360.0)).h(px(136.0)).pad(10.0).radius(12.0);

            ui.col(frame.border(1.0, t.line()).bg(fs.bg()), |ui| {
              let stack = ui.id("navigation");

              stack.navigation_stack(&self.path.clone(), |ui| match self.path.last().copied() {
                None => {
                  _ = ui.form_section(&fs, "Documents", |ui| {
                    for (i, name) in DOCUMENTS.into_iter().enumerate() {
                      ui.form_row(&fs, FormRow::new(name), |ui| {
                        if ui.a11y_label(name).icon_button(Icon::CHEVRON_RIGHT).clicked {
                          self.path.push(i);
                        }
                      });
                    }
                  })
                }
                Some(i) => {
                  let title = |ui: &mut Ui, s: TextStyle| {
                    ui.text(DOCUMENTS[i], s);
                    ui.text("Edited today, 11:00", fs.caption());
                  };

                  if ui.navigation_bar(title, |ui| _ = ui.button("Copy")).clicked {
                    self.path.pop();
                  }

                  let page = Style::new().pads([10.0, 0.0, 0.0, 0.0]);
                  ui.col(page, |ui| ui.text("The document goes here.", t.body()));
                }
              });
            });
          }),

          "Custom split style" => Self::variants(ui, Shown::Plain, |ui| {
            /// A line in the theme's colour with a capsule on it to grab, both in the accent
            /// while dragged or under the pointer; faint when disabled.
            struct Groove;

            impl SplitStyle for Groove {
              fn make_body(&self, ui: &mut Ui, c: SplitConfiguration) {
                let t = ui.theme();
                let on = c.is_enabled() && (c.is_held() || c.is_hovered());
                let ink = if on { t.accent() } else { t.line() };
                let ink = if c.is_enabled() { ink } else { alpha(ink, 0.4) };
                ui.row(Style::new().w(grow()).h(grow()).bg(ink), |ui| {
                  let at = Float::parent().attach(UnitPoint::CENTER).anchor(UnitPoint::CENTER);
                  let grip = Style::new().w(px(11.0)).h(grow()).center();
                  c.grip(ui).float(at).col(grip, |ui| {
                    ui.el(Style::new().w(px(5.0)).h(px(24.0)).radius(2.5).bg(ink));
                  });
                });
              }
            }

            let t = ui.theme();
            let frame = Style::new().w(px(300.0)).h(px(72.0)).radius(8.0).pad(1.0).clip();
            ui.row(frame.border(1.0, t.line()).bg(t.bg()), |ui| {
              let split = Split::new(Axis::Horizontal).ratio(&mut self.side);
              split.show(ui.split_style(&Groove), |ui, pane| {
                ui.col(Style::new().w(grow()).h(grow()).pad(10.0), |ui| {
                  ui.label(["Sidebar", "Content"][pane])
                });
              });
            });
          }),

          // In a window's title bar on macOS ([nimbo::Config::unified]: `examples/messenger`); here
          // in a bar of its own, a sidebar's column with its toggle beside the detail's with its
          // action.
          "Toolbar" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let bar = Style::new().w(px(360.0)).h(px(52.0)).radius(8.0).pad(1.0).clip().bg(t.bg());
            ui.row(bar.border(1.0, t.line()), |ui| {
              Split::navigation().ratio(&mut self.bar_side).show(ui, |ui, pane| {
                // Rounded as the frame, whose clip is square.
                let ground = match pane {
                  0 => Style::new().radii([7.0, 0.0, 0.0, 7.0]).bg(t.panel()),
                  _ => Style::new().radii([0.0, 7.0, 7.0, 0.0]).bg(t.bg()),
                };

                ui.col(ground.w(grow()).h(grow()), |ui| {
                  // The sidebar's toggle at its trailing edge; the detail's title in its centre and
                  // its action at its end.
                  ui.toolbar(|ui| match pane {
                    0 => ui.toolbar_item(ToolbarItemPlacement::Navigation, |ui| {
                      _ = ui.help("Hide Sidebar").icon_button(Icon::SIDEBAR)
                    }),
                    _ => {
                      ui.toolbar_item(ToolbarItemPlacement::Principal, |ui| ui.label("Notes"));
                      ui.toolbar_item(ToolbarItemPlacement::PrimaryAction, |ui| {
                        _ = ui.help("New Note").icon_button(Icon::DOC)
                      });
                    }
                  });
                });
              });
            });
          }),

          "Navigation title" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let pane = Style::new().w(px(420.0)).h(px(52.0)).radius(8.0).bg(t.bg());
            ui.col(pane.border(1.0, t.line()), |ui| {
              ui.toolbar(|ui| {
                ui.toolbar_title_display_mode(ToolbarTitleDisplayMode::InlineLarge)
                  .navigation_title("Activity");
                ui.toolbar_item(ToolbarItemPlacement::PrimaryAction, |ui| {
                  _ = ui.help("Share").icon_button(Icon::DOC)
                });
              });
            });
          }),

          // A band of the app's own: at a window's top it would ask for a toolbar's title bar.
          "Unified toolbar" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let band = Style::new().w(px(360.0)).h(px(52.0)).radius(8.0).pad_xy(12.0, 0.0);
            let band = band.gap(8.0).align(Align::Start, Align::Center).bg(t.panel());
            ui.window_toolbar_style(WindowToolbarStyle::Unified);
            ui.row(band, |ui| {
              ui.text("Notes", t.label());
              ui.spacer();
              _ = ui.help("New Note").icon_button(Icon::DOC);
            });
          }),

          // Each stack's axis and children so far, read where the text goes.
          "Stack queries" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let read = |ui: &mut Ui| {
              let (axis, n) = (ui.parent_axis(), ui.child_count());
              if let Some(axis) = axis {
                ui.text(format_args!("{axis:?}, {n} before"), t.label());
              }
            };
            ui.row(Style::new().gap(8.0), |ui| (0..2).for_each(|_| read(ui)));
            ui.col(Style::new().gap(4.0), |ui| (0..2).for_each(|_| read(ui)));
          }),

          // Open at first, its remotes indented under its label.
          "Disclosure group" => Self::variants(ui, Shown::Plain, |ui| {
            ui.col(Style::new().w(px(200.0)), |ui| {
              DisclosureGroup::new("Remotes").expanded(&mut self.remotes).show(ui, |ui| {
                ui.label("origin");
                ui.label("upstream");
              });
            });
          }),

          // A header in small capitals with "show" or "hide" at its end, as Apple's example.
          "Custom disclosure style" => Self::variants(ui, Shown::Plain, |ui| {
            struct Caps;

            impl DisclosureGroupStyle for Caps {
              fn make_body<'a>(
                &self,
                ui: &mut Ui<'a>,
                mut c: DisclosureGroupConfiguration<'_, 'a>,
              ) {
                let t = ui.theme();
                let ink = if c.is_enabled() { t.secondary() } else { t.tertiary() };
                let small = TextStyle::new(t.small().weight(Weight::Semibold), ink);
                let head = Style::new().w(grow()).h(px(22.0)).gap(8.0);
                ui.row(head.align(Align::Start, Align::Center), |ui| {
                  c.label(ui, small);
                  ui.spacer();
                  let more = if c.is_expanded() { "hide" } else { "show" };
                  ui.text(more, small.color(if c.is_enabled() { t.accent() } else { ink }));
                });
                c.content(ui);
              }
            }

            ui.col(Style::new().w(px(200.0)), |ui| {
              ui.disclosure_group_style(&Caps).disclosure_group("TAGS", |ui| {
                ui.label("v1.0");
                ui.label("v0.9");
              });
            });
          }),

          "Menu" => Self::variants(ui, Shown::Plain, |ui| {
            ui.menu("Actions", |ui| {
              ui.menu_item("Copy");
              ui.menu_item("Paste");
            });
          }),
          "Icon menu" => Self::variants(ui, Shown::Plain, |ui| {
            ui.menu(Icon::GEAR, |ui| {
              ui.menu_item("Copy");
              ui.menu_item("Paste");
            });
          }),

          // The plain buttons, as an overflow menu among icon buttons has it.
          "Menu indicator" => Self::variants(ui, Shown::Plain, |ui| {
            ui.menu_indicator(Visibility::Hidden).row(Style::new().gap(10.0), |ui| {
              ui.menu("Actions", |ui| _ = ui.menu_item("Copy"));
              ui.menu(Icon::MORE, |ui| _ = ui.menu_item("Copy"));
            });
          }),
          "Custom menu style" => Self::variants(ui, Shown::Alone, |ui| {
            /// A flat box with a hairline edge, its items 22 high, the highlighted one barred
            /// and tinted in the accent.
            struct Flat;

            impl MenuStyle for Flat {
              fn panel(&self, ui: &Ui) -> Style {
                let t = ui.theme();
                Style::new().pad_xy(0.0, 3.0).radius(4.0).bg(t.raised()).border(1.0, t.line())
              }

              fn make_item(&self, ui: &mut Ui, c: MenuItemConfiguration) {
                let t = ui.theme();
                let on = c.is_highlighted();
                let (bar, bg) = match on {
                  true => (t.accent(), alpha(t.accent(), 0.16)),
                  false => ([0.0; 4], [0.0; 4]),
                };

                let s = Style::new().w(grow()).h(px(22.0)).pads([0.0, 12.0, 0.0, 9.0]);
                let s = s.borders([0.0, 0.0, 0.0, 3.0], bar).bg(bg);
                let s = s.align(Align::Start, Align::Center);
                ui.row(s.opacity(if c.is_enabled() { 1.0 } else { 0.4 }), |ui| {
                  ui.text(c.label(), t.label())
                });
              }
            }

            // Room under the button for its menu, open in the picture.
            ui.col(Style::new().h(px(104.0)), |ui| {
              ui.menu_style(&Flat).id("flat menu").menu("Actions", |ui| {
                ui.menu_item("Copy");
                ui.menu_item("Paste");
                ui.menu_item("Delete");
              });
            });
          }),

          // A thousand rows, built only for the four in view: 24 points each inside a border of 1.
          "Lazy column" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let area = Style::new().w(px(200.0)).h(px(98.0)).radius(8.0).border(1.0, t.line());
            let row = |ui: &mut Ui, i: usize| {
              let s = Style::new().w(grow()).h(px(24.0)).pad_xy(10.0, 0.0);
              ui.row(s.align(Align::Start, Align::Center), |ui| {
                ui.text(format_args!("Row {} of 1000", i + 1), t.label())
              });
            };
            ui.scroll_area(area.bg(t.panel()), |ui| ui.lazy_col(Style::new(), 1000, |i| i, row));
          }),

          // A bar of its own over the area's behaviour: a thin accent thumb, always shown.
          "Scroll behavior" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let id = Id::of("own scroll");
            let b = ui.scroll_behavior(id, Axes::VERTICAL);

            // Four of twenty lines in view, 24 points each inside a border of 1.
            let area = Style::new().w(px(200.0)).h(px(98.0)).radius(8.0).border(1.0, t.line());
            ui.with_id(id).col(area.bg(t.panel()).scroll(Axes::VERTICAL), |ui| {
              for i in 1..=20 {
                let line = Style::new().w(grow()).h(px(24.0)).pad_xy(10.0, 0.0);
                ui.row(line.align(Align::Start, Align::Center), |ui| {
                  ui.text(format_args!("Line {i}"), t.label())
                });
              }

              let Some(bar) = b.bar(Axis::Vertical) else { return };
              let at =
                Float::parent().attach(UnitPoint::TOP_TRAILING).anchor(UnitPoint::TOP_TRAILING);
              let at = at.offset(-ScrollBar::INSET, ScrollBar::INSET + bar.pos);
              let thumb = Style::new().w(px(4.0)).h(px(bar.thumb)).radius(2.0).bg(t.accent());
              ui.with_id(b.thumb(Axis::Vertical)).float(at).el(thumb);
            });
          }),

          // Red knobs in this area, put back after it for the gallery's other areas.
          "Scroll indicators" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let red = ScrollerKnob::DARK.color(alpha(t.danger(), 0.6));
            let old = ui.set_environment(Some(red));
            let area = Style::new().w(px(200.0)).h(px(98.0)).radius(8.0).border(1.0, t.line());
            ui.scroll_area(area.bg(t.panel()), |ui| {
              for i in 1..=20 {
                let line = Style::new().w(grow()).h(px(24.0)).pad_xy(10.0, 0.0);
                ui.row(line.align(Align::Start, Align::Center), |ui| {
                  ui.text(format_args!("Line {i}"), t.label())
                });
              }
            });
            ui.set_environment(old);
          }),
          _ => unreachable!("{name} is not a container block"),
        }
      }
    }
  }
  mod controls {
    //! The control blocks, built live: buttons, toggles, sliders, pickers, text fields and dates in
    //! the system's styles and in the gallery's own, progress, the screen kept on, a badge, a
    //! hotkey recorder, a control drawn on a button's behaviour and help marks.

    use nimbo::activity::ActivityOptions;
    use nimbo::{
      Align, Axis, BorderedProminentButtonStyle, BorderlessButtonStyle, Button,
      ButtonConfiguration, ButtonRole, ButtonStyle, ButtonToggleStyle, CheckboxToggleStyle, Date,
      DatePicker, FieldDatePickerStyle, FieldStyle, GraphicalDatePickerStyle, Icon,
      InlinePickerStyle, Picker, PickerConfiguration, PickerStyle, PlainSliderStyle,
      PlainTextFieldStyle, PlainToggleStyle, Quad, RadioGroupPickerStyle, Rect,
      SegmentedPickerStyle, Slider, SliderConfiguration, SliderStyle, Style, Tag, TextField,
      TextFieldConfiguration, TextFieldStyle, TextStyle, ToggleConfiguration, ToggleStyle,
      TokenField, Tone, Ui, activity, alpha, character_palette, grow, keychain, mix, px, t,
    };

    use super::super::{address, cities, name_of, people, port_error};
    use super::{Gallery, SIZES, Shown};

    impl Gallery {
      /// The live control block `name`.
      pub(super) fn controls(&mut self, ui: &mut Ui, name: &str) {
        match name {
          "Button" => Self::variants(ui, Shown::Sized, |ui| {
            ui.button("Bordered");
            ui.button_style(&BorderedProminentButtonStyle).button("Prominent");
            ui.button_style(&BorderlessButtonStyle).button("Borderless");
          }),
          "Button role" => Self::variants(ui, Shown::Sized, |ui| {
            Button::new("Delete").role(ButtonRole::Destructive).show(ui);
            let red = Button::new("Delete").role(ButtonRole::Destructive);
            red.show(ui.button_style(&BorderedProminentButtonStyle));
          }),

          "Icon button" => Self::variants(ui, Shown::Sized, |ui| {
            ui.a11y_label("Reset").icon_button(Icon::RESET);
            ui.icon_button(Icon::TRASH);
          }),

          // An icon of the app's that names the buttons showing it alone.
          "Labeled icon" => Self::variants(ui, Shown::Sized, |ui| {
            const FETCH: Icon = Icon::new(concat!(
              "M5 12a7 7 0 0 1 12.2-4.7M19 12a7 7 0 0 1-12.2 4.7",
              "M17.5 3.5v4h-4M6.5 20.5v-4h4"
            ))
            .label(t!("Fetch"));
            ui.icon_button(FETCH);
          }),

          // Two buttons borderless by their row, the one after it in the window's style.
          "Button style" => Self::variants(ui, Shown::Sized, |ui| {
            let row = Style::new().gap(10.0).align(Align::Start, Align::Center);
            ui.button_style(&BorderlessButtonStyle).row(row, |ui| {
              ui.button("Cut");
              ui.button("Copy");
            });
            ui.button("Paste");
          }),
          "Custom button style" => Self::variants(ui, Shown::Plain, |ui| {
            /// A capsule tinted with the accent, deeper while held, faint when disabled.
            struct Pill;

            impl ButtonStyle for Pill {
              fn make_body(&self, ui: &mut Ui, mut c: ButtonConfiguration) {
                let t = ui.theme();
                let (k, ink) = match (c.is_enabled(), c.is_pressed()) {
                  (false, _) => (0.06, alpha(t.accent(), 0.4)),
                  (true, pressed) => (if pressed { 0.3 } else { 0.15 }, t.accent()),
                };

                let s = Style::new().h(px(24.0)).pad_xy(12.0, 0.0).gap(5.0).center().radius(12.0);
                ui.row(s.bg(alpha(t.accent(), k)), |ui| c.label(ui, TextStyle::new(t.font(), ink)));
              }
            }

            ui.button_style(&Pill).button("Pill");
            Button::new("Open").icon(Icon::FOLDER).show(ui.button_style(&Pill));
          }),

          "Switch" => Self::variants(ui, Shown::Sized, |ui| {
            ui.toggle(&mut self.live, "Live");
          }),
          "Check box" => Self::variants(ui, Shown::Plain, |ui| {
            ui.toggle_style(&CheckboxToggleStyle).toggle(&mut self.wrap, "Wrap");
          }),
          // Over three rows, one on: the dash; a click picks them all.
          "Mixed check box" => Self::variants(ui, Shown::Plain, |ui| {
            ui.toggle_style(&CheckboxToggleStyle).col(Style::new().gap(6.0), |ui| {
              ui.toggle_sources(self.boxes.iter_mut(), "All");
              for (i, on) in self.boxes.iter_mut().enumerate() {
                ui.toggle(on, ["Inbox", "Sent", "Drafts"][i]);
              }
            });
          }),
          "Button toggle" => Self::variants(ui, Shown::Sized, |ui| {
            ui.toggle_style(&ButtonToggleStyle).toggle(&mut self.bold, "Bold");
            ui.toggle_style(&ButtonToggleStyle).toggle(&mut self.italic, "Italic");
          }),

          // Two check boxes by their column, the switch after it in the window's style.
          "Toggle style" => Self::variants(ui, Shown::Plain, |ui| {
            ui.toggle_style(&CheckboxToggleStyle).col(Style::new().gap(6.0), |ui| {
              ui.toggle(&mut self.wrap, "Wrap");
              ui.toggle(&mut self.numbers, "Numbers");
            });
            ui.toggle(&mut self.live, "Live");
          }),
          "Custom toggle style" => Self::variants(ui, Shown::Plain, |ui| {
            /// A dot in the accent before the label, filled while on, ringed while off; faint when
            /// disabled.
            struct Dot;

            impl ToggleStyle for Dot {
              fn make_body(&self, ui: &mut Ui, mut c: ToggleConfiguration) {
                let t = ui.theme();
                let k = if c.is_enabled() { 1.0 } else { 0.4 };
                let dot = Style::new()
                  .w(px(12.0))
                  .h(px(12.0))
                  .radius(6.0)
                  .border(1.5, alpha(t.accent(), k));
                let dot = if c.is_on() { dot.bg(alpha(t.accent(), k)) } else { dot };
                ui.row(Style::new().gap(6.0).center(), |ui| {
                  ui.el(dot);
                  c.label(ui, TextStyle::new(t.font(), alpha(t.text(), k)));
                });
              }
            }

            ui.toggle_style(&Dot).toggle(&mut self.live, "Live");
            ui.toggle_style(&PlainToggleStyle).toggle(&mut self.wrap, "Plain");
          }),

          // A slider fills the width it is offered, or its frame: 160 here.
          "Slider" => Self::variants(ui, Shown::Plain, |ui| {
            ui.frame(px(160.0), None).a11y_label("Zoom").slider(&mut self.zoom, 0.0..=200.0);
            ui.label(format_args!("{:.0}%", self.zoom));
          }),
          "Slider steps" => Self::variants(ui, Shown::Plain, |ui| {
            let label = |v: f32| [10.0, 50.0, 90.0].contains(&v).then(|| format!("{v}%"));
            let s = Slider::new(&mut self.level, 10.0..=90.0).step(10.0).tick_label(label);
            ui.col(Style::new().w(px(160.0)), |ui| s.show(ui.a11y_label("Level")));
            ui.label(format_args!("{:.0}%", self.level));
          }),

          // A plain slider by its column, the one after it in the window's style.
          "Slider style" => Self::variants(ui, Shown::Plain, |ui| {
            ui.col(Style::new().w(px(160.0)).gap(8.0), |ui| {
              ui.slider_style(&PlainSliderStyle).col(Style::new().w(grow()), |ui| {
                ui.a11y_label("Zoom").slider(&mut self.zoom, 0.0..=200.0);
              });
              ui.a11y_label("Zoom").slider(&mut self.zoom, 0.0..=200.0);
            });
          }),
          "Custom slider style" => Self::variants(ui, Shown::Plain, |ui| {
            /// A capsule filled in the accent up to the value, a notch at each step between its
            /// ends, no knob; faint when disabled.
            struct Meter;

            impl SliderStyle for Meter {
              fn make_body(&self, ui: &mut Ui, c: SliderConfiguration) {
                let t = ui.theme();
                let a = if c.is_enabled() { 1.0 } else { 0.4 };
                let (k, track, fill) =
                  (c.fraction(), alpha(t.accent(), 0.15 * a), alpha(t.accent(), a));
                let notch = alpha(t.bg(), 0.8);
                let notches: Vec<f32> =
                  c.steps().map(|(_, p)| p).filter(|p| *p > 0.0 && *p < 1.0).collect();
                c.root(ui).canvas(Style::new().w(grow()).h(px(8.0)), move |f, r| {
                  f.rect(r, track, 4.0);
                  f.rect(Rect::new(r.x, r.y, r.w * k, r.h), fill, 4.0);
                  for p in &notches {
                    f.rect(Rect::new(r.x + r.w * p - 0.5, r.y, 1.0, r.h), notch, 0.0);
                  }
                });
              }
            }

            let t = ui.theme();
            let s = Slider::new(&mut self.level, 10.0..=90.0).step(10.0);
            s.show(ui.slider_style(&Meter).frame(px(160.0), None).a11y_label("Level"));
            ui.text(format_args!("{:.0}%", self.level), t.muted().nowrap());
          }),

          "Picker" => Self::variants(ui, Shown::Plain, |ui| {
            let p = Picker::new(&mut self.size).options(&SIZES[..1]).divider();
            p.options(&SIZES[1..]).show(ui.a11y_label("Size"));
          }),
          "Segmented picker" => Self::variants(ui, Shown::Plain, |ui| {
            let views = [
              Tag::new(0, "List").count(128),
              Tag::new(1, "Grid").count(12),
              Tag::new(2, "Columns").count(3),
            ];
            ui.picker_style(&SegmentedPickerStyle).picker(&mut self.view, &views);
          }),

          // A column of radio buttons, and a row of them.
          "Radio group" => Self::variants(ui, Shown::Plain, |ui| {
            ui.col(Style::new().gap(12.0), |ui| {
              let radio = ui.picker_style(&RadioGroupPickerStyle).a11y_label("Size");
              radio.picker(&mut self.size, &SIZES);
              let row = ui.picker_style(&RadioGroupPickerStyle).horizontal_radio_group_layout();
              row.a11y_label("Size").picker(&mut self.size, &SIZES);
            });
          }),

          // Pickers inline by their row, the one after it in the window's style.
          "Picker style" => Self::variants(ui, Shown::Plain, |ui| {
            let row = Style::new().gap(10.0).align(Align::Start, Align::Center);
            ui.picker_style(&InlinePickerStyle).row(row, |ui| {
              ui.a11y_label("Size").picker(&mut self.size, &SIZES);
            });
            ui.a11y_label("Size").picker(&mut self.size, &SIZES);
          }),
          "Custom picker style" => Self::variants(ui, Shown::Plain, |ui| {
            /// The options as capsules, the selected one filled with the accent; disabled, dimmed
            /// whole, the accent kept, as AppKit's segments and the theme's keep it.
            struct Chips;

            impl PickerStyle for Chips {
              fn make_body(&self, ui: &mut Ui, mut c: PickerConfiguration) {
                let t = ui.theme();
                let b = c.segments(ui);
                let dim = if c.is_enabled() { 1.0 } else { t.disabled() };
                ui.row(Style::new().gap(4.0).opacity(dim), |ui| {
                  for i in 0..c.len() {
                    let (bg, ink) = match c.selection() == Some(i) {
                      true => (t.accent(), t.on_accent()),
                      false => (alpha(t.accent(), 0.12), t.accent()),
                    };

                    let chip =
                      Style::new().h(px(22.0)).pad_xy(10.0, 0.0).center().radius(11.0).bg(bg);
                    ui.with_id(c.item_id(i)).row(b.pointer(chip), |ui| {
                      ui.text(c.label(i), TextStyle::new(t.font(), ink))
                    });
                  }
                });
              }
            }

            let views = [Tag::new(0, "List"), Tag::new(1, "Grid"), Tag::new(2, "Columns")];
            ui.picker_style(&Chips).picker(&mut self.view, &views);
          }),

          "Text field" => Self::variants(ui, Shown::Plain, |ui| {
            ui.frame(px(200.0), None).text_field(&mut self.name, "Name");
          }),
          // A multi-line field fills the height its parent gives it, or its frame.
          "Multi-line field" => Self::variants(ui, Shown::Plain, |ui| {
            let notes = TextField::new(&mut self.notes, "Notes").axis(Axis::Vertical);
            notes.show(ui.frame(px(200.0), px(60.0)));
          }),

          // A multi-line field checks its spelling unless told not to, a single-line one when told.
          "Spell checking" => Self::variants(ui, Shown::Plain, |ui| {
            ui.col(Style::new().w(px(240.0)).gap(8.0), |ui| {
              let draft = TextField::new(&mut self.draft, "Draft").axis(Axis::Vertical);
              draft.show(ui.frame(None, px(60.0)));
              ui.spell_checking(true).text_field(&mut self.subject, "Subject");
            });
          }),

          // A port that is no number from 1 to 65535: the field edged in red, read with the
          // message.
          "Invalid field" => Self::variants(ui, Shown::Plain, |ui| {
            let error = port_error(&self.listen);
            ui.frame(px(200.0), None).invalid(error).text_field(&mut self.listen, "Port");
          }),

          "Secure field" => Self::variants(ui, Shown::Plain, |ui| {
            ui.frame(px(200.0), None).secure_field(&mut self.key, "Password");
          }),

          // In the click: the gallery's own item asks nothing on macOS; an app whose keyring may
          // be locked (Linux) calls from a thread of its own, the prompt waiting for the user.
          "Keychain" => Self::variants(ui, Shown::Alone, |ui| {
            let (t, item) = (ui.theme(), ("com.example.gallery", "ann"));
            ui.col(Style::new().gap(8.0), |ui| {
              ui.row(Style::new().gap(8.0).align(Align::Start, Align::Center), |ui| {
                ui.frame(px(160.0), None).secure_field(&mut self.key, "Password");
                if ui.button("Save").clicked {
                  self.vault = match keychain::set(item.0, item.1, &self.key) {
                    Ok(()) => "Saved in the keychain".into(),
                    Err(e) => e.to_string(),
                  };
                }

                if ui.button("Read").clicked {
                  self.vault = match keychain::get(item.0, item.1) {
                    Ok(Some(s)) => format!("Read: {}", String::from_utf8_lossy(&s)),
                    Ok(None) => "Nothing stored".into(),
                    Err(e) => e.to_string(),
                  };
                }

                if ui.button("Delete").clicked {
                  self.vault = match keychain::delete(item.0, item.1) {
                    Ok(true) => "Deleted".into(),
                    Ok(false) => "Nothing stored".into(),
                    Err(e) => e.to_string(),
                  };
                }
              });
              ui.text(&self.vault, t.label());
            });
          }),

          "Search field" => Self::variants(ui, Shown::Plain, |ui| {
            ui.frame(px(200.0), None).search_field(&mut self.query, "Search");
          }),

          // Recipients as chips: an address typed up to a comma or Enter, pasted or picked from
          // the suggestions becomes one, shown by the person's name when the gallery knows them.
          "Token field" => Self::variants(ui, Shown::Alone, |ui| {
            // Room under the field for its suggestions, open in the picture.
            ui.col(Style::new().h(px(150.0)), |ui| {
              let rows = people(&self.typing, &self.to);
              TokenField::new(&mut self.to, &mut self.typing, "To", |a: &String| name_of(a))
                .tokenize(address)
                .suggestions(&rows)
                .show(ui.frame(px(300.0), None));
            });
          }),
          "Text input suggestions" => Self::variants(ui, Shown::Alone, |ui| {
            ui.col(Style::new().h(px(150.0)), |ui| {
              let rows = cities(&self.place);
              let city = TextField::new(&mut self.place, "City").suggestions(&rows);
              city.show(ui.frame(px(200.0), None));
            });
          }),

          // A sign and a unit beside the text; a button after it takes its own clicks.
          "Field accessories" => Self::variants(ui, Shown::Plain, |ui| {
            let amount = TextField::new(&mut self.amount, "Amount").leading("$").trailing("USD");
            amount.show(ui.frame(px(160.0), None));
            let mut reset = false;
            let button = |ui: &mut Ui, _: TextStyle| {
              reset = ui.help("Back to 8080").icon_button(Icon::RESET).clicked;
            };
            TextField::new(&mut self.port, "Port").trailing(button).show(ui.frame(px(160.0), None));
            if reset {
              self.port = "8080".into();
            }
          }),

          // Day, month and year in the user's order in a window (ISO in the harness); typed, or
          // stepped by the arrows and the stepper, up to the end of next year.
          "Date picker" => Self::variants(ui, Shown::Plain, |ui| {
            let end = Date::new(2027, 12, 31).unwrap();
            DatePicker::new(&mut self.start).range(..=end).show(ui.a11y_label("Start"));
          }),
          "Date picker style" => Self::variants(ui, Shown::Plain, |ui| {
            ui.date_picker_style(&FieldDatePickerStyle)
              .a11y_label("Start")
              .date_picker(&mut self.start);
          }),

          // A month to pick a day from, as macOS Calendar's: the arrows and Page Up and Down
          // show the months around, today between them, up to the end of next year.
          "Graphical date picker" => Self::variants(ui, Shown::Plain, |ui| {
            let end = Date::new(2027, 12, 31).unwrap();
            let picker = DatePicker::new(&mut self.start).range(..=end);
            picker.show(ui.date_picker_style(&GraphicalDatePickerStyle).a11y_label("Start"));
          }),

          // A message field and its emoji button where the OS has a picker; a button takes
          // focus by Tab only, so a click leaves it on the field.
          "Character palette" => Self::variants(ui, Shown::Plain, |ui| {
            ui.frame(px(200.0), None).text_field(&mut self.message, "Message");
            if character_palette::available().is_ok() && ui.icon_button(Icon::SMILE).clicked {
              ui.character_palette();
            }
          }),

          // Two fields plain by their column, the one after it in the window's style.
          "Text field style" => Self::variants(ui, Shown::Plain, |ui| {
            let col = Style::new().w(px(120.0)).gap(6.0);
            ui.text_field_style(&PlainTextFieldStyle).col(col, |ui| {
              ui.text_field(&mut self.name, "Name");
              ui.text_field(&mut self.city, "City");
            });
            ui.frame(px(160.0), None).text_field(&mut self.email, "E-mail");
          }),
          "Custom text field style" => Self::variants(ui, Shown::Plain, |ui| {
            /// The theme field's text over a line, the accent's while focused, its invalid colour
            /// while invalid, which rings nothing else.
            struct Underline;

            impl TextFieldStyle for Underline {
              fn make_body(&self, ui: &mut Ui, mut c: TextFieldConfiguration) {
                let (t, f) = (ui.theme(), ui.theme().field());
                let line = match (c.is_invalid(), c.is_focused()) {
                  (true, _) => f.get_invalid(),
                  (false, true) => t.accent(),
                  (false, false) => t.line(),
                };

                let s = Style::new().w(grow()).h(px(24.0)).pad_xy(2.0, 0.0);
                let s = s.borders([0.0, 0.0, 1.0, 0.0], line).align(Align::Start, Align::Center);
                let s = s.focusable_quiet().scroll(c.axis().into());
                let s = if c.is_enabled() { s } else { s.opacity(t.disabled()) };
                let text = FieldStyle::new(f.get_text()).placeholder(f.get_placeholder());
                ui.row(s, |ui| c.text(ui, &text.caret(t.accent())));
              }
            }

            let w = px(200.0);
            ui.text_field_style(&Underline).frame(w, None).text_field(&mut self.city, "City");
            let error = port_error(&self.listen);
            let field = ui.text_field_style(&Underline).frame(w, None).invalid(error);
            field.text_field(&mut self.listen, "Port");
            // A search in it too, told it is one: the field puts its magnifier and ⊗.
            ui.text_field_style(&Underline).frame(w, None).search_field(&mut self.query, "Search");
          }),

          "Progress" => Self::variants(ui, Shown::Plain, |ui| {
            ui.frame(px(150.0), None).progress(Some(0.42));
            ui.frame(px(150.0), None).progress(None);
          }),

          // The screen kept on while the switch is, as a video player keeps it.
          "Activity" => Self::variants(ui, Shown::Plain, |ui| {
            if ui.toggle(&mut self.playing, "Keep the display on").changed {
              let display = ActivityOptions::IDLE_DISPLAY_SLEEP_DISABLED;
              self.awake = self.playing.then(|| activity::begin(display, "Playing a video"));
            }
          }),

          "Spinner" => Self::variants(ui, Shown::Sized, |ui| {
            ui.spinner();
          }),
          "Badge" => Self::variants(ui, Shown::Sized, |ui| {
            ui.badge(128, Tone::Neutral);
            ui.badge("New", Tone::Accent);
            ui.badge("+5", Tone::Success);
            ui.badge("-4", Tone::Danger);
            ui.badge("Conflict", Tone::Warning);
          }),

          "Hotkey recorder" => Self::variants(ui, Shown::Plain, |ui| {
            ui.hotkey_recorder(&mut self.hotkey);
            // The ⊗ that clears one, which the plates themes leave to a reset button.
            let t = ui.theme();
            ui.set_theme(t.with_hotkey_recorder_clear(true));
            ui.hotkey_recorder(&mut self.hotkey);
            ui.set_theme(t);
          }),

          // A round button the app draws on a button's behaviour: Tab focuses it, the hand over it.
          "Control behavior" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let id = ui.take_id();
            let b = ui.button_behavior(id);
            let fill = match (b.pressed, b.hovered) {
              (true, _) => t.accent_hover(),
              (_, true) => mix(t.accent(), t.accent_hover(), 0.5),
              _ => t.accent(),
            };

            let (fill, mark) = match b.disabled {
              true => (alpha(fill, t.disabled()), alpha([1.0; 4], t.disabled())),
              false => (fill, [1.0; 4]),
            };

            let ring = if b.focused { t.focus() } else { [0.0; 4] };
            let s = Style::new().w(px(28.0)).h(px(28.0));

            ui.control(&b).canvas(s, move |f, r| {
              f.quad(Quad::new(r, fill).radius(14.0).border(2.0, ring));
              Icon::PLAY.draw(f, Rect::new(r.x + 7.0, r.y + 7.0, 14.0, 14.0), mark);
            });
          }),

          "Help marks" => Self::variants(ui, Shown::Plain, |ui| {
            ui.help("An ⓘ explains what one line can't").info_button();
            ui.help("A warning tells what is wrong").warning_button();
            ui.help("Opens the page's help").help_button();
          }),
          _ => unreachable!("{name} is not a control block"),
        }
      }
    }
  }
  mod form {
    //! The form blocks, built live in the form's look on its ground: a section, rows (a composed
    //! label, a tile, a footer), a disclosure, a pane's footer, the toolbar's tabs and an About
    //! pane of the app's version and credits, the OS's and the folders.

    use std::path::PathBuf;

    use nimbo::{
      AppInfo, ControlSize, Credit, FormRow, FormStyle, Icon, LinePattern, Localized, Section,
      Slider, Style, Tag, TextStyle, Tone, TruncationMode, Ui, grow, os, paths, px,
    };

    use super::super::port_error;
    use super::{Gallery, Shown};

    impl Gallery {
      /// A form block in the form's look, on its ground.
      pub(super) fn form(&mut self, ui: &mut Ui, name: &str) {
        match name {
          "Section" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            ui.col(form, |ui| {
              let head = |ui: &mut Ui, s: TextStyle| {
                ui.text("Storage", s);
                ui.spacer();
                ui.text("640 MB used", fs.note());
              };
              let section = Section::new(head).footer("Kept until you clear it.");
              ui.form_section(&fs, section, |ui| {
                ui.form_row(&fs, FormRow::new("Keep the history"), |ui| ui.toggle(&mut self.on, ()))
              });
            });
          }),

          "Group box" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let page = Style::new().w(px(420.0)).pad(10.0).radius(12.0).bg(fs.bg());
            ui.row(page.gap(fs.gap()), |ui| {
              let figure = TextStyle::new(ui.theme().bold().size(20.0), ui.theme().text());
              ui.group_box(&fs, "Screen time", |ui| {
                ui.text("7h 42m", figure);
                ui.text("over 6 days", fs.note());
              });
              ui.group_box(&fs, "Most used", |ui| {
                ui.text("Notes", figure);
                ui.text("2h 10m", fs.note());
              });
            });
          }),

          "Form row" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            ui.col(form, |ui| {
              ui.form_section(&fs, "", |ui| {
                let row =
                  FormRow::new("Open at login").caption("Starts with your Mac, in the menu bar.");
                ui.form_row(&fs, row, |ui| ui.toggle(&mut self.on, ()))
              });
            });
          }),

          "Composed label" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            let label = |ui: &mut Ui, s: TextStyle| {
              ui.text("gigaam-v3", s.line_limit(1));
              let ui = ui.help("Best in Russian").control_size(ControlSize::Small);
              ui.badge("Recommended", Tone::Accent);
            };

            let caption = |ui: &mut Ui, s: TextStyle| {
              ui.row(Style::new().w(grow()), |ui| {
                ui.help("Errors per 100 words").text("WER 4.7%", s.underline(LinePattern::Dot));
                ui.text(" · 274 MB", s);
              });
            };
            ui.col(form, |ui| {
              ui.form_section(&fs, "", |ui| {
                ui.form_row(&fs, FormRow::new(label).caption(caption), |ui| ui.button("Use"))
              });
            });
          }),

          "Row tile" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            ui.col(form, |ui| {
              ui.form_section(&fs, "", |ui| {
                let row = FormRow::new("Data folder").caption("~/Library/Application Support");
                ui.form_row(&fs, row.tile(Icon::FOLDER), |ui| ui.button("Show"))
              });
            });
          }),

          // The invalid field's port again: its message under the field, the row growing for it.
          "Invalid row" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            let error = port_error(&self.listen);
            ui.col(form, |ui| {
              ui.form_section(&fs, "", |ui| {
                let row = FormRow::new("Port").caption("Where the server listens.");
                ui.invalid(error).form_row(&fs, row, |ui| {
                  ui.frame(px(100.0), None).text_field(&mut self.listen, "")
                })
              });
            });
          }),

          "Row footer" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            let (name, off) = (format!("Turn off below {:.0}%", self.level), !self.on);
            let footer = |ui: &mut Ui, _: TextStyle| {
              let label = |v: f32| [10.0, 50.0, 90.0].contains(&v).then(|| format!("{v}%"));
              let s = Slider::new(&mut self.level, 10.0..=90.0).step(10.0).tick_label(label);
              s.show(ui.disabled(off).a11y_label("Level"));
            };

            ui.col(form, |ui| {
              ui.form_section(&fs, "", |ui| {
                let row = FormRow::new(&name).caption("Only on battery.").footer(footer);
                ui.form_row(&fs, row, |ui| ui.toggle(&mut self.on, ()))
              });
            });
          }),

          "Disclosure" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            ui.col(form, |ui| {
              ui.form_section(&fs, "", |ui| {
                let row = FormRow::new("Other models").caption("2 more");
                ui.form_disclosure(&fs, row, |ui| {
                  ui.form_row(&fs, FormRow::new("whisper-tiny"), |_| {})
                })
              });
            });
          }),

          "Toolbar tabs" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            let tabs =
              [Tag::new(0, "General").icon(Icon::GEAR), Tag::new(1, "About").icon(Icon::INFO)];
            ui.col(form, |ui| ui.toolbar_tabs(&fs, &mut self.tab, &tabs));
          }),
          "Footer" => Self::variants(ui, Shown::Plain, |ui| {
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            ui.col(form, |ui| {
              ui.form_section(&fs, "History", |ui| {
                ui.form_row(&fs, FormRow::new("Keep the history"), |ui| ui.toggle(&mut self.on, ()))
              });
              ui.help("Help on these settings").form_footer(&fs, |ui| _ = ui.button("Reset All…"));
            });
          }),

          // The app's version, credits and the OS's, then the user's folders and the app's as
          // the user reads them; a folder not on disk is "None".
          "About" => Self::variants(ui, Shown::Alone, |ui| {
            // What the About window thanks, a paragraph and the names in it that link; one
            // translated would be `t!("Settings saved by serde.")`.
            const CREDITS: [Credit; 1] = [Credit::new(
              Localized::new("Settings saved by serde."),
              &[("serde", "https://serde.rs")],
            )];
            const APP: AppInfo = AppInfo::new("com.example.gallery", "Gallery")
              .version(env!("CARGO_PKG_VERSION"))
              .credits(&CREDITS);
            let fs = FormStyle::plates(&ui.theme());
            let form = Style::new().w(grow()).gap(10.0).pad(10.0).radius(12.0).bg(fs.bg());
            let value = fs.note().truncation(TruncationMode::Middle);

            let shown = |p: Option<PathBuf>| p.map_or("None".into(), |p| paths::display(&p));
            let user = [
              ("Documents", shown(paths::documents())),
              ("Desktop", shown(paths::desktop())),
              ("Downloads", shown(paths::downloads())),
              ("Pictures", shown(paths::pictures())),
              ("Music", shown(paths::music())),
              ("Videos", shown(paths::videos())),
            ];

            let id = APP.id();
            let own = [
              ("Data", paths::data_dir(id)),
              ("Settings", paths::config_dir(id)),
              ("Cache", paths::cache_dir(id)),
              ("Logs", paths::logs_dir(id)),
              ("Temporary", paths::temp_dir()),
            ];
            let own = own.map(|(name, p)| (name, paths::display(&p)));

            ui.col(form, |ui| {
              ui.form_section(&fs, APP.name(), |ui| {
                let version = APP.get_version().unwrap_or("None");
                ui.form_row(&fs, FormRow::new("Version"), |ui| ui.text(version, value));
                ui.form_row(&fs, FormRow::new("System"), |ui| ui.text(os::pretty_name(), value));
                let os_version = os::version().unwrap_or("None");
                ui.form_row(&fs, FormRow::new(os::name()), |ui| ui.text(os_version, value));
                for c in APP.get_credits() {
                  ui.form_row(&fs, FormRow::new("Credits"), |ui| ui.text(c.text.as_str(), value));
                }
              });
              ui.form_section(&fs, "Folders", |ui| {
                for (name, path) in user.iter().chain(&own) {
                  ui.form_row(&fs, FormRow::new(*name), |ui| ui.text(path, value));
                }
              });
            });
          }),
          _ => unreachable!("{name} is not a form block"),
        }
      }
    }
  }
  mod layout {
    //! The layout blocks, built live: a row and a column in their alignments, a grid, spacers,
    //! dividers, a scroll view, its anchor, a row scrolled to and margins, and an overlay.

    use nimbo::{
      Align, Axes, ContentMarginPlacement, Float, Id, Style, TextStyle, Ui, UnitPoint, alpha, grow,
      pct, px,
    };

    use super::{Gallery, Shown};

    impl Gallery {
      /// The live layout block `name`.
      pub(super) fn layout(&mut self, ui: &mut Ui, name: &str) {
        match name {
          // Boxes of three heights, 8 apart, in a row of each vertical alignment.
          "Row" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            for y in [Align::Start, Align::Center, Align::End] {
              ui.col(Style::new().gap(6.0).align(Align::Center, Align::Start), |ui| {
                let row = Style::new().gap(8.0).align(Align::Start, y).pad(8.0).radius(8.0);
                ui.row(row.border(1.0, t.line()).bg(t.panel()), |ui| {
                  for h in [16.0, 40.0, 28.0] {
                    ui.el(Style::new().w(px(24.0)).h(px(h)).radius(5.0).bg(t.accent()));
                  }
                });
                ui.text(format_args!("{y:?}"), t.muted());
              });
            }
          }),

          // Bars of three widths, 6 apart, in a column of each horizontal alignment.
          "Column" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            for x in [Align::Start, Align::Center, Align::End] {
              ui.col(Style::new().gap(6.0).align(Align::Center, Align::Start), |ui| {
                let col = Style::new().gap(6.0).align(x, Align::Start).pad(8.0).radius(8.0);
                ui.col(col.border(1.0, t.line()).bg(t.panel()), |ui| {
                  for w in [40.0, 88.0, 64.0] {
                    ui.el(Style::new().w(px(w)).h(px(14.0)).radius(4.0).bg(t.accent()));
                  }
                });
                ui.text(format_args!("{x:?}"), t.muted());
              });
            }
          }),

          // A keypad: keys fill their cells, 6 apart both ways; the 0 spans two columns.
          "Grid" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let key = Style::new().w(grow()).h(px(32.0)).center().radius(6.0).bg(t.raised());
            ui.grid(3, Style::new().w(px(132.0)).gap(6.0), |ui| {
              for k in ["7", "8", "9", "4", "5", "6", "1", "2", "3"] {
                ui.row(key, |ui| ui.text(k, t.label()));
              }

              ui.span(2).row(key, |ui| ui.text("0", t.label()));
              ui.row(key, |ui| ui.text(".", t.label()));
            });
          }),

          // One spacer pushes the button to the bar's end; one at each side centre the text.
          "Spacer" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let bar = Style::new().w(px(300.0)).h(px(40.0)).pad_xy(12.0, 0.0).gap(8.0);
            let bar = bar.align(Align::Start, Align::Center).radius(8.0).border(1.0, t.line());
            let bar = bar.bg(t.panel());
            ui.col(Style::new().gap(8.0), |ui| {
              ui.row(bar, |ui| {
                ui.text("Notes", t.label());
                ui.spacer();
                ui.button("Share");
              });

              ui.row(bar, |ui| {
                ui.spacer();
                ui.text("In the middle", t.label());
                ui.spacer();
              });
            });
          }),

          // A line down a row, between its items, and across a column.
          "Divider" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let panel = Style::new().pad(10.0).radius(8.0).border(1.0, t.line()).bg(t.panel());
            ui.row(panel.h(px(44.0)).gap(10.0).align(Align::Start, Align::Center), |ui| {
              ui.text("Cut", t.label());
              ui.divider();
              ui.text("Copy", t.label());
              ui.divider();
              ui.text("Paste", t.label());
            });

            ui.col(panel.w(px(160.0)).gap(8.0), |ui| {
              ui.text("Wi-Fi", t.label());
              ui.divider();
              ui.text("Bluetooth", t.label());
              ui.divider();
              ui.text("Network", t.label());
            });
          }),

          // Four of twenty lines in view, 24 points each inside a border of 1.
          "Scroll view" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let area = Style::new().w(px(200.0)).h(px(98.0)).radius(8.0).border(1.0, t.line());
            ui.scroll_area(area.bg(t.panel()).scroll(Axes::VERTICAL), |ui| {
              for i in 1..=20 {
                let line = Style::new().w(grow()).h(px(24.0)).pad_xy(10.0, 0.0);
                ui.row(line.align(Align::Start, Align::Center), |ui| {
                  ui.text(format_args!("Line {i}"), t.label())
                });
              }
            });
          }),

          // A chat: it opens at the newest message, and stays there as messages come.
          "Scroll anchor" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let area = Style::new().w(px(260.0)).h(px(134.0)).pad(8.0).gap(6.0).radius(8.0);
            let area = area.border(1.0, t.line()).bg(t.panel());
            ui.default_scroll_anchor(UnitPoint::BOTTOM).scroll_area(area, |ui| {
              for i in 1..=12 {
                let mine = i % 2 == 0;
                let (side, bg, ink) = match mine {
                  true => (Align::End, t.accent(), t.on_accent()),
                  false => (Align::Start, t.raised(), t.text()),
                };

                let bubble = Style::new().pad_xy(10.0, 5.0).radius(12.0).bg(bg);
                ui.row(Style::new().w(grow()).align(side, Align::Start), |ui| {
                  let text = TextStyle::new(t.font(), ink);
                  ui.row(bubble, |ui| ui.text(format_args!("Message {i}"), text));
                });
              }
            });
          }),

          // Row 42 of a thousand sent to the top, the middle or the bottom, 24 points each, inset 4
          // inside a border of 1.
          "Scroll to" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let rows = Id::of("scroll to rows");
            ui.col(Style::new().gap(8.0), |ui| {
              ui.row(Style::new().gap(6.0), |ui| {
                let anchors = [
                  ("Top", UnitPoint::TOP),
                  ("Middle", UnitPoint::CENTER),
                  ("Bottom", UnitPoint::BOTTOM),
                ];
                for (name, at) in anchors {
                  if ui.button(name).clicked {
                    ui.reveal_item(rows, 41, Some(at));
                  }
                }
              });

              let area = Style::new().w(px(200.0)).h(px(122.0)).radius(8.0).border(1.0, t.line());
              let row = |ui: &mut Ui, i: usize| {
                let s = Style::new().w(grow()).h(px(24.0)).pad_xy(10.0, 0.0);
                let s = if i == 41 { s.radius(5.0).bg(alpha(t.accent(), 0.18)) } else { s };
                ui.row(s.align(Align::Start, Align::Center), |ui| {
                  ui.text(format_args!("Row {}", i + 1), t.label())
                });
              };
              ui.scroll_area(area.bg(t.panel()), |ui| {
                ui.with_id(rows).lazy_col(Style::new().w(grow()).pad_xy(4.0, 4.0), 1000, |i| i, row)
              });
            });
          }),

          "Content margins" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let area = Style::new().w(px(260.0)).h(px(110.0)).pad_xy(8.0, 0.0);
            let area = area.border(1.0, t.line()).bg(t.panel());
            let ui = ui.content_margins([28.0, 0.0, 8.0, 0.0], ContentMarginPlacement::Automatic);
            ui.scroll_area(area, |ui| {
              for i in 1..=8 {
                ui.text(format_args!("Line {i}"), t.label());
              }

              let head = Style::new().w(pct(100.0)).h(px(28.0)).pad_xy(8.0, 0.0);
              let head =
                head.align(Align::Start, Align::Center).border(1.0, t.line()).bg(t.raised());
              ui.float(Float::parent()).row(head, |ui| ui.text("Header", t.section()));
            });
          }),

          "Overlay" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let card = Style::new().w(px(80.0)).h(px(48.0)).radius(6.0).bg(t.raised());
            ui.row(card, |ui| {
              let at = UnitPoint::TOP_TRAILING;
              let dot = Style::new().w(px(12.0)).h(px(12.0)).radius(6.0).bg(t.accent());
              ui.float(Float::parent().attach(at).anchor(at).offset(-4.0, 4.0)).el(dot);
            });
          }),
          // A container's own box: its size by axis, padding, corners, border and fill.
          "Box" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let s = Style::new().w(px(180.0)).h(px(32.0)).pad_xy(12.0, 0.0);
            let s = s.align(Align::Start, Align::Center).radius(8.0);
            ui.row(s.border(1.0, t.line()).bg(t.raised()), |ui| ui.text("Inbox", t.label()));
          }),
          _ => unreachable!("{name} is not a layout block"),
        }
      }
    }
  }
  mod list {
    //! The list blocks, built live: a list, its styles and one of the gallery's own, rows of the
    //! app's own over the list's behaviour, and sections.

    use nimbo::{
      Align, Id, InsetGroupedListStyle, List, ListConfiguration, ListRows, ListStyle,
      PlainListStyle, Row, Style, TextStyle, Ui, alpha, grow, px,
    };

    use super::super::CREW;
    use super::{Gallery, Shown};

    impl Gallery {
      /// The live list block `name`.
      pub(super) fn list(&mut self, ui: &mut Ui, name: &str) {
        match name {
          "List" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let list = List::new(40, 22.0).multi().selection(&mut self.rows);
            let list = list.style(Style::new().w(px(220.0)).h(px(88.0)));
            list.show(ui, |ui, row| ui.text(format_args!("Row {}", row.index + 1), t.label()));
          }),

          // Plain, the app draws the selection: its text in the accent. The same rows in the
          // window's inset style beside it.
          "List style" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let frame = Style::new().w(px(160.0)).h(px(88.0));
            let text = |row: Row| match row.selected {
              true => TextStyle::new(t.font(), t.accent()),
              false => t.label(),
            };
            let [plain_rows, rows] = &mut self.styled_rows;
            let plain = List::new(40, 22.0).style(frame).selection(plain_rows);
            plain.show(ui.list_style(&PlainListStyle), |ui, row| {
              ui.text(format_args!("Row {}", row.index + 1), text(row));
            });

            let inset = List::new(40, 22.0).style(frame).selection(rows);
            inset.show(ui, |ui, row| ui.text(format_args!("Row {}", row.index + 1), t.label()));
          }),
          "Custom list style" => Self::variants(ui, Shown::Plain, |ui| {
            /// On a rounded panel, every other row tinted, the selected one a rounded tile of the
            /// accent, fainter while the list is not focused; faded when disabled.
            struct Stripes;

            impl ListStyle for Stripes {
              fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: ListConfiguration<'_, 'a>) {
                let t = ui.theme();
                let frame = c.frame().radius(8.0).bg(t.panel());
                let frame = if c.is_enabled() { frame } else { frame.opacity(t.disabled()) };
                ui.scroll_area(frame, |ui| {
                  c.rows(ui, |ui, mut r| {
                    let fill = match (r.is_selected(), r.index() % 2) {
                      (true, _) => alpha(t.accent(), if r.is_focused() { 0.35 } else { 0.15 }),
                      (false, 1) => alpha(t.text(), 0.04),
                      _ => [0.0; 4],
                    };

                    ui.row(r.frame().radius(6.0).bg(fill), |ui| r.content(ui));
                  })
                });
              }
            }

            let t = ui.theme();
            // Padded in the list's box, where its keys scroll the rows to: four whole rows.
            let list = List::new(40, 24.0).style(Style::new().w(px(220.0)).h(px(104.0)).pad(4.0));
            let list = list.selection(&mut self.styled_rows[1]);
            let ui = ui.list_style(&Stripes);
            list.show(ui, |ui, row| ui.text(format_args!("Row {}", row.index + 1), t.label()));
          }),

          // Rows of its own over the list's behaviour: the selected one filled with the accent.
          "List behavior" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let (id, key) = (Id::of("own list"), |i: usize| i);
            let b = ui.list_behavior(id, ListRows::new(40, 22.0), &mut self.own_rows, &key);
            let sel = b.selection();

            // The box's focus and the rows built in view, their ids the list's.
            let style = Style::new().w(px(220.0)).h(px(96.0)).pad(4.0).radius(8.0).bg(t.panel());
            let style = b.style(style);
            ui.with_id(id).scroll_area(style, |ui| {
              ui.list_rows(&b, |ui, i, k| {
                let on = sel.contains(&k);
                let row = Style::new().w(grow()).h(px(22.0)).pad_xy(8.0, 0.0).radius(5.0);
                let fill = if on { t.accent() } else { [0.0; 4] };
                let row = row.align(Align::Start, Align::Center).bg(fill);
                let text = TextStyle::new(t.font(), if on { t.on_accent() } else { t.text() });
                ui.with_id(id.key(("row", k)))
                  .row(row, |ui| ui.text(format_args!("Row {}", i + 1), text));
              });
            });
          }),

          // Keyed by the app's own ids, a field following the one selected, by a click, the keys
          // or the app.
          "List selection" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let key = |i: usize| CREW[i].0;
            let list = List::new(CREW.len(), 22.0).key(&key).selection(&mut self.crew);
            let list = list.style(Style::new().w(px(160.0)).h(px(88.0)));
            if list.show(ui, |ui, row| ui.text(CREW[row.index].1, t.label())).changed {
              let picked = self.crew.selected().and_then(|&id| CREW.iter().find(|c| c.0 == id));
              self.crew_name = picked.map_or(String::new(), |c| c.1.into());
            }

            ui.frame(px(160.0), None).text_field(&mut self.crew_name, "Name");
          }),

          "List sections" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let head = |ui: &mut Ui, g: usize| ui.text(["Today", "Yesterday"][g], t.section());
            let list = List::new(6, 30.0).sections(&[0, 3], 24.0, &head).selection(&mut self.rows);
            let list = list.style(Style::new().w(px(320.0)).h(px(290.0)));
            let ui = ui.list_style(&InsetGroupedListStyle);
            list
              .show(ui, |ui, row| ui.text(format_args!("Dictation {}", row.index + 1), t.label()));
          }),
          _ => unreachable!("{name} is not a list block"),
        }
      }
    }
  }
  mod modifiers {
    //! The modifier blocks, built live: disabled, control size, accessibility, keymaps, the
    //! environment, a setting kept between launches, groups, identity, focus and the pointer,
    //! widget parts, frame requests and the theme.

    use std::f32::consts::TAU;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;
    use std::time::Duration;

    use nimbo::a11y::{AccessibilityNotification, AccessibilityTraits, LabeledPairRole};
    use nimbo::defaults::AppStorage;
    use nimbo::system::{self, Change, Display};
    use nimbo::{
      Align, Binding, CheckboxToggleStyle, Color, Command, Cursor, Enabled, EnvironmentValue, Icon,
      Id, Point, Shortcut, Style, Tone, Transfer, Ui, px,
    };

    use super::super::SUNSET_PNG;
    use super::{Gallery, Shown};

    /// The system's changes the gallery watches, which its blocks show.
    pub const WATCHED: [Change; 5] =
      [Change::Sleep, Change::Wake, Change::ScreenLock, Change::Network, Change::Displays];
    /// The changes the block lists, the last ones.
    pub const LOG: usize = 8;

    /// What the system's changes told: the states read again after each, and the last few with
    /// when they came, by the window's clock.
    pub struct Watched {
      pub locked: Option<bool>,
      pub online: Option<bool>,
      /// When each came, and what it said: the kind, or its state read again.
      pub log: Vec<(Duration, &'static str)>,
      /// How a state is read again: [system::screen_locked] and [system::online]; a fake in tests.
      pub read: fn(Change) -> Option<bool>,
      /// The displays block's, read again on each [Change::Displays].
      pub displays: Vec<Display>,
      /// How they are read: [system::displays]; a fake in tests.
      pub list: fn() -> Vec<Display>,
    }

    impl Default for Watched {
      fn default() -> Self {
        let (displays, list) = (Vec::new(), system::displays);
        Self { locked: None, online: None, log: Vec::new(), read, displays, list }
      }
    }

    impl Watched {
      /// Both states and the displays read, as watching starts.
      pub fn read_all(&mut self) {
        self.locked = (self.read)(Change::ScreenLock);
        self.online = (self.read)(Change::Network);
        self.displays = (self.list)();
      }

      /// `change` came `at`: its state read again, and it logged.
      pub fn saw(&mut self, change: Change, at: Duration) {
        let said = match change {
          Change::ScreenLock => {
            self.locked = (self.read)(change);
            if self.locked == Some(true) { "Locked" } else { "Unlocked" }
          }

          Change::Network => {
            self.online = (self.read)(change);
            if self.online == Some(false) { "Offline" } else { "Online" }
          }
          Change::Sleep => "Sleep",
          Change::Wake => "Wake",
          Change::Displays => {
            self.displays = (self.list)();
            "Displays"
          }
          _ => "Other",
        };

        self.log.push((at, said));
        let over = self.log.len().saturating_sub(LOG);
        self.log.drain(..over);
      }
    }

    /// The system's own answer for a state's kind.
    fn read(change: Change) -> Option<bool> {
      match change {
        Change::ScreenLock => Some(system::screen_locked()),
        Change::Network => Some(system::online()),
        _ => None,
      }
    }

    /// A state as the block says it.
    fn yes(v: Option<bool>) -> &'static str {
      match v {
        Some(true) => "yes",
        Some(false) => "no",
        None => "not read",
      }
    }

    impl Gallery {
      /// The live modifier block `name`.
      pub(super) fn modifiers(&mut self, ui: &mut Ui, name: &str) {
        match name {
          "Disabled" => Self::variants(ui, Shown::Plain, |ui| {
            ui.button("Save");
            ui.toggle(&mut self.on, ());
          }),
          "Control size" => Self::variants(ui, Shown::Sized, |ui| {
            ui.button("Save");
            ui.toggle(&mut self.on, ());
            ui.badge("Beta", Tone::Neutral);
          }),

          // A label at its least width; a field and a slider as wide as their frames, the slider
          // under its least (160); a field that grows up to its most.
          "Frame" => Self::variants(ui, Shown::Plain, |ui| {
            ui.min_frame(64.0, None).label("Celsius");
            ui.frame(px(90.0), None).a11y_label("Celsius").text_field(&mut self.celsius, "");
            ui.frame(px(120.0), None).a11y_label("Zoom").slider(&mut self.zoom, 0.0..=200.0);
            ui.max_frame(80.0, None).text_field(&mut self.name, "Name");
          }),
          "Accessibility label" => Self::variants(ui, Shown::Plain, |ui| {
            ui.a11y_label("Reset").icon_button(Icon::RESET);
          }),

          // A box that counts ⌘K while it has focus: a click or Tab gives it.
          "Keyboard shortcut" => Self::variants(ui, Shown::Alone, |ui| {
            const KEYS: &[Binding] =
              &[Binding::new(Shortcut::char('k').cmd(), Command::Action("count"))];
            let t = ui.theme();
            let id = ui.take_id();
            if ui.command(id) == Some(Command::Action("count")) {
              self.counted += 1;
            }

            let keys = Shortcut::char('k').cmd().label();
            let s = Style::new().h(px(28.0)).pad_xy(10.0, 0.0).center().radius(6.0);
            ui.keymap(KEYS).with_id(id).row(s.bg(t.raised()).focusable(), |ui| {
              ui.text(format_args!("{keys} pressed: {}", self.counted), t.label())
            });
          }),

          // Swatches that take their colour from the environment, put for the row of the last two.
          "Environment" => Self::variants(ui, Shown::Alone, |ui| {
            /// The tint of the swatches built while it is there, the theme's raised colour by
            /// default.
            #[derive(Clone, Copy)]
            struct Tint(Color);

            impl EnvironmentValue for Tint {
              fn default_value(ui: &Ui) -> Self {
                Self(ui.theme().raised())
              }
            }

            let t = ui.theme();
            let tile = |ui: &mut Ui| {
              let tint = ui.environment_value::<Tint>().0;
              ui.el(Style::new().w(px(28.0)).h(px(28.0)).radius(6.0).bg(tint));
            };
            tile(ui);
            let row = Style::new().gap(10.0).align(Align::Start, Align::Center);
            ui.environment(Tint(t.success())).row(row, |ui| (0..2).for_each(|_| tile(ui)));
          }),

          // A switch and a check box bound to one setting, kept between launches: a click on one
          // flips both.
          "App storage" => Self::variants(ui, Shown::Alone, |ui| {
            const WRAP: AppStorage<bool> = AppStorage::new("wrap", true);
            ui.app_storage(&WRAP, |ui, on| ui.toggle(on, "Wrap lines"));
            ui.app_storage(&WRAP, |ui, on| {
              ui.toggle_style(&CheckboxToggleStyle).toggle(on, "The same setting")
            });
          }),

          // Two widgets side by side disabled as one, the button after them enabled.
          "Group" => Self::variants(ui, Shown::Alone, |ui| {
            ui.disabled(true).group(|ui| {
              ui.button("Save");
              ui.toggle(&mut self.on, ());
            });
            ui.button("Open");
          }),

          // Tiles named by their item, each counting its clicks in state kept by that id: rotated,
          // a tile keeps its count. The count is a part named off the tile that leaves it the
          // click.
          "Identity" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            for name in self.tiles {
              let id = Id::of("identity").key(name);
              if ui.clicked(id) {
                *ui.state::<u32>(id) += 1;
              }

              let clicks = *ui.state::<u32>(id);
              let tile = Style::new().h(px(28.0)).pad_xy(10.0, 0.0).gap(6.0).center().radius(6.0);
              let tile = tile.border(1.0, t.line()).bg(t.bg());
              ui.with_id(id).pointer_style(Cursor::Pointer).row(tile, |ui| {
                ui.text(name, t.label());
                ui.with_id(id.key("clicks")).allows_hit_testing(false).text(clicks, t.muted());
              });
            }

            if ui.button("Rotate").clicked {
              self.tiles.rotate_left(1);
            }
          }),

          // A tile Tab focuses, ringed then, with the hand over it; one Tab passes by.
          "Focus and pointer" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let id = Id::of("focus and pointer");
            let tile =
              Style::new().h(px(28.0)).pad_xy(10.0, 0.0).center().radius(6.0).bg(t.raised());
            ui.with_id(id)
              .focusable(true)
              .pointer_style(Cursor::Pointer)
              .row(tile, |ui| ui.text("Tab stops here, the hand over it", t.label()));
            ui.with_id(id.key("not"))
              .focusable(false)
              .row(tile.focusable(), |ui| ui.text("Tab passes by", t.label()));
          }),

          // A field that hides the pointer as a key types into it, as the OS's fields do, an area
          // it hides over and a button that hides it until the mouse moves.
          "Pointer visibility" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            ui.frame(px(150.0), None).text_field(&mut self.typed, "Type here");
            let area = Style::new().h(px(28.0)).pad_xy(10.0, 0.0).center().radius(6.0);
            let area = area.border(1.0, t.line()).bg(t.bg());
            ui.pointer_style(Cursor::Hidden).row(area, |ui| ui.text("Hidden over this", t.label()));
            if ui.button("Hide pointer").clicked {
              ui.hide_pointer_until_mouse_moves();
            }
          }),

          // A part enabled in a disabled container, with the tip the widget was given.
          "Widget parts" => Self::variants(ui, Shown::Plain, |ui| {
            ui.button("Save");
            let tip = ui.help("Always enabled").take_help();
            if let Some(tip) = &tip {
              ui.help(tip);
            }

            ui.environment(Enabled(true)).button("Undo");
          }),

          // A wave drawn where it is at the time of the frame, and that time: it moves every frame.
          "Frame request" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            ui.request_frame();
            let now = ui.now().as_secs_f32();
            let (ink, axis) = (t.accent(), t.line());
            ui.canvas(Style::new().w(px(160.0)).h(px(28.0)), move |f, r| {
              let mid = r.y + r.h / 2.0;
              f.line(Point::new(r.x, mid), Point::new(r.x + r.w, mid), 1.0, axis);
              let at = |i: usize| {
                let k = i as f32 / 64.0;
                Point::new(r.x + k * r.w, mid - 0.4 * r.h * ((2.0 * k - now) * TAU).sin())
              };
              f.polyline(&(0..=64).map(at).collect::<Vec<_>>(), 2.0, ink);
            });
            ui.text(format_args!("{now:.2} s"), t.muted().nowrap());
          }),

          // Seconds counted while the switch is on, a frame a second: each told to one pass of
          // the view, the time it was off not counted.
          "Timer" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            if self.counting {
              self.seconds += ui.timer(Id::of("seconds"), Duration::from_secs(1));
            }

            ui.toggle(&mut self.counting, "Count");
            ui.text(format_args!("{} s", self.seconds), t.label().nowrap());
          }),

          // The slider named by the text before it; the badge by its own text.
          "Accessibility pair" => Self::variants(ui, Shown::Plain, |ui| {
            let pair = Id::of("volume");
            ui.a11y_labeled_pair(LabeledPairRole::Label, pair, |ui| ui.label("Volume"));
            ui.a11y_labeled_pair(LabeledPairRole::Content, pair, |ui| {
              ui.frame(px(160.0), None).slider(&mut self.level, 0.0..=100.0);
            });
            ui.badge("New", Tone::Accent);
          }),

          // A reader says "Sent" at the click, wherever its focus is.
          "Accessibility announcement" => Self::variants(ui, Shown::Alone, |ui| {
            if ui.button("Send").clicked {
              AccessibilityNotification::Announcement("Sent".into()).post(ui);
            }
          }),

          // The level beside the slider, read as it changes.
          "Updates frequently" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            ui.frame(px(160.0), None).slider(&mut self.level, 0.0..=100.0);
            let live = ui.a11y_add_traits(AccessibilityTraits::UPDATES_FREQUENTLY);
            live.text(format_args!("{:.0}%", self.level), t.muted().nowrap());
          }),

          // The accent while the window is key, a grey while it isn't, as the switch beside it.
          "Controls theme" => Self::variants(ui, Shown::Alone, |ui| {
            let c = ui.controls_theme();
            ui.el(Style::new().w(px(28.0)).h(px(28.0)).radius(6.0).bg(c.accent()));
            ui.toggle(&mut self.on, ());
          }),

          // Light or dark as drawn: the theme's when the app set one, else the OS's.
          "Color scheme" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let name = if ui.color_scheme().is_dark() { "Dark" } else { "Light" };
            ui.text(name, t.label());
          }),

          // The system's Reduce motion as read: on, the switch's knob jumps rather than slides.
          "Reduce motion" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let on = if ui.accessibility_reduce_motion() { "On" } else { "Off" };
            ui.text(format_args!("Reduce motion: {on}"), t.label());
            ui.toggle(&mut self.on, "Wi-Fi");
          }),

          // The changes listed as they came, each state read again.
          "System changes" => Self::variants(ui, Shown::Alone, |ui| {
            // Watched as the gallery starts: `main.watch(&[Change::Sleep, Change::Wake,
            // Change::ScreenLock, Change::Network], …)`; then in `Gallery::event`, on
            // `Event::System(Change::Network) => self.online = system::online()`.
            let (t, s) = (ui.theme(), &self.system);
            ui.col(Style::new().gap(4.0), |ui| {
              let (locked, online) = (yes(s.locked), yes(s.online));
              ui.text(format_args!("Screen locked: {locked} · Online: {online}"), t.label());
              if s.log.is_empty() {
                ui.text("No change yet: sleep, lock or cut the network", t.muted());
              }

              for (at, said) in &s.log {
                ui.text(format_args!("{:.1} s · {said}", at.as_secs_f32()), t.muted());
              }
            });
          }),

          // Each display as the OS lays it out, read again as one comes, goes or moves.
          "Displays" => Self::variants(ui, Shown::Alone, |ui| {
            // Read as the gallery starts and in `Gallery::event`, on
            // `Event::System(Change::Displays) => self.displays = system::displays()`.
            let t = ui.theme();
            ui.col(Style::new().gap(4.0), |ui| {
              if self.system.displays.is_empty() {
                ui.text("No display read", t.muted());
              }

              for d in &self.system.displays {
                let (f, v) = (d.frame, d.visible_frame);
                ui.text(format_args!("{} · @{}x", d.name, d.scale), t.label());
                let at = format!("{} × {} at {}, {}", f.w, f.h, f.x, f.y);
                ui.text(format_args!("{at} · windows in {} × {}", v.w, v.h), t.muted());
              }
            });
          }),

          // A file, a text and an image, each dragged out of the window: the file to Finder,
          // Explorer or Files, the text to an editor, the image to an image app or a document.
          "Draggable" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let chip = Style::new().h(px(56.0)).pad_xy(12.0, 0.0).gap(8.0).center().radius(8.0);
            let chip = chip.bg(t.raised());
            ui.draggable(sunset_file()).row(chip, |ui| {
              ui.icon(Icon::DOC.stroke(1.6), 20.0, t.text());
              ui.text("sunset.png", t.label());
            });
            ui.draggable("Hello from nimbo").row(chip, |ui| ui.text("“Hello”", t.label()));
            if let Some(photo) = &self.photo {
              let image = Transfer::new().png(SUNSET_PNG);
              ui.draggable(image).image(photo, Style::new().w(px(84.0)).h(px(56.0)));
            }
          }),
          _ => unreachable!("{name} is not a modifier block"),
        }
      }
    }

    /// The sunset as a PNG file in the temporary folder, written there once: the file the
    /// draggable block drags.
    fn sunset_file() -> &'static Path {
      static FILE: OnceLock<PathBuf> = OnceLock::new();
      FILE.get_or_init(|| {
        let path = std::env::temp_dir().join("sunset.png");
        _ = std::fs::write(&path, SUNSET_PNG);
        path
      })
    }
  }
  mod presentation {
    //! The presentation blocks, built live: an alert, the file panel, a context menu, the menu bar,
    //! a request for the user's attention, the count on the app's icon, a notification, the
    //! gallery's window controlled from its page and kept above other apps', what the OS opened the
    //! gallery with, the clipboard, tooltips, a help style of the gallery's own, the window the
    //! gallery's tray icon opens under it, and a card over every app that takes clicks.

    use std::cell::Cell;
    use std::time::Duration;

    use nimbo::hotkey::{Edge, Hotkeys};
    use nimbo::input_method::{InputMethod, Status};
    use nimbo::notification::{self, Notification};
    use nimbo::open::Opened;
    use nimbo::paste::{self, Paste};
    use nimbo::permissions::{self, Pane};
    use nimbo::tray::{Tray, TrayIcon};
    use nimbo::{
      Alert, AlertAnswer, Align, Anchor, Answer, App, AppInfo, Bitmap,
      BorderedProminentButtonStyle, ButtonRole, CheckboxToggleStyle, ColorScheme,
      CommandGroupPlacement, Commands, Config, ContentMode, Dialog, FileDialog, Font,
      HelpConfiguration, HelpStyle, Hotkey, Icon, Id, Item, Main, Menu, PickerConfiguration,
      PickerStyle, Point, SegmentedPickerStyle, Shortcut, Style, Tag, TextStyle, Transfer,
      TruncationMode, Ui, UserAttentionType, Weight, WindowId, WindowLevel, autostart, focus, grow,
      px,
    };

    use super::super::{APP_ICONS, COPIED_HTML, COPIED_TEXT, SUNSET_PNG};
    use super::{ALERT, DIALOG, Gallery, Shown, line};

    /// The attention block asks this long after a click, time to switch to another app, and
    /// cancels this long after it asked.
    const LATER: Duration = Duration::from_secs(3);

    /// What the alert block's alert answers.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Close {
      Save,
      Discard,
      Keep,
    }

    impl Gallery {
      /// A close request with unsaved changes asks ([Gallery::asking_close]): Don't Save closes
      /// the window, Cancel keeps it.
      pub fn ask_close(&mut self, ui: &mut Ui) {
        let alert = Alert::new("Close the gallery with unsaved changes?")
          .button("Don't Save", ButtonRole::Destructive, true)
          .button("Cancel", ButtonRole::Cancel, false);
        if alert.show(ui.id("close-request"), &mut self.asking_close).and_then(|a| a.action)
          == Some(true)
        {
          ui.window().close();
        }
      }
    }

    /// The quit request block's answer: at once unless `ask`, else after an alert with no window,
    /// which quits or stays.
    fn quit_request(main: &mut Main, ask: bool) -> bool {
      if !ask {
        return true;
      }

      let alert = Alert::new("Quit the gallery?")
        .button("Quit", ButtonRole::Destructive, true)
        .button("Cancel", ButtonRole::Cancel, false);
      main.alert(
        alert,
        |main, a| if a.action == Some(true) { main.quit() } else { main.cancel_quit() },
      );
      false
    }

    /// The alert block's last answer, as its line shows it.
    pub fn close_answer(a: Option<&AlertAnswer<Close>>) -> String {
      let Some(a) = a else { return "No answer yet".into() };
      let what = match a.action {
        Some(Close::Save) => "Saved",
        Some(Close::Discard) => "Not saved",
        Some(Close::Keep) | None => "Kept open",
      };

      if a.suppressed { format!("{what}, don't ask again") } else { what.into() }
    }

    /// The answer of the alert with no window to the gallery in window `id`; while the window is
    /// busy (a nested loop), from the main loop once it is free.
    fn closed(main: &mut Main, id: WindowId, a: AlertAnswer<Close>) {
      let Some(w) = main.window::<Gallery>(id) else { return };
      let kept = a.clone();
      if w.with(|g| g.closed = Some(kept)).is_none() {
        main.proxy().post(move |main| closed(main, id, a));
      }
    }
    use crate::BLOCKS;

    /// The Open URL block's lines, the latest items.
    const OPENED_SHOWN: usize = 6;

    /// The tray window's size ([Extra]).
    pub const EXTRA: (f32, f32) = (260.0, 136.0);

    /// A grid of four squares, the gallery's tray icon.
    const GRID: &str = "M3 3h5v5H3zM10 3h5v5h-5zM3 10h5v5H3zM10 10h5v5h-5z";

    /// The overlay card's size ([Card]) and the margin around it for its shadow.
    const CARD: (f32, f32) = (340.0, 98.0);
    const CARD_MARGIN: f32 = 16.0;
    /// The overlay the card shows in, taking clicks: at the top of the screen with the pointer
    /// while the tray icon has no frame, else at the icon ([show_card]).
    pub const CARD_CONFIG: Config =
      Config::new("Card", CARD.0 + 2.0 * CARD_MARGIN, CARD.1 + 2.0 * CARD_MARGIN)
        .overlay(Anchor::Top(8.0))
        .allows_hit_testing(true);

    thread_local! {
      /// The tray window's switch and slider: the app's, as the window comes and goes.
      static SETTINGS: Cell<(bool, f32)> = const { Cell::new((true, 60.0)) };
      static TRAY: Cell<Option<Tray<Quit>>> = const { Cell::new(None) };
      /// The overlay card's clicks, and its window while open.
      static CLICKS: Cell<u32> = const { Cell::new(0) };
      static CARD_WINDOW: Cell<Option<WindowId>> = const { Cell::new(None) };
    }

    /// The tray menu's one item.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Quit;

    /// The window a left click on the gallery's tray icon opens under it, as SwiftUI's
    /// `MenuBarExtra` with `.window` style; a right click opens the icon's menu.
    pub struct Extra;

    impl App for Extra {
      fn view(&mut self, ui: &mut Ui) {
        let t = ui.theme();
        ui.col(Style::new().w(grow()).h(grow()).bg(t.bg()), extra);
      }
    }

    /// The tray window's content, also the block's picture: a title, a switch and a slider.
    fn extra(ui: &mut Ui) {
      let t = ui.theme();
      let (mut focus, mut level) = SETTINGS.get();
      let s = Style::new().w(px(EXTRA.0)).h(px(EXTRA.1)).pad(14.0).gap(12.0);
      ui.col(s, |ui| {
        ui.text("Gallery", t.label().font(t.font().weight(Weight::Semibold)));
        ui.toggle(&mut focus, "Focus");
        ui.slider(&mut level, 0.0..=100.0);
        ui.text("Right-click the icon for its menu", t.muted());
      });
      SETTINGS.set((focus, level));
    }

    /// A card over every app that takes clicks ([Config::allows_hit_testing]), as a
    /// notification's: its buttons act and show their hover while the app the person types in
    /// keeps the keys. At the tray icon it points at it ([Ui::callout]); dragged, it moves away,
    /// its arrow gone.
    pub struct Card;

    impl App for Card {
      fn view(&mut self, ui: &mut Ui) {
        // The arrow's tip under the icon's middle, at the window's top: the overlay touches it.
        let tip = ui.tray_icon().map(|i| Point::new(i.x + i.w / 2.0, i.y + i.h));
        let top = if tip.is_some() { 1.0 } else { CARD_MARGIN };
        let room = Style::new().w(grow()).h(grow());
        ui.col(room.pads([top, CARD_MARGIN, CARD_MARGIN, CARD_MARGIN]), |ui| {
          if ui.drags_window().callout(tip, card).inner {
            ui.window().close();
          }
        });
      }
    }

    /// The overlay card's content, also the block's picture: a title, the clicks so far and two
    /// buttons; whether Close was clicked.
    fn card(ui: &mut Ui) -> bool {
      let t = ui.theme();
      let s = Style::new().w(px(CARD.0)).gap(12.0);
      let card = ui.col(s, |ui| {
        let n = CLICKS.get();
        ui.col(Style::new().gap(2.0), |ui| {
          ui.text("Over every app", t.label().font(t.font().weight(Weight::Semibold)));
          ui.text(format_args!("Clicks: {n}; the keys stay where you type"), t.muted());
        });
        let buttons = Style::new().w(grow()).gap(8.0).align(Align::End, Align::Center);
        ui.row(buttons, |ui| {
          let close = ui.button("Close").clicked;
          if ui.button_style(&BorderedProminentButtonStyle).button("Click").clicked {
            CLICKS.set(n + 1);
          }

          close
        })
      });
      card.inner.inner
    }

    /// Shows the overlay card at the gallery's tray icon, opened the first time and again after
    /// it closed.
    fn show_card(main: &mut Main) {
      if let Some(w) = CARD_WINDOW.get().and_then(|id| main.window::<Card>(id)) {
        return w.front();
      }

      let tray = TRAY.take();
      let frame = tray.as_ref().and_then(Tray::frame);
      TRAY.set(tray);
      let cfg = CARD_CONFIG.overlay(frame.map_or(Anchor::Top(8.0), Anchor::Icon));
      CARD_WINDOW.set(Some(main.open(&cfg, Card).id()));
    }

    /// The gallery's icon in the menu bar or the tray, with a window under it on a click and
    /// Quit in its menu: in a window only, never in a shot.
    pub fn tray() {
      let tray = Tray::new(TrayIcon::path(18.0, GRID), "Gallery");
      tray.set_menu(&Menu::new(vec![Item::button(Quit, "Quit Gallery")]));
      tray.on_item(|main, _, Quit| main.quit());
      tray.on_click(|main, _, icon| {
        let cfg = Config::new("Gallery", EXTRA.0, EXTRA.1).tray_window(icon);
        _ = main.open(&cfg, Extra);
      });
      TRAY.set(Some(tray));
    }

    /// What the context menu does.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Action {
      Copy,
      Paste,
      Delete,
    }

    /// What the gallery's menu bar runs.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Track {
      Play,
      Stop,
      New,
      Settings,
    }

    impl Gallery {
      /// The gallery's menu bar, as SwiftUI's `.commands`: the standard menus with a Track menu
      /// after View, New Track in place of File's first group, and the settings item (Settings…
      /// in the app menu on macOS and in File on Windows, Edit ▸ Preferences on Linux).
      pub fn menu_bar() -> Commands<Track> {
        let play = Item::button(Track::Play, "Play").icon(Icon::PLAY);
        let play = play.key(Shortcut::char('p').cmd());
        let stop = Item::button(Track::Stop, "Stop").icon(Icon::STOP);
        let new = Item::button(Track::New, "New Track").key(Shortcut::char('n').cmd());
        let bar = Commands::new().menu("Track", Menu::new(vec![play, stop]));
        bar.replacing(CommandGroupPlacement::NewItem, vec![new]).settings(Track::Settings)
      }

      /// The OS opened the gallery with `items`: kept, and the Open URL block shown with them.
      pub fn open(&mut self, items: &[Opened]) {
        self.opened.extend_from_slice(items);
        if let Some(page) = BLOCKS.iter().position(|b| b.name == "Open URL") {
          (self.page, self.code_open) = (page, false);
          // The sidebar's selection follows.
          self.sel.clear();
        }
      }

      /// The global hotkey block's count of a press, from the listener's thread: one more in
      /// this window, which redraws.
      fn press_counter(&self) -> impl Fn() + Send + 'static {
        let (proxy, id) = (self.proxy.clone(), self.window);
        move || {
          let (Some(p), Some(id)) = (&proxy, id) else { return };
          p.post(move |main| {
            if let Some(w) = main.window::<Gallery>(id) {
              w.with(|g| g.presses += 1);
              w.redraw();
            }
          });
        }
      }

      /// Runs `f` on the main thread, in a window ([Gallery::proxy]); nothing in the harness.
      fn on_main(&self, f: impl FnOnce(&mut Main) + Send + 'static) {
        if let Some(p) = &self.proxy {
          p.post(f);
        }
      }

      /// Runs the menu bar's action `a`: counted, as the menu bar block shows.
      pub fn chose(&mut self, a: Track) {
        match a {
          Track::Play => self.plays += 1,
          Track::Stop => {}
          Track::New => self.tracks += 1,
          Track::Settings => self.settings += 1,
        }
      }

      /// The live presentation block `name`.
      pub(super) fn presentation(&mut self, ui: &mut Ui, name: &str) {
        match name {
          // The system's alert over the window while `closing`, or with none through the proxy;
          // one line, as it is one alert.
          "Alert" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let alert = Alert::new("Save the changes to “Notes”?")
              .message("They are lost if you don't save them.")
              .button("Save", ButtonRole::Confirm, Close::Save)
              .button("Don't Save", ButtonRole::Destructive, Close::Discard)
              .button("Cancel", ButtonRole::Cancel, Close::Keep)
              .suppression_toggle("Don't ask again");
            if ui.button("Close…").clicked {
              self.closing = true;
            }

            if ui.button("Close With No Window…").clicked
              && let (Some(p), Some(id)) = (self.proxy.clone(), self.window)
            {
              let alert = alert.clone();
              p.post(move |main| main.alert(alert, move |main, a| closed(main, id, a)));
            }

            if let Some(a) = alert.show(ui.id(ALERT), &mut self.closing) {
              self.closed = Some(a);
            }

            ui.text(close_answer(self.closed.as_ref()), t.muted().nowrap());
          }),
          // The alert drawn over the window while `ask`; one line, as it is one alert.
          "Dialog" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            if ui.button("Delete…").clicked {
              self.ask = true;
            }

            ui.text(format_args!("Deleted {} times", self.deleted), t.muted().nowrap());
            let d =
              Dialog::new("Delete the file?").message("It moves to the Trash.").icon(Icon::TRASH);
            let d = d.button("Delete", ButtonRole::Destructive);
            if d.show(ui.id(DIALOG), &mut self.ask) == Some(Answer::Action) {
              self.deleted += 1;
            }
          }),

          // A document renamed: the dialog edits a draft of its name, kept when Rename answers.
          "Dialog field" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            // As tall as the dialog's card, for its picture.
            ui.col(Style::new().h(px(200.0)), |ui| {
              ui.row(line(10.0), |ui| {
                if ui.button("Rename…").clicked {
                  self.rename = self.document.clone();
                  self.renaming = true;
                }

                ui.text(format_args!("Document: {}", self.document), t.muted().nowrap());
              })
            });

            // A slash makes no file name: the field edged in red, the message under it; Rename
            // disabled then, or while the name is empty.
            let error = self.rename.contains('/').then_some("A name can't contain a slash.");
            let off = error.is_some() || self.rename.trim().is_empty();
            let d = Dialog::new("Rename the document").text_field(&mut self.rename, "Name");
            let d = d.button("Rename", ButtonRole::Confirm).disabled(off);
            if d.show(ui.invalid(error).id("rename"), &mut self.renaming) == Some(Answer::Action) {
              self.document = self.rename.trim().to_owned();
            }
          }),

          // Text files or folders, several at once; the panel's answer comes as an event, kept in
          // `picked` ([Gallery::event]), a line each.
          "File importer" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            if ui.button("Open Files…").clicked {
              ui.file_dialog(FileDialog::open("Open Files").types(&["txt", "md"]).multiple(true));
            }

            if ui.button("Add Folders…").clicked {
              ui.file_dialog(FileDialog::folder("Add Folders").multiple(true));
            }

            let path = t.muted().truncation(TruncationMode::Middle);
            ui.col(Style::new().w(px(220.0)).gap(2.0), |ui| match self.picked.as_slice() {
              [] => ui.text("Nothing picked", t.muted()),
              picked => picked.iter().for_each(|p| ui.text(&*p.to_string_lossy(), path)),
            });
          }),

          "Popover" => Self::variants(ui, Shown::Alone, |ui| {
            // Room under the button for the popover, open in the picture.
            ui.col(Style::new().h(px(150.0)), |ui| {
              let r = ui.button("Untitled");
              if r.clicked {
                self.naming = !self.naming;
              }

              let new_name = &mut self.new_name;
              let done = ui.popover(r.id, &mut self.naming, |ui| {
                ui.text("Rename Untitled", ui.theme().label());
                ui.autofocus().text_field(new_name, "Name").submitted
              });
              // Return names it and closes it.
              self.naming &= done != Some(true);
            });
          }),

          "Context menu" => Self::variants(ui, Shown::Alone, |ui| {
            // Room under the button for its menu, open in the picture.
            ui.col(Style::new().h(px(120.0)), |ui| {
              let r = ui.button("Right-click me");
              // Icons as SwiftUI's `systemImage`; Paste's label lines up with theirs.
              let menu = || {
                let copy = Item::button(Action::Copy, "Copy").icon(Icon::COPY);
                let delete = Item::button(Action::Delete, "Delete").icon(Icon::TRASH);
                let delete = delete.role(ButtonRole::Destructive);
                let paste = Item::button(Action::Paste, "Paste");
                Menu::new(vec![copy, paste, Item::Divider, delete])
              };
              if ui.context_menu(r.id, menu) == Some(Action::Copy) {
                self.copied += 1;
              }
            });
          }),

          // The app's light or dark, as the OS draws its parts too: this window's title bar, the
          // menu, the file panel and the alert follow the pick.
          "Preferred color scheme" => Self::variants(ui, Shown::Alone, |ui| {
            let schemes = [
              Tag::new(None, "System"),
              Tag::new(Some(ColorScheme::Light), "Light"),
              Tag::new(Some(ColorScheme::Dark), "Dark"),
            ];
            let was = self.scheme;
            let picker = ui.picker_style(&SegmentedPickerStyle).a11y_label("Appearance");
            picker.picker(&mut self.scheme, &schemes);
            let scheme = self.scheme;
            if scheme != was {
              self.on_main(move |main| main.set_color_scheme(scheme));
            }

            let r = ui.button("Right-click me");
            let menu = || Menu::new(vec![Item::button(Action::Copy, "Copy")]);
            if ui.context_menu(r.id, menu) == Some(Action::Copy) {
              self.copied += 1;
            }

            if ui.button("Open…").clicked {
              ui.file_dialog(FileDialog::open("Open a file"));
            }

            if ui.button("Alert…").clicked {
              let alert = Alert::<()>::new("Alert").message("In the app's light or dark.");
              self.on_main(|main| main.alert(alert, |_, _| {}));
            }
          }),

          // The menu bar is the app's, not a view's: what its items ran, counted.
          "Menu bar" => Self::variants(ui, Shown::Alone, |ui| {
            // Set as the gallery starts, the app's on macOS, the window's on Windows and Linux:
            // `main.set_commands(&Gallery::menu_bar(), …)`.
            let t = ui.theme();
            let (plays, tracks, settings) = (self.plays, self.tracks, self.settings);
            let line = format!("Track ▸ Play: {plays} · File ▸ New Track: {tracks}");
            ui.text(format_args!("{line} · Settings: {settings}"), t.label());
          }),

          // Attention is the app's, not a view's: asked from the main thread [LATER] after a
          // click, on time while no frame draws (a window out of sight gets none), and cancelled
          // [LATER] after that while the box is ticked.
          "App attention" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let mut clicked = None;
            ui.col(Style::new().gap(10.0), |ui| {
              ui.row(line(10.0), |ui| {
                let kinds = [
                  (UserAttentionType::Critical, "Critical"),
                  (UserAttentionType::Informational, "Informational"),
                ];
                for (kind, label) in kinds {
                  if ui.button(label).clicked {
                    (clicked, self.asked) = (Some(kind), Some(kind));
                  }
                }

                let cancel = &mut self.cancel_attention;
                ui.toggle_style(&CheckboxToggleStyle).toggle(cancel, "Cancel 3 s later");
              });

              let said = match self.asked {
                Some(kind) => format!("{kind:?}: asks 3 s after the click"),
                None => "Asks 3 s after a click: time to switch to another app".into(),
              };

              ui.text(said, t.label());
            });

            let (Some(kind), Some(p)) = (clicked, &self.proxy) else { return };
            let cancel = self.cancel_attention;
            p.after(LATER, move |main| {
              let Some(r) = main.request_attention(kind) else { return };
              if cancel {
                main.proxy().after(LATER, move |main| main.cancel_attention_request(r));
              }
            });
          }),
          // The count is the app's, not a view's: set from the main thread, the Dock's (the
          // taskbar's, the dock's) where the gallery runs in a window.
          "App icon badge" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let unread = self.unread;
            if ui.button("Message comes").clicked {
              self.unread += 1;
            }

            if ui.button("Read all").clicked {
              self.unread = 0;
            }

            if self.unread != unread
              && let Some(p) = &self.proxy
            {
              let unread = self.unread;
              p.post(move |main| main.set_badge(Some(unread)));
            }

            ui.text(format_args!("On the app's icon: {}", self.unread), t.label());
          }),

          // The app's icon is the app's too: a real one keeps the choice and sets it as it starts.
          "App icon" => Self::variants(ui, Shown::Alone, |ui| {
            /// The icons over their names, the accent around the selected one.
            struct Icons;

            impl PickerStyle for Icons {
              fn make_body(&self, ui: &mut Ui, mut c: PickerConfiguration) {
                let t = ui.theme();
                let b = c.segments(ui);
                ui.row(Style::new().gap(8.0), |ui| {
                  for (i, (_, icon)) in APP_ICONS.iter().enumerate() {
                    let item = c.item_id(i);
                    let edge = if c.selection() == Some(i) { t.accent() } else { [0.0; 4] };
                    let bg = if ui.hovered(item) { t.hover() } else { [0.0; 4] };

                    let card = Style::new().pad(8.0).gap(4.0).center().radius(12.0);
                    ui.with_id(item).col(b.pointer(card.bg(bg).border(2.0, edge)), |ui| {
                      ui.image(icon.side(128), Style::new().w(px(64.0)).h(px(64.0)));
                      ui.text(c.label(i), t.body());
                    });
                  }
                });
              }
            }

            let names = [0, 1, 2].map(|i| Tag::new(i, APP_ICONS[i].0));
            let picker = ui.picker_style(&Icons).a11y_label("App icon");
            if picker.picker(&mut self.app_icon, &names).changed {
              let icon = (self.app_icon > 0).then_some(APP_ICONS[self.app_icon].1);
              self.on_main(move |main| main.set_icon(icon));
            }
          }),

          // Posted from the main thread here; [notification::post] takes any thread's. Outside an
          // app (the harness) and in a bare binary (`cargo run`) it says why it can't.
          "Notification" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            if ui.button("Post").clicked {
              let n =
                Notification::new("Export finished").body("12 photos in Pictures").id("export");
              self.posted = match notification::post(n) {
                Ok(()) => "Posted: the OS shows it".into(),
                Err(e) => e.to_string(),
              };
            }

            ui.text(&self.posted, t.label());
          }),

          // Accessibility is read at a click, not at each frame: that tries an event tap, which no
          // test may. Allow… asks macOS (on 27.3+ it opens System Settings, where the
          // user adds the app by hand), the microphone's pane opens from its button.
          "Permissions" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let row = Style::new().gap(8.0).align(Align::Start, Align::Center);
            ui.col(Style::new().gap(8.0), |ui| {
              ui.row(row, |ui| {
                let said = if self.trusted { "allowed" } else { "not yet" };
                ui.text(format!("Accessibility: {said}"), t.label());
                if ui.button("Allow…").clicked {
                  permissions::request_accessibility();
                  self.trusted = permissions::accessibility();
                }
              });

              ui.row(row, |ui| {
                ui.text(format!("Microphone: {:?}", permissions::microphone()), t.label());
                if ui.button("Open Settings…").clicked {
                  let _ = permissions::open_pane(Pane::Microphone);
                }
              });
            });
          }),

          // ⌥Space heard while any app has the keyboard, from Listen on; each press counted on the
          // main thread ([Gallery::presses]).
          "Global hotkey" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            ui.col(Style::new().gap(8.0), |ui| {
              if self.hotkeys.is_none() && ui.button("Listen for ⌥Space").clicked {
                let count = self.press_counter();
                let mut keys = Hotkeys::new(move |edge| {
                  if let Edge::Down { repeat: false, .. } = edge {
                    count();
                  }
                });
                let space = Hotkey::Shortcut(Shortcut::char(' ').option());
                self.heard = match keys.set(&[Some(space)]).and_then(|()| keys.start()) {
                  Ok(()) => {
                    self.hotkeys = Some(keys);
                    "Listening".into()
                  }
                  Err(e) => e.to_string(),
                };
              }

              let said = format!("{} · pressed {} times", self.heard, self.presses);
              ui.text(said, t.label());
            });
          }),

          // Three seconds to click a text field in another app; the text lands there, and the
          // clipboard the user had comes back.
          "Paste into an app" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            ui.col(Style::new().gap(8.0), |ui| {
              if ui.button("Paste in 3 s").clicked
                && let (Some(p), Some(id)) = (&self.proxy, self.window)
              {
                self.paste_said = "Click a text field in another app".into();
                p.after(Duration::from_secs(3), move |main| {
                  let target = focus::current();
                  let said = match paste::text("Hello from the gallery", Paste::new(target)) {
                    Ok(()) => "Pasted".to_string(),
                    Err(e) => e.to_string(),
                  };

                  if let Some(w) = main.window::<Gallery>(id) {
                    w.with(|g| g.paste_said = said);
                    w.redraw();
                  }
                });
              }

              ui.text(&self.paste_said, t.label());
            });
          }),

          // The input method in the gallery's bundle, or beside its binary (`uv run
          // scripts/input-method.py` builds it there): Install copies it into ~/Library/Input
          // Methods, Allow… asks macOS (its sheet in System Settings), and three seconds later the
          // text goes into the field clicked meanwhile, as typed, with no clipboard.
          "Insert into an app" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let row = Style::new().gap(8.0).align(Align::Start, Align::Center);
            ui.col(Style::new().gap(8.0), |ui| {
              let beside =
                || std::env::current_exe().ok()?.parent().map(|d| d.join("Gallery Input.app"));
              let im = InputMethod::bundled().or_else(|| InputMethod::at(&beside()?).ok());
              let Some(im) = im else {
                let none = "No input method in the gallery (scripts/input-method.py builds one)";
                return ui.text(none, t.label());
              };

              let status = im.status();
              ui.row(row, |ui| {
                ui.text(format!("Input method: {status:?}"), t.label());
                let installs = matches!(status, Status::NotInstalled | Status::Outdated);
                if installs && ui.button("Install").clicked {
                  self.insert_said =
                    im.install().map_or_else(|e| e.to_string(), |()| "Installed".into());
                }

                let allows = matches!(status, Status::Disabled | Status::Unselected);
                if allows && ui.button("Allow…").clicked {
                  self.insert_said =
                    im.enable().map_or_else(|e| e.to_string(), |s| format!("{s:?}"));
                }
              });

              if ui.button("Insert in 3 s").clicked
                && let (Some(p), Some(id)) = (self.proxy.clone(), self.window)
              {
                self.insert_said = "Click a text field in another app".into();
                // Off the main thread: an insert waits for the field to show the text.
                p.clone().after(Duration::from_secs(3), move |_| {
                  std::thread::spawn(move || {
                    let said = match im.insert("Hello from the gallery") {
                      Ok(done) if done.confirmed => format!("Typed into {}", done.client.bundle_id),
                      Ok(done) => format!("Sent to {}, not confirmed", done.client.bundle_id),
                      Err(e) => e.to_string(),
                    };

                    p.post(move |main| {
                      if let Some(w) = main.window::<Gallery>(id) {
                        w.with(|g| g.insert_said = said);
                        w.redraw();
                      }
                    });
                  });
                });
              }

              ui.text(&self.insert_said, t.label());
            });
          }),

          // The switch registers the app to open at login; a binary outside an app bundle says
          // why it can't.
          "Launch at login" => Self::variants(ui, Shown::Alone, |ui| {
            const APP: AppInfo = AppInfo::new("com.example.gallery", "Gallery");
            let t = ui.theme();
            ui.col(Style::new().gap(8.0), |ui| {
              let asked = self.login_said.is_empty().then(|| autostart::state(&APP));
              let was = self.login;
              ui.toggle(&mut self.login, "Open at login");
              let asked =
                asked.or_else(|| (self.login != was).then(|| autostart::set(&APP, self.login)));
              if let Some(answer) = asked {
                (self.login, self.login_said) = match answer {
                  Ok(state) => (state.wanted(), format!("{state:?}")),
                  Err(e) => (false, e.to_string()),
                };
              }

              ui.text(&self.login_said, t.label());
            });
          }),

          // The gallery's window asks before it closes while the switch is on ([Gallery::closing]).
          "Close request" => Self::variants(ui, Shown::Alone, |ui| {
            // The gallery hears `Event::CloseRequest if self.unsaved => { self.asking_close =
            // true; true }`, and on every page `alert.show(ui, &mut self.asking_close)` asks,
            // Don't Save then `ui.window().close()` ([Gallery::ask_close]).
            let t = ui.theme();
            ui.col(Style::new().gap(10.0), |ui| {
              ui.toggle(&mut self.unsaved, "Unsaved changes");
              let said = match self.unsaved {
                true => "Closing the window asks first",
                false => "The window closes at once",
              };

              ui.text(said, t.muted().nowrap());
            });
          }),

          // The app's answer to a quit, set from the main thread as the switches change.
          "Quit request" => Self::variants(ui, Shown::Alone, |ui| {
            // Asking, `quit_request` shows `main.alert(alert, |main, a| …)` and answers false,
            // then `main.quit()` or `main.cancel_quit()`.
            let (ask, warn) = (self.ask_quit, self.warn_quit);
            ui.col(Style::new().gap(10.0), |ui| {
              ui.toggle(&mut self.ask_quit, "Ask before quitting");
              ui.toggle(&mut self.warn_quit, "Warn before quitting (press Quit's key twice)");
            });

            if self.ask_quit != ask {
              let ask = self.ask_quit;
              self.on_main(move |main| main.on_quit_request(move |main| quit_request(main, ask)));
            }

            if self.warn_quit != warn {
              let on = self.warn_quit;
              self.on_main(move |main| main.set_warn_before_quitting(on));
            }
          }),

          "Frame autosave" => Self::variants(ui, Shown::Alone, |ui| {
            // The gallery opens with `Config::new("Gallery", w, h)
            // .frame_autosave_name("gallery").default_position(UnitPoint::TOP)`: where it was,
            // else at the top of the main display.
            let t = ui.theme();
            ui.col(Style::new().gap(6.0), |ui| {
              ui.text("Move, resize or zoom the gallery, then open it again:", t.label());
              ui.text("it comes back as it was, on the same display.", t.label());
            });
          }),

          // The gallery's own window: its title follows the field, the buttons ask the OS, and
          // the line under them is the window as the OS last told it.
          "Window control" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            ui.col(Style::new().gap(10.0), |ui| {
              ui.frame(px(200.0), None).text_field(&mut self.title, "Title");
              ui.window().set_title(&self.title);
              ui.row(Style::new().gap(8.0), |ui| {
                if ui.button("Center").clicked {
                  ui.window().center();
                }

                if ui.button("Top Left").clicked {
                  ui.window().set_position(Point::new(40.0, 40.0));
                }

                if ui.button("Minimize").clicked {
                  ui.window().minimize();
                }

                if ui.button("Zoom").clicked {
                  ui.window().zoom();
                }

                if ui.button("Full Screen").clicked {
                  ui.window().toggle_full_screen();
                }
              });

              let s = ui.window().state();
              let at = s.position.map_or("Where: not told".into(), |p| {
                format!("At {}, {}", p.x.round(), p.y.round())
              });
              let (w, h) = (s.size.w.round(), s.size.h.round());
              let how = [(s.zoomed, " · zoomed"), (s.full_screen, " · full screen")];
              let how: String = how.iter().filter(|h| h.0).map(|h| h.1).collect();
              ui.text(format_args!("{at} · {w} × {h}{how}"), t.muted().nowrap());
            });
          }),
          // The gallery's window kept above other apps' while the switch is on; where the OS
          // keeps none above (Wayland), the switch is off and says why.
          "Window level" => Self::variants(ui, Shown::Alone, |ui| {
            // A window opened floating: `Config::new("Note", 240.0, 160.0).window_level(…)`.
            let t = ui.theme();
            let floats = WindowLevel::Floating.available();
            ui.disabled(floats.is_err()).toggle(&mut self.on_top, "Keep on Top");

            let level = if self.on_top { WindowLevel::Floating } else { WindowLevel::Automatic };
            ui.window().set_level(level);
            if let Err(e) = floats {
              ui.text(e.to_string(), t.muted());
            }
          }),
          // What the OS opened the gallery with, the latest first; its page shows once some comes.
          "Open URL" => Self::variants(ui, Shown::Alone, |ui| {
            // Set as the gallery starts: `main.on_open(|main, items| gallery.open(items))`.
            let t = ui.theme();
            ui.col(Style::new().w(grow()).gap(6.0), |ui| {
              if self.opened.is_empty() {
                let hint = "Open a .nimbo file or a nimbo-gallery:// link with the gallery.";
                ui.text(hint, t.muted());
              }

              for item in self.opened.iter().rev().take(OPENED_SHOWN) {
                let (kind, item) = match item {
                  Opened::File(path) => ("File", path.display().to_string()),
                  Opened::Url(url) => ("Link", url.clone()),
                  other => ("Other", format!("{other:?}")),
                };

                ui.row(Style::new().w(grow()).gap(8.0), |ui| {
                  // Their paths and links aligned.
                  ui.row(Style::new().w(px(32.0)), |ui| ui.text(kind, t.muted().nowrap()));
                  ui.text(item, t.label().truncation(TruncationMode::Middle));
                });
              }
            });
          }),
          // Copy puts an image, HTML and its text in one write; Paste shows the image and the
          // markup the clipboard holds, from this app or another.
          "Clipboard" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            ui.col(Style::new().gap(8.0), |ui| {
              ui.row(line(8.0), |ui| {
                if ui.button("Copy").clicked {
                  ui.clipboard()
                    .write(Transfer::new().png(SUNSET_PNG).html(COPIED_HTML).text(COPIED_TEXT));
                }

                if ui.button("Paste").clicked {
                  let cb = ui.clipboard();
                  let (image, html) = (cb.read_image(), cb.read_html());
                  self.pasted = image.and_then(|file| Bitmap::decode(&file, 240).ok());
                  self.pasted_html = html;
                }
              });
              ui.row(line(10.0), |ui| {
                let well = Style::new().w(px(120.0)).h(px(80.0)).bg(t.panel()).radius(6.0);
                match &self.pasted {
                  Some(image) => _ = ui.aspect_ratio(ContentMode::Fit).image(image, well),
                  None => _ = ui.row(well, |_| {}),
                }

                let markup = self.pasted_html.as_deref().unwrap_or("No HTML pasted yet");
                let mono = TextStyle::new(Font::mono(11.0), t.secondary()).line_limit(4);
                ui.frame(px(200.0), None).text(markup, mono);
              });
            });
          }),
          // What a click on the gallery's tray icon opens under it ([Extra]), drawn on the page.
          "Menu bar extra" => Self::variants(ui, Shown::Alone, |ui| {
            // Opened as the gallery starts ([tray]): `tray.on_click(|main, _, icon| _ =
            // main.open(&Config::new("Gallery", …).tray_window(icon), Extra))`.
            let t = ui.theme();
            let card = Style::new().radius(10.0).bg(t.bg()).border(1.0, t.line());
            ui.col(card, extra);
          }),
          // The card Show opens over every app ([Card]), drawn on the page too, where Close closes
          // the one open.
          "Overlay card" => Self::variants(ui, Shown::Alone, |ui| {
            // Show: `main.open(&cfg.allows_hit_testing(true), Card)`, `cfg` `Config::new("Card",
            // …).overlay(at)` at `Anchor::Icon` ([show_card]), where [Card] points at it and moves
            // its window: `ui.drags_window().callout(tip, card)`, `tip` from `ui.tray_icon()`.
            ui.col(Style::new().gap(12.0), |ui| {
              if ui.id("show-card").button("Show over every app").clicked {
                self.on_main(show_card);
              }

              // Its arrow at the button, as at the tray icon.
              let show = ui.rect(Id::of("show-card"));
              let tip = show.map(|b| Point::new(b.x + b.w / 2.0, b.y + b.h + 3.0));
              if ui.callout(tip, card).inner {
                self.on_main(|main| {
                  if let Some(w) = CARD_WINDOW.get().and_then(|id| main.window::<Card>(id)) {
                    w.close();
                  }
                });
              }
            });
          }),
          "Tooltip" => Self::variants(ui, Shown::Plain, |ui| {
            ui.help("Saves it").button("Save");
          }),

          // The window's tips in the gallery's style while the page shows.
          "Custom help style" => Self::variants(ui, Shown::Alone, |ui| {
            /// The tip on the accent in small white text.
            struct Note;

            impl HelpStyle for Note {
              fn make_body(&self, ui: &mut Ui, c: HelpConfiguration) {
                let t = ui.theme();
                let s =
                  Style::new().pad_xy(8.0, 4.0).radius(6.0).bg(t.accent()).opacity(c.opacity());
                ui.row(s, |ui| ui.text(c.text(), TextStyle::new(t.small(), t.on_accent())));
              }
            }

            ui.help_style(&Note);
            ui.help("Saves it").button("Save");
            ui.help("Opens it").button("Open");
          }),
          _ => unreachable!("{name} is not a presentation block"),
        }
      }
    }
  }
  mod text {
    //! The text blocks, built live: text styles, localized lines, times and relative dates,
    //! truncation, underlines, monospaced digits, styled text, selectable text, a link, icons, a
    //! label's content and a photo.

    use std::time::Duration;

    use nimbo::{
      Align, AttributedString, Attributes, Content, ContentMode, DateFormat, DateTime, Design,
      Font, Icon, Id, LinePattern, RelativePresentation, Style, TextStyle, TimeStyle,
      TruncationMode, Ui, Weight, alpha, px, rgb, t, tn,
    };

    use super::{Gallery, Shown};

    impl Gallery {
      /// The live text block `name`.
      pub(super) fn text(&mut self, ui: &mut Ui, name: &str) {
        match name {
          "Text" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            ui.text("Title", TextStyle::new(t.bold(), t.text()));
            ui.text("Body", t.label());
            ui.text("Secondary", t.muted());
          }),

          "Localized text" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let name = "parakeet";
            ui.col(Style::new().gap(4.0), |ui| {
              ui.text(t!("Keep the history"), t.label());
              ui.text(t!("{name} is not on disk", name), t.label());
              ui.text(tn!("{n} file", "{n} files", 3), t.muted());
            });
          }),

          "Time and relative date" => Self::variants(ui, Shown::Alone, |ui| {
            let (t, f) = (ui.theme(), ui.environment_value::<DateFormat>());
            // The clock's, a frame a second; its picture's fixed ([super::super::stage]).
            let now = self.now.unwrap_or_else(DateTime::now);
            ui.timer(Id::of("clock"), Duration::from_secs(1));
            let col = Style::new().gap(4.0);
            ui.row(Style::new().gap(32.0).align(Align::Start, Align::Start), |ui| {
              ui.col(col, |ui| {
                ui.text(f.format_date_time(now, TimeStyle::Standard), t.label());
                for (h, m) in [(0, 5), (9, 41), (12, 30), (18, 45)] {
                  let at = DateTime::new(now.date(), h, m, 0).unwrap();
                  ui.text(f.format_time(at, TimeStyle::Shortened), t.muted());
                }
              });

              let min = Duration::from_secs(60);
              let (day, named) = (24 * 60 * min, RelativePresentation::Named);
              ui.col(col, |ui| {
                ui.text((now - 5 * min).relative(now, RelativePresentation::Numeric), t.label());
                ui.text((now + 120 * min).relative(now, named), t.label());
                for then in [now - day, now - 3 * day, now - 10 * day, now + 400 * day] {
                  ui.text(then.relative(now, named), t.label());
                }
              });
            });
          }),

          "Line limit" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let path = "/Users/alex/Library/Application Support/Example/cache.db";
            ui.col(Style::new().w(px(300.0)).gap(4.0), |ui| {
              for mode in [TruncationMode::Head, TruncationMode::Middle, TruncationMode::Tail] {
                ui.text(path, t.body().truncation(mode));
              }
            });
          }),
          "Underline" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let patterns = [
              (LinePattern::Solid, "solid"),
              (LinePattern::Dot, "dot"),
              (LinePattern::Dash, "dash"),
              (LinePattern::DashDot, "dashDot"),
              (LinePattern::DashDotDot, "dashDotDot"),
            ];
            for (p, n) in patterns {
              ui.text(n, t.label().underline(p));
            }

            ui.text("struck", t.label().strikethrough(LinePattern::Solid));
          }),

          // Amounts to the right: the font's own digits, then monospaced ones, which line up.
          "Monospaced digits" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let amounts = ["1,111.11", "8,888.88", "17.10", "940.25"];
            let digits = t.label().font(t.font().monospaced_digit());
            let column = Style::new().gap(4.0).align(Align::End, Align::Start);

            for (head, style) in [("Proportional", t.label()), ("Monospaced", digits)] {
              ui.col(column, |ui| {
                ui.text(head, t.muted());
                for amount in amounts {
                  ui.text(amount, style);
                }
              });
            }
          }),

          // A paragraph of runs, wrapping as one; code coloured as Xcode colours it, in its light
          // or dark palette, and a diff's lines on their grounds, selectable.
          "Styled text" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let a = Attributes::new();
            let mut prose = AttributedString::new();
            prose.push("Runs ", a).push("in bold", a.weight(Weight::Bold)).push(", ", a);
            prose.push("italic", a.italic()).push(", ", a).push("colour", a.color(t.accent()));
            prose.push(", ", a).push("code", a.design(Design::Monospaced)).push(", ", a);
            prose.push("lines", a.underline(LinePattern::Solid)).push(" and ", a);
            prose.push("grounds", a.background(alpha(rgb(0xffcc00), 0.4)));
            prose.push(" wrap as one paragraph.", a);

            // Keywords, declarations, numbers and comments.
            let ink =
              |light: u32, dark: u32| a.color(rgb(if t.scheme().is_dark() { dark } else { light }));
            let kw = ink(0x9b2393, 0xfc5fa3).weight(Weight::Semibold);
            let (name, lit, note) =
              (ink(0x0f68a0, 0x41a1c0), ink(0x1c00cf, 0xd0bf69), ink(0x5d6c79, 0x6c7986));
            let mut code = AttributedString::new();
            code.push("fn ", kw).push("main", name).push("() {\n  ", a);
            code.push("let ", kw).push("n = ", a).push("42", lit);
            code.push(";  ", a).push("// the answer", note).push("\n}", a);

            let (gone, added) =
              (a.background(alpha(t.danger(), 0.18)), a.background(alpha(t.success(), 0.18)));
            let mut diff = AttributedString::new();
            diff.push("- let n = ", gone).push("41", a.background(alpha(t.danger(), 0.4)));
            diff.push(";\n", gone).push("+ let n = ", added);
            diff.push("42", a.background(alpha(t.success(), 0.4))).push(";", added);

            let mono = TextStyle::new(Font::mono(12.0), t.text());
            ui.col(Style::new().w(px(300.0)).gap(10.0), |ui| {
              ui.text(&prose, t.body());
              _ = ui.selectable_text(&code, mono);
              ui.text(&diff, mono);
            });
          }),

          // A link in it opens on a click, the pointing hand over it.
          "Selectable text" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let a = Attributes::new();
            let mut linked = AttributedString::from("Read the ");
            let url = "https://github.com/vladkens/nimbo";
            linked.push_link("docs", url, a.color(t.link()).underline(LinePattern::Solid));
            linked.push(" on GitHub.", a);
            ui.col(Style::new().w(px(300.0)).gap(6.0), |ui| {
              _ = ui.selectable_text("Select this text and copy it.", t.body());
              _ = ui.selectable_text(&linked, t.body());
            });
          }),

          // A press past the line's end, under it or in the padding selects from the nearest
          // character, the I-beam over all of the box.
          "Selection area" => Self::variants(ui, Shown::Plain, |ui| {
            let t = ui.theme();
            let area = Style::new().w(px(300.0)).h(px(80.0)).pad(12.0).radius(6.0);
            ui.selection_area(area.border(1.0, t.line()), |ui| {
              _ = ui.selectable_text("Drag from anywhere in the box.", t.body());
            });
          }),

          "Link" => Self::variants(ui, Shown::Plain, |ui| {
            ui.link("Learn more…");
          }),
          "Image" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            for icon in [Icon::GEAR, Icon::FOLDER, Icon::TRASH, Icon::INFO] {
              ui.icon(icon.stroke(1.6), 20.0, t.text());
            }
          }),

          // What a label shows, a text and an icon, built in a text style as a look would.
          "Label content" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            let id = Id::of("label content");
            let labels: [Content; 3] =
              [Icon::FOLDER.into(), "Data folder".into(), Icon::INFO.into()];
            for (k, label) in labels.into_iter().enumerate() {
              label.build(ui.with_id(id.key(k)), t.label());
            }
          }),

          "Photo" => Self::variants(ui, Shown::Alone, |ui| {
            let t = ui.theme();
            // Stretched to its box, then in its aspect: filling a square, fitting it.
            if let Some(photo) = &self.photo {
              ui.image(photo, Style::new().w(px(120.0)).h(px(80.0)));
              let square = Style::new().w(px(80.0)).h(px(80.0)).bg(t.panel());
              ui.aspect_ratio(ContentMode::Fill).image(photo, square);
              ui.aspect_ratio(ContentMode::Fit).image(photo, square);
            }
          }),
          _ => unreachable!("{name} is not a text block"),
        }
      }
    }
  }

  use nimbo::{Align, ControlSize, Style, Ui, grow, px};

  pub use self::modifiers::{LOG, WATCHED, Watched};
  pub use self::presentation::{CARD_CONFIG, Card, Close, EXTRA, Extra, Track, tray};
  use super::{ALERT, Block, DIALOG, Gallery, SIZES};

  /// The variants a block shows: itself alone (layout and text, which nothing disables); as it is
  /// and disabled; and at each size too.
  #[derive(Clone, Copy, PartialEq, Eq)]
  enum Shown {
    Alone,
    Plain,
    Sized,
  }

  /// A line of widgets, `gap` apart, centred on each other.
  fn line(gap: f32) -> Style {
    Style::new().gap(gap).align(Align::Start, Align::Center)
  }

  impl Gallery {
    /// Builds the block's variants with `f`: a labelled line each, keyed apart; disabled by
    /// [Ui::disabled] and sized by [Ui::control_size] on the line.
    fn variants(ui: &mut Ui, shown: Shown, mut f: impl FnMut(&mut Ui)) {
      let t = ui.theme();
      let sizes = [(ControlSize::Small, "Small"), (ControlSize::Large, "Large")];
      let sizes = if shown == Shown::Sized { &sizes[..] } else { &[] };
      if shown == Shown::Alone {
        ui.row(line(10.0).w(grow()), f);
        return;
      }

      ui.col(Style::new().w(grow()).gap(12.0), |ui| {
        let put = |ui: &mut Ui, k: &str, f: &mut dyn FnMut(&mut Ui)| {
          ui.key(k).row(line(12.0).w(grow()), |ui| {
            ui.frame(px(64.0), None).text(k, t.muted().nowrap());
            ui.row(line(10.0).w(grow()), f);
          });
        };
        put(ui, "Enabled", &mut f);
        ui.disabled(true).col(Style::new().w(grow()), |ui| put(ui, "Disabled", &mut f));
        for &(size, k) in sizes {
          ui.control_size(size).col(Style::new().w(grow()), |ui| put(ui, k, &mut f));
        }
      });
    }

    /// The live block `b`, built by its group's module.
    pub(super) fn demo(&mut self, ui: &mut Ui, b: &Block) {
      match b.group {
        "Layout" => self.layout(ui, b.name),
        "Text" => self.text(ui, b.name),
        "Controls" => self.controls(ui, b.name),
        "Form" => self.form(ui, b.name),
        "List" => self.list(ui, b.name),
        "Charts" => self.charts(ui, b.name),
        "Containers" => self.containers(ui, b.name),
        "Presentation" => self.presentation(ui, b.name),
        // Modifiers, the last group.
        _ => self.modifiers(ui, b.name),
      }
    }
  }
}

pub mod canvas {
  //! The Canvas page, out of the table: drawing into the frame (shapes, text in fonts and
  //! scripts) and raw input (the pointer and keys as [App::event] gets them, before any widget).
  //! And the pacing scene, `gallery pace`, which `make pace` measures in a window.

  use std::f32::consts::TAU;
  use std::time::{Duration, Instant};

  use nimbo::{
    App, Axis, Color, Cx, Event, Font, Frame, Id, Point, Quad, Rect, Shortcut, Size, Style,
    TextStyle, Ui, Weight, alpha, grow, px, rgb,
  };

  use super::Gallery;

  /// The pad that shows the raw pointer and keys.
  pub const PAD: &str = "pad";
  const RED: Color = rgb(0xe5484d);
  const BLUE: Color = rgb(0x3b82f6);
  const GREEN: Color = rgb(0x30a46c);
  const AMBER: Color = rgb(0xf5a524);

  /// What the pad saw: where the pointer is, the presses and the last drag, the last event.
  #[derive(Default)]
  pub struct Pad {
    pub at: Option<Point>,
    pub presses: Vec<Point>,
    pub drag: Vec<Point>,
    pub held: bool,
    pub last: String,
  }

  /// Lines of text: sizes and weights, the monospaced font, then scripts.
  const LINES: [(&str, Font); 8] = [
    ("Regular 11 · The quick brown fox jumps over the lazy dog", Font::ui(11.0)),
    ("Medium 13 · The quick brown fox", Font::ui(13.0).weight(Weight::Medium)),
    ("Bold 20 · Hamburgefonstiv", Font::ui(20.0).weight(Weight::Bold)),
    ("Mono 13 · let x = [0O, 1lI];", Font::mono(13.0)),
    ("Héllo, naïve · Привет, мир · Γειά σου", Font::ui(15.0)),
    ("cafe\u{301} = café · e\u{301}\u{302} · Q\u{302}", Font::ui(15.0)),
    ("Emoji 🚀 🎨 👍🏽 ❤️", Font::ui(15.0)),
    ("漢字 かな カナ 한글", Font::ui(15.0)),
  ];

  impl Gallery {
    /// Raw input for the pad, on the Canvas page: the pointer over it or dragging from it, and
    /// any key no widget used.
    pub fn pad_event(&mut self, cx: &mut Cx, ev: &Event) -> bool {
      let r = cx.rect(Id::of(PAD)).unwrap_or_default();
      let over = |p: Point| r.contains(p);
      let pad = &mut self.pad;
      match ev {
        Event::MouseMove { pos, .. } if pad.held || over(*pos) => {
          pad.at = Some(*pos);
          if pad.held {
            pad.drag.push(*pos);
          }
        }

        Event::MouseDown { pos, clicks, .. } if over(*pos) => {
          (pad.held, pad.drag) = (true, vec![*pos]);
          pad.presses = [&pad.presses[pad.presses.len().saturating_sub(11)..], &[*pos]].concat();
          pad.last = format!("press at {:.0}, {:.0} · click {clicks}", pos.x - r.x, pos.y - r.y);
        }

        Event::MouseUp { .. } if pad.held => pad.held = false,
        Event::KeyDown(k) => {
          let mut s = Shortcut::new(k.key);
          s.mods = k.mods;
          pad.last = format!("key {}{}", s.label(), if k.repeat { " · repeat" } else { "" });
        }

        _ => return false,
      }

      true
    }

    /// The Canvas page: shapes, text and the pad, each a canvas the page draws into.
    pub(super) fn canvas(&mut self, ui: &mut Ui) {
      let t = ui.theme();
      let (ink, card, edge, ground) = (t.text(), t.raised(), t.line(), t.bg());
      let title = TextStyle::new(t.bold().size(20.0), t.text());
      ui.col(Style::new().w(grow()).pad(20.0).gap(10.0), |ui| {
        ui.text("Canvas", title);
        ui.text(
          "ui.canvas(style, |f, r| …): a frame to draw into, at the element's rect",
          t.muted(),
        );
        ui.text("SHAPES", t.section());
        ui.canvas(Style::new().w(px(480.0)).h(px(96.0)), move |f, r| {
          shapes(f, r, [ink, card, edge, ground])
        });

        ui.text("TEXT", t.section());
        ui.canvas(Style::new().w(px(480.0)).h(px(208.0)), move |f, r| {
          let mut y = r.y;
          for (s, font) in LINES {
            y += f.metrics(font).ascent + 8.0;
            f.text(r.x, y, s, font, ink);
            y += f.metrics(font).descent;
          }
        });

        ui.text("POINTER AND KEYS", t.section());
        let pad = &self.pad;
        let (at, presses, drag) = (pad.at, pad.presses.clone(), pad.drag.clone());
        let accent = t.accent();
        ui.id(PAD).canvas(Style::new().w(px(480.0)).h(px(120.0)), move |f, r| {
          f.quad(Quad::new(r, card).radius(8.0).border(1.0, edge));
          f.push_clip(r);
          for (i, p) in presses.iter().enumerate() {
            let k = (i + 1) as f32 / presses.len() as f32;
            f.rect(Rect::new(p.x - 4.0, p.y - 4.0, 8.0, 8.0), alpha(accent, k), 4.0);
          }

          f.polyline(&drag, 2.0, accent);
          if let Some(p) = at {
            f.line(Point::new(r.x, p.y), Point::new(r.x + r.w, p.y), 1.0, alpha(ink, 0.3));
            f.line(Point::new(p.x, r.y), Point::new(p.x, r.y + r.h), 1.0, alpha(ink, 0.3));
          }

          f.pop_clip();
        });
        let last = if pad.last.is_empty() { "Move, press, drag or type" } else { &pad.last };
        ui.id(PAD.to_owned() + "-last").text(last, t.muted());
      });
    }
  }

  /// Rects plain and rounded, a bordered card, a shadowed one (on the opaque ground, as the
  /// raised colour lets a shadow through), gradients, lines, a clipped wave.
  fn shapes(f: &mut Frame, r: Rect, [ink, card, edge, ground]: [Color; 4]) {
    let at = |i: f32| Rect::new(r.x + 8.0 + i * 68.0, r.y + 8.0, 56.0, 56.0);
    f.rect(at(0.0), RED, 0.0);
    f.rect(at(1.0), BLUE, 16.0);
    f.quad(Quad::new(at(2.0), GREEN).radii([16.0, 0.0, 16.0, 0.0]));
    f.quad(Quad::new(at(3.0), card).radius(10.0).border(2.0, edge));
    f.shadow(Rect { y: at(4.0).y + 4.0, ..at(4.0) }, 10.0, 10.0, [0.0, 0.0, 0.0, 0.4]);
    f.quad(Quad::new(at(4.0), ground).radius(10.0).borders([0.0, 0.0, 0.0, 4.0], AMBER));
    f.quad(Quad::new(at(5.0), BLUE).radius(10.0).gradient(GREEN, Axis::Vertical));
    f.quad(Quad::new(at(6.0), RED).radius(10.0).gradient(alpha(RED, 0.0), Axis::Horizontal));
    for (i, w) in [0.5, 1.0, 2.0, 4.0].into_iter().enumerate() {
      let y = r.y + 76.0 + i as f32 * 5.0;
      f.line(Point::new(r.x + 8.0, y), Point::new(r.x + 196.0, y), w, ink);
    }

    let panel = Rect::new(r.x + 212.0, r.y + 70.0, 260.0, 24.0);
    f.quad(Quad::new(panel, card).border(1.0, edge));
    f.push_clip(Rect::new(panel.x + 1.0, panel.y + 1.0, panel.w - 2.0, panel.h - 2.0));
    let wave: Vec<Point> = (0..=48)
      .map(|i| {
        let k = i as f32 / 48.0;
        Point::new(panel.x + k * panel.w, panel.y + 12.0 - 18.0 * (k * 3.0 * TAU).sin())
      })
      .collect();
    f.polyline(&wave, 2.0, AMBER);
    f.pop_clip();
  }

  pub const PACE_SIZE: Size = Size::new(320.0, 80.0);
  /// How long the bar moves, from the first frame.
  pub const RUN: Duration = Duration::from_secs(3);
  /// The CPU time each moving frame spends before it paints.
  pub const WORK: Duration = Duration::from_millis(8);
  /// The bar's width; it crosses the window once a second.
  pub const BAR_W: f32 = 40.0;

  /// The pacing scene: a bar slides for [RUN], each frame spending [WORK] of CPU time first, then
  /// all stands still and the loop sleeps. Paced from their start, frames come once per refresh
  /// (60 fps at 60 Hz); from their end, every 16.7 + 8 ms (about 40).
  #[derive(Default)]
  pub struct Pace {
    /// The first frame's time.
    start: Option<Duration>,
    /// Frames painted while moving.
    pub frames: usize,
  }

  impl App for Pace {
    fn paint(&mut self, f: &mut Frame) {
      let start = *self.start.get_or_insert(f.now());
      let t = f.now().saturating_sub(start);
      if t < RUN {
        let busy = Instant::now();
        while busy.elapsed() < WORK {
          std::hint::spin_loop();
        }

        self.frames += 1;
        f.animate();
      }

      f.rect(Rect::new(0.0, 0.0, f.size().w, f.size().h), rgb(0x1c1c1e), 0.0);
      let x = t.min(RUN).as_secs_f32().fract() * (f.size().w - BAR_W);
      f.rect(Rect::new(x, 0.0, BAR_W, f.size().h), BLUE, 0.0);
    }
  }
}

use std::hash::Hash;
use std::path::PathBuf;
use std::time::Duration;

use nimbo::a11y::Role;
use nimbo::activity::Activity;
use nimbo::desktop::{self, DocumentType, Launcher};
use nimbo::hotkey::Hotkeys;
use nimbo::instance::{self, Claim};
use nimbo::open::{OPEN_ARG, Opened};
use nimbo::system::{Change, Display};
use nimbo::{
  AlertAnswer, App, AppInfo, Axes, Bitmap, CMD, ColorScheme, Config, Cx, Date, DateTime, Event,
  Font, Harness, HelpStyle, Hotkey, Id, Key, List, Localizations, Main, Modifiers, Phase, Png,
  Point, Proxy, Rect, Selection, Style, Suggestion, Tag, TextStyle, Ui, UnitPoint,
  UserAttentionType, WindowId, grow, px,
};

pub use self::blocks::{BLOCKS, Block, GROUPS};
pub use self::canvas::{PACE_SIZE, PAD, Pace, Pad};
pub use self::pages::{CARD_CONFIG, Card, Close, EXTRA, Extra, LOG, Track, WATCHED, Watched, tray};

/// The Canvas page's index, after the table's blocks: out of the table and `docs/api.md`.
pub const CANVAS: usize = BLOCKS.len();

pub const SIDEBAR: &str = "sidebar";
pub const PAGE: &str = "page";
/// The page's link that shows the block's whole code.
pub const CODE: &str = "code";
pub const DIALOG: &str = "dialog";
pub const ALERT: &str = "alert";
/// A block alone ([Gallery::only]).
pub const BLOCK: &str = "block";
/// The width of a block's picture.
pub const WIDTH: f32 = 520.0;
/// The gallery's window: the sidebar and a page as wide as the blocks' code, rustfmt's 100
/// columns less the 12 of its indent.
pub const WINDOW: (f32, f32) = (920.0, 640.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
  Small,
  Medium,
  Large,
}

pub const SIZES: [Tag<Size>; 3] = [
  Tag::new(Size::Small, "Small"),
  Tag::new(Size::Medium, "Medium"),
  Tag::new(Size::Large, "Large"),
];

pub struct Gallery {
  /// The block shown, an index into [BLOCKS], or [CANVAS].
  pub page: usize,
  pub sel: Selection,
  /// One block alone, as high as its variants: a picture for `docs/api.md`.
  pub only: bool,
  pub live: bool,
  pub wrap: bool,
  /// The mixed check box's mailboxes.
  pub boxes: [bool; 3],
  pub numbers: bool,
  pub bold: bool,
  pub italic: bool,
  pub zoom: f32,
  /// The page's whole code shown under nimbo's call.
  pub code_open: bool,
  pub level: f32,
  pub size: Size,
  pub view: u8,
  pub name: String,
  /// The window control block's title for the gallery's window.
  pub title: String,
  pub key: String,
  /// The keychain block's last answer.
  pub vault: String,
  pub query: String,
  /// The character palette's field.
  pub message: String,
  /// The date pickers' date.
  pub start: Date,
  /// The time block's now: the clock's, or a moment fixed for its picture.
  pub now: Option<DateTime>,
  /// The timer block's switch and the seconds it counted.
  pub counting: bool,
  pub seconds: u32,
  /// The text field blocks' others, empty at first.
  pub notes: String,
  /// The spell checking block's texts, misspelled.
  pub draft: String,
  pub subject: String,
  pub city: String,
  pub email: String,
  /// The frame block's field.
  pub celsius: String,
  /// The token field's recipients, by address, and the text typed after them.
  pub to: Vec<String>,
  pub typing: String,
  /// The text input suggestions block's city.
  pub place: String,
  /// The field accessories' amount and port.
  pub amount: String,
  pub port: String,
  /// The pointer visibility block's field.
  pub typed: String,
  pub hotkey: Option<Hotkey>,
  pub tab: usize,
  /// The identity block's tiles, in their order.
  pub tiles: [&'static str; 3],
  pub side: f32,
  /// The disclosure group's, open at first.
  pub remotes: bool,
  /// The toolbar's sidebar share.
  pub bar_side: f32,
  /// The list block's, several rows at a time.
  pub rows: Selection,
  /// The list behaviour block's, its second row selected at first.
  pub own_rows: Selection,
  /// The list style blocks' plain and styled lists', their second row selected at first.
  pub styled_rows: [Selection; 2],
  /// The list selection block's, by the crew's ids, Grace at first, and its field.
  pub crew: Selection<u32>,
  pub crew_name: String,
  /// The menu bar's Track ▸ Play, File ▸ New Track and its settings item, run so many times.
  pub plays: usize,
  pub tracks: usize,
  /// The attention block's: whether it cancels its request later, and the kind it asked last.
  pub cancel_attention: bool,
  pub asked: Option<UserAttentionType>,
  /// The way to the main thread in a window; none in the harness.
  pub proxy: Option<Proxy>,
  /// The app icon badge block's count, on the app's icon through [Gallery::proxy].
  pub unread: u32,
  /// The app icon block's, of [APP_ICONS]: the app's own first.
  pub app_icon: usize,
  /// The notification block's last answer.
  pub posted: String,
  /// The permissions block's: Accessibility, as the last Allow… found it.
  trusted: bool,
  /// The global hotkey block's listener, from its first Listen; what came of it, and the presses.
  pub hotkeys: Option<Hotkeys>,
  pub heard: String,
  pub presses: u32,
  /// The paste block's last answer.
  pub paste_said: String,
  /// The insert block's last answer.
  pub insert_said: String,
  /// The launch at login block's switch, and what the OS said.
  pub login: bool,
  pub login_said: String,
  /// The close request block's: the gallery has unsaved changes, and asks before it closes.
  pub unsaved: bool,
  pub asking_close: bool,
  /// The quit request block's: the gallery asks before it quits, and warns on ⌘Q's first press.
  pub ask_quit: bool,
  pub warn_quit: bool,
  /// The alert block's: its alert asks, the last answer.
  pub closing: bool,
  pub closed: Option<AlertAnswer<Close>>,
  /// The gallery's window, for the alert with none; none in the harness.
  pub window: Option<WindowId>,
  /// The files and links the OS opened the gallery with, the latest last.
  pub opened: Vec<Opened>,
  pub settings: usize,
  pub ask: bool,
  pub deleted: usize,
  /// The navigation stack block's path: the documents opened, the last on top.
  pub path: Vec<usize>,
  /// The dialog field block's: a document's name, the dialog's draft of it while it asks.
  pub document: String,
  pub rename: String,
  pub renaming: bool,
  /// The invalid field's and the invalid row's port, out of range at first.
  pub listen: String,
  /// The file importer's last answer.
  pub picked: Vec<PathBuf>,
  pub copied: usize,
  /// The popover's new name for the button and whether it shows.
  pub new_name: String,
  pub naming: bool,
  /// The keyboard shortcut block's ⌘K presses.
  pub counted: usize,
  pub on: bool,
  /// The chart blocks' x under the pointer: an hour's bar, a time of day.
  pub hour: Option<f32>,
  pub reading: Option<f32>,
  /// The activity block's switch and the activity it holds while on.
  pub playing: bool,
  pub awake: Option<Activity>,
  /// The photo block's, decoded by the OS at twice its size in points.
  pub photo: Option<Bitmap>,
  /// The clipboard block's paste: the image decoded, and the HTML.
  pub pasted: Option<Bitmap>,
  pub pasted_html: Option<String>,
  /// The preferred color scheme block's pick ([Main::set_color_scheme]).
  pub scheme: Option<ColorScheme>,
  /// The window level block's: the gallery's window kept above other apps'.
  pub on_top: bool,
  /// The Canvas page's raw input.
  pub pad: Pad,
  /// The system changes block's.
  pub system: Watched,
}

/// The translations: the localized text block's Russian (`--locale ru`).
pub const LOCALES: Localizations = r#"
["Keep the history"]
ru = "Хранить историю"

["{name} is not on disk"]
ru = "{name} нет на диске"

["{n} file"]
en = { one = "{n} file", other = "{n} files" }
ru = { one = "{n} файл", few = "{n} файла", many = "{n} файлов" }
"#;

/// The date pickers' first date, and the time block's day in its picture.
pub const START: Date = Date::new(2026, 11, 27).unwrap();

/// A sunset drawn for the photo block, 240 × 160.
pub const SUNSET: &[u8] = include_bytes!("../tests/images/sunset.jpg");
/// The app icon block's icons: the logo in its colours, the gallery's own first.
pub const APP_ICONS: [(&str, Png); 3] = [
  ("Iris", Png::new(MARK)),
  ("Dawn", Png::new(include_bytes!("../docs/brand/mark-dawn.png"))),
  ("Mint", Png::new(include_bytes!("../docs/brand/mark-mint.png"))),
];
/// The sunset as a PNG, 240 × 160, which the clipboard block copies with HTML and its plain text
/// and the draggable block's image carries.
pub const SUNSET_PNG: &[u8] = include_bytes!("../tests/images/sunset.png");
pub const COPIED_HTML: &str = "<p>A <b>sunset</b> from <i>nimbo</i></p>";
pub const COPIED_TEXT: &str = "A sunset from nimbo";

/// Why `s` is no port, a number from 1 to 65535; `None` when it is one.
fn port_error(s: &str) -> Option<&'static str> {
  let port = s.trim().parse::<u16>().ok().filter(|&p| p > 0);
  port.is_none().then_some("Use a port from 1 to 65535.")
}

/// The token field block's people: their names and addresses.
pub const PEOPLE: [(&str, &str); 6] = [
  ("Ada Lovelace", "ada@example.com"),
  ("Alan Turing", "alan@example.com"),
  ("Annie Easley", "annie@example.com"),
  ("Grace Hopper", "grace@example.com"),
  ("Linus Torvalds", "linus@example.com"),
  ("Margaret Hamilton", "margaret@example.com"),
];

/// The people not in `to` whose name or address has a word starting with `typed`, as suggestions
/// of their address; none for no text.
fn people(typed: &str, to: &[String]) -> Vec<Suggestion<'static, String>> {
  let typed = typed.trim().to_lowercase();
  let starts = |s: &str| s.to_lowercase().split([' ', '@']).any(|w| w.starts_with(&typed));
  let new = |email: &str| !to.iter().any(|a| a == email);
  let found = PEOPLE.iter().filter(|(name, email)| (starts(name) || starts(email)) && new(email));
  let rows = found.map(|&(name, email)| Suggestion::new(email.to_owned(), name).subtitle(email));
  if typed.is_empty() { Vec::new() } else { rows.collect() }
}

/// The person's name for address `a`, else the address.
fn name_of(a: &String) -> String {
  PEOPLE.iter().find(|p| p.1 == a).map_or_else(|| a.clone(), |p| p.0.to_owned())
}

/// The address in `s` ("ada@example.com", "Ada <ada@example.com>"); `None` without one.
fn address(s: &str) -> Option<String> {
  let s = s.trim();
  let inner = s.rsplit_once('<').and_then(|(_, r)| r.strip_suffix('>')).unwrap_or(s);
  inner.contains('@').then(|| inner.trim().to_owned())
}

/// The text input suggestions block's cities.
const CITIES: [&str; 6] = ["Amsterdam", "Athens", "Barcelona", "Berlin", "Lisbon", "London"];

/// The cities starting with `typed`, ignoring case; none for no text.
fn cities(typed: &str) -> Vec<Suggestion<'static, &'static str>> {
  let typed = typed.trim().to_lowercase();
  let found = CITIES.iter().filter(|c| !typed.is_empty() && c.to_lowercase().starts_with(&typed));
  found.map(|&c| Suggestion::new(c, c)).collect()
}

/// The list selection block's crew: their ids and names.
pub const CREW: [(u32, &str); 5] =
  [(7, "Ada"), (3, "Grace"), (11, "Linus"), (5, "Margaret"), (9, "Rob")];

/// A selection of the row keyed `key`.
fn only<K: Hash + Eq + Clone>(key: K) -> Selection<K> {
  let mut s = Selection::default();
  s.select(key);
  s
}

impl Default for Gallery {
  fn default() -> Self {
    Self {
      page: 0,
      sel: Selection::default(),
      only: false,
      live: true,
      wrap: false,
      boxes: [true, false, false],
      numbers: true,
      bold: true,
      italic: false,
      zoom: 60.0,
      code_open: false,
      level: 30.0,
      size: Size::Medium,
      view: 0,
      name: "Alex".into(),
      title: "Gallery".into(),
      key: "secret".into(),
      vault: "Nothing read yet".into(),
      query: "Switches".into(),
      message: "Lunch at noon?".into(),
      start: START,
      now: None,
      counting: true,
      seconds: 0,
      notes: String::new(),
      draft: "Teh quick brown fox jumpd over the lazy dog. Превет, мир!".into(),
      subject: "Weekly reprot".into(),
      city: String::new(),
      to: vec!["ada@example.com".into(), "grace@example.com".into()],
      typing: String::new(),
      place: String::new(),
      typed: String::new(),
      email: String::new(),
      celsius: "36.6".into(),
      amount: "42.00".into(),
      port: "3000".into(),
      hotkey: Hotkey::parse("ctrl+option+space").ok(),
      tab: 0,
      tiles: ["Inbox", "Drafts", "Sent"],
      side: 0.4,
      remotes: true,
      bar_side: 0.4,
      rows: Selection::default(),
      own_rows: only(1),
      styled_rows: [only(1), only(1)],
      crew: only(CREW[1].0),
      crew_name: CREW[1].1.into(),
      plays: 0,
      tracks: 0,
      cancel_attention: false,
      asked: None,
      proxy: None,
      unread: 0,
      app_icon: 0,
      posted: "Nothing posted yet".into(),
      trusted: false,
      hotkeys: None,
      heard: "Not listening".into(),
      presses: 0,
      paste_said: "Nothing pasted yet".into(),
      insert_said: "Nothing typed yet".into(),
      login: false,
      login_said: String::new(),
      unsaved: false,
      asking_close: false,
      ask_quit: false,
      warn_quit: false,
      closing: false,
      closed: None,
      window: None,
      opened: Vec::new(),
      settings: 0,
      ask: false,
      deleted: 0,
      path: Vec::new(),
      document: "Untitled".into(),
      rename: String::new(),
      renaming: false,
      listen: "80800".into(),
      picked: Vec::new(),
      copied: 0,
      new_name: String::new(),
      naming: false,
      counted: 0,
      on: true,
      hour: None,
      reading: None,
      playing: false,
      awake: None,
      photo: Bitmap::decode(SUNSET, 240).ok(),
      pasted: None,
      pasted_html: None,
      scheme: None,
      on_top: false,
      pad: Pad::default(),
      system: Watched::default(),
    }
  }
}

impl Gallery {
  /// The gallery on `page`, alone when `only`.
  pub fn on(page: usize, only: bool) -> Self {
    Self { page, only, ..Self::default() }
  }

  /// The page of the block shown: its name, SwiftUI's and nimbo's lines, then the block live.
  fn page(&mut self, ui: &mut Ui) {
    if self.page == CANVAS {
      ui.id(PAGE).scroll_area(Style::new().w(grow()).h(grow()), |ui| self.canvas(ui));
      return;
    }

    let (t, block) = (ui.theme(), &BLOCKS[self.page]);
    let mono = TextStyle::new(Font::mono(12.0), t.text());
    let dark = t.scheme().is_dark();
    let call = code::colour(block.call, dark);
    let boxed = Style::new().w(grow()).pad(10.0).gap(4.0).radius(8.0).bg(t.raised());

    ui.id(PAGE).scroll_area(Style::new().w(grow()).h(grow()), |ui| {
      ui.col(Style::new().w(grow()).pad(20.0).gap(14.0), |ui| {
        ui.text(block.name, TextStyle::new(t.bold().size(20.0), t.text()));
        ui.col(boxed, |ui| {
          ui.text("SWIFTUI", t.section());
          ui.selectable_text(block.swiftui, mono);
          ui.el(Style::new().h(px(6.0)));

          ui.text("NIMBO", t.section());
          ui.selectable_text(&call, mono);
          ui.el(Style::new().h(px(2.0)));
          let label = if self.code_open { "Hide the code" } else { "The block's code" };
          if ui.id(CODE).link(label).clicked {
            self.code_open = !self.code_open;
          }

          if self.code_open {
            // Its lines as rustfmt wrote them, scrolled sideways on a page narrower than they are.
            let code = code::colour(&code::of(block.name).unwrap_or_default(), dark);
            let lines = Style::new().w(grow()).scroll(Axes::HORIZONTAL);
            ui.scroll_area(lines, |ui| ui.selectable_text(&code, mono.nowrap()));
          }
        });
        self.demo(ui, block);
      });
    });
  }

  /// The sidebar: every block by group, then the Canvas page; the one shown selected.
  fn sidebar(&mut self, ui: &mut Ui) {
    let t = ui.theme();
    let mut starts: Vec<usize> =
      GROUPS.iter().filter_map(|g| BLOCKS.iter().position(|b| b.group == *g)).collect();
    starts.push(CANVAS);
    let head =
      |ui: &mut Ui, g: usize| ui.text(GROUPS.get(g).copied().unwrap_or("Drawing"), t.section());
    let list = List::new(CANVAS + 1, 24.0).sections(&starts, 26.0, &head);
    let list =
      list.selection(&mut self.sel).style(Style::new().w(px(200.0)).h(grow()).bg(t.panel()));
    list.show(ui.id(SIDEBAR), |ui, row| {
      ui.text(BLOCKS.get(row.index).map_or("Canvas", |b| b.name), t.label())
    });
    if let Some(&i) = self.sel.selected() {
      self.page = i;
    }
  }
}

impl App for Gallery {
  fn event(&mut self, cx: &mut Cx, ev: &Event) -> bool {
    if let Event::FileDialog(paths) = ev {
      self.picked = paths.clone();
      return true;
    }

    if let Event::System(change) = ev {
      self.system.saw(*change, cx.now());
      return true;
    }

    // The close request block's unsaved changes: the window stays and asks ([Gallery::closing]).
    if *ev == Event::CloseRequest && self.unsaved {
      self.asking_close = true;
      return true;
    }

    self.page == CANVAS && self.pad_event(cx, ev)
  }

  fn view(&mut self, ui: &mut Ui) {
    // The system's look and the shell's tips, whatever a block set last frame.
    ui.follow_system();
    ui.set_environment::<&dyn HelpStyle>(None);
    self.ask_close(ui);
    let t = ui.theme();
    if self.only {
      ui.fit_window_height(WIDTH, 1.0, 900.0);
      let block = &BLOCKS[self.page];
      ui.id(BLOCK).col(Style::new().w(grow()).pad(20.0).bg(t.bg()), |ui| self.demo(ui, block));
      return;
    }

    if self.sel.is_empty() {
      self.sel.select(self.page);
    }

    ui.row(Style::new().w(grow()).h(grow()).bg(t.bg()), |ui| {
      self.sidebar(ui);
      ui.col(Style::new().w(grow()).h(grow()), |ui| self.page(ui));
    });
  }
}

/// The gallery's source on main, which `docs/api.md` links each block's code in.
const ON_MAIN: &str = "https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs";

/// Where `docs/api.md`'s pictures are: the repo's `assets` branch, which `make api-shots` fills.
pub const PICTURES: &str = "https://raw.githubusercontent.com/vladkens/nimbo/assets/api";

/// `docs/api.md`: per group, each block's SwiftUI line, nimbo's call, a link to its code on main
/// and its picture.
pub fn api_md() -> String {
  let mut out = String::from(
    "# nimbo and SwiftUI\n\n\
     Each building block of nimbo beside its SwiftUI counterpart, as the gallery shows it live \
     (`cargo run --release --example gallery`, a page per block in its variants). A block aims \
     at its SwiftUI counterpart's behaviour and API shape without copying it 1:1. Its line is \
     the call that makes it, taken from the gallery's code for the block, which builds what the \
     picture shows and is a link away. The pictures are the gallery's, in the light appearance, kept on the repo's `assets` branch: `make \
     api-shots` makes them and this file again from the gallery's table \
     (`examples/gallery.rs`), so a block changes there.\n\n\
     On macOS SwiftUI's `List` has neither of the grouped styles (`InsetGroupedListStyle` and \
     `GroupedListStyle` are iOS's): nimbo's `InsetGroupedListStyle` takes the iOS name for the \
     plates of the grouped `Form` (`.formStyle(.grouped)`), which its sections share.\n",
  );
  for g in GROUPS {
    out += &format!("\n## {g}\n");
    for b in BLOCKS.iter().filter(|b| b.group == g) {
      let (name, slug, call) = (b.name, b.slug(), b.call);
      // On main, where this file is, the lines are main's: the gallery's test keeps it fresh.
      let (first, last) = code::lines(name).unwrap_or_default();
      let link = format!("{ON_MAIN}#L{first}-L{last}");
      out += &format!(
        "\n### {name}\n\nSwiftUI: `{}`\n\n```rust\n{call}\n```\n\n[The block's code]({link})\n\n![{name}]({PICTURES}/{slug}.png)\n",
        b.swiftui
      );
    }
  }

  out
}

/// The gallery as the OS knows it: named as the example's window names it (its executable).
pub const INFO: AppInfo = AppInfo::new("gallery", "Gallery");
/// What it opens, for the Open URL block: files of its own type, links of its own scheme.
pub const TYPES: [DocumentType; 1] = [DocumentType::new("application/x-nimbo-gallery", &["nimbo"])];
pub const SCHEMES: [&str; 1] = ["nimbo-gallery"];
const MARK: &[u8] = include_bytes!("../docs/brand/mark-iris.png");

fn main() {
  // What the OS opens it with comes after `--open`: nimbo's, not the gallery's arguments.
  let args = std::env::args_os().skip(1).take_while(|a| a != OPEN_ARG);
  let args: Vec<String> = args.map(|a| a.to_string_lossy().into_owned()).collect();
  match args.first().map(String::as_str) {
    Some("--api") => return print!("{}", api_md()),
    Some("--list") => return BLOCKS.iter().for_each(|b| println!("{}", b.slug())),
    // Windows and Linux: what it opens registered, or no more (macOS: its bundle's Info.plist).
    Some("install") => return install(true),
    Some("uninstall") => return install(false),
    _ => {}
  }

  // The pacing scene alone, for `make pace`.
  if args.first().is_some_and(|a| a == "pace") {
    let cfg = Config::new("pace", PACE_SIZE.w, PACE_SIZE.h).fixed();
    return example::run(cfg, Pace::default(), &args[1..], |_| {});
  }

  // A block's slug first: that block alone; `--page <slug>`: the gallery on its page; `canvas`:
  // on the Canvas page.
  let slug = |a: Option<&String>| a.and_then(|a| BLOCKS.iter().position(|b| b.slug() == *a));
  let (page, only, rest) = match args.first().map(String::as_str) {
    Some("canvas") => (Some(CANVAS), false, &args[1..]),
    Some("--page") => (slug(args.get(1)), false, args.get(2..).unwrap_or_default()),
    _ => match slug(args.first()) {
      Some(i) => (Some(i), true, &args[1..]),
      None => (None, false, &args[..]),
    },
  };

  // The whole gallery in a window is one instance: a second launch hands it what it opens (on
  // Windows and Linux, which start one for each) and ends.
  let window = !only && page != Some(CANVAS) && !rest.iter().any(|a| a == "--shot");
  let instance = match window.then(|| instance::claim(&INFO)) {
    Some(Ok(Claim::Primary(instance))) => Some(instance),
    Some(Ok(Claim::Running)) => {
      return instance::send(&INFO, instance::OPEN).unwrap_or_else(|e| eprintln!("instance: {e}"));
    }
    Some(Err(e)) => {
      eprintln!("instance: {e}");
      None
    }
    None => None,
  };

  let app = Gallery::on(page.unwrap_or(0), only);
  let (w, h) = if only { (WIDTH, 300.0) } else { WINDOW };
  let cfg = Config::new("Gallery", w, h).localizations(LOCALES);
  // Where it was, else at the top: not for one block alone, opened for its picture.
  let cfg =
    if only { cfg } else { cfg.frame_autosave_name("gallery").default_position(UnitPoint::TOP) };
  example::run_with(cfg, app, rest, stage, |main, w| {
    let id = w.id();
    main.set_commands(&Gallery::menu_bar(), move |main, a| chosen(main, id, a));
    let proxy = main.proxy();
    w.with(|g| {
      g.proxy = Some(proxy);
      g.window = Some(id);
    });

    main.on_open(move |main, items| opened(main, id, items.to_vec()));
    main.on_reopen(move |main| main.window::<Gallery>(id).iter().for_each(|w| w.front()));
    if let Some(instance) = instance
      && let Err(e) = main.serve(instance, |_, _| {})
    {
      eprintln!("instance: {e}");
    }
    // The windows hear each change: the hook has nothing outside them to update.
    if let Err(e) = main.watch(&WATCHED, |_, _| {}) {
      eprintln!("gallery: {e}");
    }

    w.with(|g| g.system.read_all());
    tray();
  });
}

/// `gallery install`: registers what the gallery opens, its launcher too on Linux; `uninstall`
/// the other way.
fn install(on: bool) {
  nimbo::attach_console();
  let launcher = Launcher::new(Png::icon(MARK)).document_types(&TYPES).url_schemes(&SCHEMES);
  let done = if on {
    desktop::install(&INFO, &launcher).map(|wrote| if wrote { "installed" } else { "current" })
  } else {
    desktop::uninstall(&INFO).map(|()| "uninstalled")
  };

  match done {
    Ok(done) => println!("gallery: {done}"),
    Err(e) => eprintln!("gallery: {e}"),
  }
}

/// The OS opened the gallery with `items`: shown in window `id`, brought to the front; while the
/// window is busy (a nested loop), from the main loop once it is free.
fn opened(main: &mut Main, id: WindowId, items: Vec<Opened>) {
  let Some(w) = main.window::<Gallery>(id) else { return };
  if w.with(|g| g.open(&items)).is_none() {
    return main.proxy().post(move |main| opened(main, id, items));
  }

  w.front();
}

/// Runs the menu bar's action `a` on the gallery in window `id`; while the window is busy (a
/// nested loop), from the main loop once it is free.
/// The displays block's laptop screen, its menu bar above its windows.
fn laptop() -> Display {
  let mut d = Display::default();
  d.name = "Built-in Retina Display".into();
  (d.frame, d.visible_frame) =
    (Rect::new(0.0, 0.0, 1512.0, 982.0), Rect::new(0.0, 33.0, 1512.0, 949.0));
  d.scale = 2.0;
  d
}

/// The displays block's monitor, to the laptop's left and higher.
fn monitor() -> Display {
  let mut d = Display::default();
  d.name = "DELL U2720Q".into();
  (d.frame, d.visible_frame) =
    (Rect::new(-2560.0, -458.0, 2560.0, 1440.0), Rect::new(-2560.0, -458.0, 2560.0, 1440.0));
  d.scale = 1.0;
  d
}

fn chosen(main: &mut Main, id: WindowId, a: Track) {
  let Some(w) = main.window::<Gallery>(id) else { return };
  if w.with(|g| g.chose(a)).is_none() {
    main.proxy().post(move |main| chosen(main, id, a));
  }
}

/// The state a shot of the page shown, or of its block alone, shows, made by input as a person
/// would: on the Canvas page presses, a drag and a key; a critical request for attention asked; the
/// keychain's secret saved and read; three messages counted on the app's icon; the identity tiles
/// clicked and rotated; the Open URL block opened with a note and a link; the focus block's tile
/// focused; the pointer block's field typed into; the scroll indicators block scrolled, the pointer
/// in it; the frame request block 1.25 seconds on, the timer's three; the custom menu style's menu
/// open, the pointer on its second item; the system changes block with a sleep, a wake, an unlock
/// and the network back; the context menu block's menu open; the time block at 9:41:05 on its day;
/// the spell checking block with a checker played from a word list.
pub fn stage(h: &mut Harness<Gallery>) {
  h.frame();
  match BLOCKS.get(h.app().page).map(|b| b.name) {
    None => {
      let Some(r) = h.rect(Id::of(PAD)) else { return };
      for (x, y) in [(40.0, 30.0), (90.0, 80.0), (150.0, 40.0)] {
        h.click(r.x + x, r.y + y);
      }

      h.press(r.x + 200.0, r.y + 90.0);
      for i in 1..=24 {
        let k = i as f32 / 24.0;
        h.move_to(r.x + 200.0 + 220.0 * k, r.y + 60.0 + 30.0 * (k * 6.0).cos());
      }

      h.release(r.x + 420.0, r.y + 60.0 + 30.0 * 6f32.cos());
      h.move_to(r.x + 330.0, r.y + 40.0);
      h.key(Key::Char('k'), CMD);
    }

    Some("Identity") => {
      for name in ["Drafts", "Drafts", "Sent"] {
        h.click_id(Id::of("identity").key(name));
      }

      if let Some(rotate) = h.find(Role::Button, "Rotate") {
        h.click_id(rotate.id);
      }

      h.leave();
    }

    Some("App attention") => {
      let Some(b) = h.find(Role::Button, "Critical") else { return };
      h.click_id(b.id);
      h.leave();
    }

    Some("Keychain") => {
      for name in ["Save", "Read"] {
        let Some(b) = h.find(Role::Button, name) else { return };
        h.click_id(b.id);
      }

      h.leave();
    }

    Some("App icon badge") => {
      for _ in 0..3 {
        let Some(b) = h.find(Role::Button, "Message comes") else { return };
        h.click_id(b.id);
      }

      h.leave();
    }

    Some("Focus and pointer") => h.set_focus(Some(Id::of("focus and pointer"))),
    // A document opened: its page over the list, with its bar.
    Some("Navigation stack") => {
      if let Some(b) = h.find(Role::Button, "Report") {
        h.click_id(b.id);
      }

      h.leave();
    }

    // The rename dialog open on its field, faded in.
    Some("Dialog field") => {
      if let Some(b) = h.find(Role::Button, "Rename…") {
        h.click_id(b.id);
      }

      h.leave();
      h.wait(std::time::Duration::from_millis(200));
    }

    Some("Custom disclosure style") => {
      if let Some(tags) = h.find(Role::DisclosureTriangle, "TAGS") {
        h.click_id(tags.id);
      }

      h.leave();
    }

    // Typed, the suggestions open under the field.
    Some(name @ ("Token field" | "Text input suggestions")) => {
      let (prompt, typed) = if name == "Token field" { ("To", "a") } else { ("City", "L") };
      let Some(field) = h.find(Role::TextField, prompt) else { return };
      h.click_id(field.id);
      h.type_text(typed);
      h.frame();
    }

    Some("Pointer visibility") => {
      let Some(field) = h.find(Role::TextField, "Type here") else { return };
      h.click_id(field.id);
      h.type_text("Hidden");
    }
    Some("Open URL") => {
      let note = Opened::File("/Users/me/Notes/Ideas.nimbo".into());
      h.app_mut().open(&[note, Opened::Url("nimbo-gallery://block/switch".into())]);
      h.redraw();
    }

    // Its menu open, as drawn where the OS shows none.
    Some("Context menu") => {
      let Some(b) = h.find(Role::Button, "Right-click me") else { return };
      h.right_click(b.rect.x + 24.0, b.rect.y + b.rect.h / 2.0);
      h.frame();
    }

    Some("Scroll indicators") => {
      let Some(line) = h.find(Role::StaticText, "Line 1") else { return };
      let pos = Point::new(line.rect.x + 40.0, line.rect.y + 10.0);
      h.move_to(pos.x, pos.y);
      // Two lines down; the knobs fade in.
      let (delta, mods) = (Point::new(0.0, -48.0), Modifiers::empty());
      let (phase, momentum) = (Phase::Changed, Phase::None);
      h.event(Event::Scroll { pos, delta, precise: true, phase, momentum, mods });
      h.wait(Duration::from_millis(300));
    }

    // A checker of its own: the window's is the system's.
    Some("Spell checking") => {
      let words: &[(&str, &[&str])] = &[
        ("Teh", &["The", "Tea"]),
        ("jumpd", &["jumped", "jumps"]),
        ("Превет", &["Привет"]),
        ("reprot", &["report"]),
      ];
      h.set_misspellings(words);
      h.frame();
    }

    Some("Frame request") => _ = h.wait(Duration::from_millis(1250)),
    Some("Timer") => _ = h.wait(Duration::from_millis(3100)),
    Some("Scroll to") => {
      if let Some(top) = h.find(Role::Button, "Top") {
        h.click_id(top.id);
      }

      h.leave();
    }

    Some("Custom menu style") => {
      h.click_id(Id::of("flat menu"));
      h.frame();
      h.frame();
      if let Some(paste) = h.find(Role::MenuItem, "Paste") {
        h.move_to(paste.rect.x + 30.0, paste.rect.y + paste.rect.h / 2.0);
      }
    }

    // The harness has no system to read: a laptop put to sleep, woken, unlocked, then back on
    // its network.
    Some("System changes") => {
      h.app_mut().system.read = |c| Some(c == Change::Network);
      h.app_mut().system.read_all();
      let changes = [(Change::Sleep, 2.0), (Change::Wake, 9.5), (Change::ScreenLock, 3.0)];
      for (change, after) in changes.into_iter().chain([(Change::Network, 4.5)]) {
        h.wait(Duration::from_secs_f32(after));
        h.event(Event::System(change));
      }
    }
    // The harness reads no displays: a laptop's screen with a monitor to its left.
    Some("Displays") => {
      h.app_mut().system.list = || vec![laptop(), monitor()];
      h.app_mut().system.read_all();
    }
    Some("Time and relative date") => h.app_mut().now = DateTime::new(START, 9, 41, 5),
    _ => {}
  }

  h.frame();
}
