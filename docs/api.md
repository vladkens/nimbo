# nimbo and SwiftUI

Each building block of nimbo beside its SwiftUI counterpart, as the gallery shows it live (`cargo run --release --example gallery`, a page per block in its variants). A block aims at its SwiftUI counterpart's behaviour and API shape without copying it 1:1. Its line is the call that makes it, taken from the gallery's code for the block, which builds what the picture shows and is a link away. The pictures are the gallery's, in the light appearance, kept on the repo's `assets` branch: `make api-shots` makes them and this file again from the gallery's table (`examples/gallery.rs`), so a block changes there.

On macOS SwiftUI's `List` has neither of the grouped styles (`InsetGroupedListStyle` and `GroupedListStyle` are iOS's): nimbo's `InsetGroupedListStyle` takes the iOS name for the plates of the grouped `Form` (`.formStyle(.grouped)`), which its sections share.

## Layout

### Row

SwiftUI: `HStack(alignment: .top, spacing: 8) { … }`

```rust
ui.row(Style::new().gap(8.0).align(Align::Start, Align::Start), |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1538-L1551)

![Row](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/row.png)

### Column

SwiftUI: `VStack(alignment: .leading, spacing: 6) { … }`

```rust
ui.col(Style::new().gap(6.0).align(Align::Start, Align::Start), |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1554-L1567)

![Column](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/column.png)

### Grid

SwiftUI: `Grid(horizontalSpacing: 6, verticalSpacing: 6) { GridRow { … } }; .gridCellColumns(2)`

```rust
ui.grid(3, Style::new().w(px(132.0)).gap(6.0), |ui| {
  ui.span(2).row(key, |ui| …);
})
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1570-L1581)

![Grid](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/grid.png)

### Spacer

SwiftUI: `HStack { Text("Notes"); Spacer(); Button("Share") { … } }`

```rust
ui.text("Notes", t.label());
ui.spacer();
ui.button("Share");
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1584-L1602)

![Spacer](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/spacer.png)

### Divider

SwiftUI: `HStack { Text("Cut"); Divider(); Text("Copy") }; VStack { …; Divider(); … }`

```rust
ui.row(…, |ui| { … ui.divider(); … })
ui.col(…, |ui| { … ui.divider(); … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1605-L1623)

![Divider](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/divider.png)

### Scroll view

SwiftUI: `ScrollView(.vertical) { … }`

```rust
ui.scroll_area(Style::new().scroll(Axes::VERTICAL), |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1626-L1637)

![Scroll view](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/scroll-view.png)

### Scroll anchor

SwiftUI: `ScrollView { LazyVStack { … } }.defaultScrollAnchor(.bottom)`

```rust
ui.default_scroll_anchor(UnitPoint::BOTTOM).scroll_area(area, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1640-L1659)

![Scroll anchor](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/scroll-anchor.png)

### Scroll to

SwiftUI: `ScrollViewReader { proxy in Button("Top") { proxy.scrollTo(42, anchor: .top) }; ScrollView { … } }`

```rust
if ui.button("Top").clicked {
  ui.reveal_item(rows, 41, Some(UnitPoint::TOP));
}
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1663-L1692)

![Scroll to](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/scroll-to.png)

### Content margins

SwiftUI: `ScrollView { … }.contentMargins(.top, 28).contentMargins(.bottom, 8)`

```rust
ui.content_margins([28.0, 0.0, 8.0, 0.0], ContentMarginPlacement::Automatic)
  .scroll_area(area, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1694-L1709)

![Content margins](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/content-margins.png)

### Overlay

SwiftUI: `.overlay(alignment: .topTrailing) { … }`

```rust
ui.float(Float::parent().attach(at).anchor(at).offset(-4.0, 4.0)).el(dot)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1711-L1719)

![Overlay](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/overlay.png)

### Box

SwiftUI: `Text("Inbox").padding(.horizontal, 12).frame(width: 180, height: 32, alignment: .leading).background(.quaternary, in: .rect(cornerRadius: 8)).overlay { RoundedRectangle(cornerRadius: 8).stroke(.separator) }`

```rust
let s = Style::new().w(px(180.0)).h(px(32.0)).pad_xy(12.0, 0.0).align(Align::Start, Align::Center);
ui.row(s.radius(8.0).border(1.0, t.line()).bg(t.raised()), |ui| ui.text("Inbox", t.label()))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1721-L1726)

![Box](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/box.png)

## Text

### Text

SwiftUI: `Text("Title").font(.headline).foregroundStyle(.secondary)`

```rust
ui.text("Title", TextStyle::new(t.bold(), t.text()))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3131-L3136)

![Text](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/text.png)

### Localized text

SwiftUI: `Text("Keep the history"); String(localized: "\(name) is not on disk")`

```rust
ui.text(t!("Keep the history"), …)
ui.text(t!("{name} is not on disk", name), …)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3138-L3146)

![Localized text](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/localized-text.png)

### Time and relative date

SwiftUI: `Text(now, format: .dateTime.hour().minute()); Text(then, format: .relative(presentation: .named))`

```rust
f.format_time(at, TimeStyle::Shortened)
then.relative(now, RelativePresentation::Named)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3148-L3173)

![Time and relative date](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/time-and-relative-date.png)

### Line limit

SwiftUI: `Text(path).lineLimit(1).truncationMode(.middle)`

```rust
ui.text(path, t.body().truncation(TruncationMode::Middle))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3175-L3183)

![Line limit](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/line-limit.png)

### Underline

SwiftUI: `Text("WER").underline(pattern: .dot)`

```rust
ui.text(n, t.label().underline(LinePattern::Dot))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3184-L3198)

![Underline](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/underline.png)

### Monospaced digits

SwiftUI: `Text(amount).font(.body.monospacedDigit())`

```rust
ui.text(amount, t.label().font(t.font().monospaced_digit()))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3201-L3215)

![Monospaced digits](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/monospaced-digits.png)

### Styled text

SwiftUI: `Text("fn ").foregroundStyle(.pink).bold() + Text("main").italic(); Text(attributedString).textSelection(.enabled)`

```rust
prose.push("in bold", a.weight(Weight::Bold)).push("italic", a.italic());
ui.text(&prose, t.body())
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3219-L3254)

![Styled text](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/styled-text.png)

### Selectable text

SwiftUI: `Text(log).textSelection(.enabled); Text("Read the [docs](https://…)")`

```rust
ui.selectable_text("Select this text and copy it.", t.body())
linked.push_link("docs", url, a.color(t.link()).underline(LinePattern::Solid))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3257-L3268)

![Selectable text](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/selectable-text.png)

### Selection area

SwiftUI: `NSTextView(isEditable: false, textContainerInset: …), a press anywhere in it selecting`

```rust
ui.selection_area(area.border(1.0, t.line()), |ui| ui.selectable_text("Drag from anywhere in the box.", t.body()))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3272-L3278)

![Selection area](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/selection-area.png)

### Link

SwiftUI: `Link("Learn more", destination: url)`

```rust
ui.link("Learn more…")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3280-L3282)

![Link](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/link.png)

### Image

SwiftUI: `Image(systemName: "gear")`

```rust
ui.icon(icon.stroke(1.6), 20.0, t.text())
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3283-L3288)

![Image](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/image.png)

### Label content

SwiftUI: `Label { Text(title) } icon: { Image(systemName: "folder") }; configuration.label in a style`

```rust
let labels: [Content; 3] = [Icon::FOLDER.into(), "Data folder".into(), Icon::INFO.into()];
label.build(ui, t.label())
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3291-L3299)

![Label content](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/label-content.png)

### Photo

SwiftUI: `Image(nsImage: NSImage(data: file)!).resizable().aspectRatio(contentMode: .fill).frame(width: 80, height: 80).clipped()`

```rust
ui.aspect_ratio(ContentMode::Fill).image(photo, square)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3301-L3310)

![Photo](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/photo.png)

## Controls

### Button

SwiftUI: `Button("Save") { … }.buttonStyle(.borderedProminent)`

```rust
ui.button_style(&BorderedProminentButtonStyle).button("Prominent")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L870-L874)

![Button](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/button.png)

### Button role

SwiftUI: `Button("Delete", role: .destructive) { … }`

```rust
Button::new("Delete").role(ButtonRole::Destructive).show(ui)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L875-L879)

![Button role](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/button-role.png)

### Icon button

SwiftUI: `Button { Image(systemName: "trash") }.buttonStyle(.borderless)`

```rust
ui.icon_button(Icon::TRASH)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L881-L884)

![Icon button](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/icon-button.png)

### Labeled icon

SwiftUI: `Image("fetch", label: Text("Fetch"))`

```rust
const FETCH: Icon = Icon::new("M5 12a7 7 0 0 1 12.2-4.7…").label(t!("Fetch"));
ui.icon_button(FETCH)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L887-L894)

![Labeled icon](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/labeled-icon.png)

### Button style

SwiftUI: `HStack { Button("Cut") { … }; Button("Copy") { … } }.buttonStyle(.borderless)`

```rust
ui.button_style(&BorderlessButtonStyle).row(row, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L897-L904)

![Button style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/button-style.png)

### Custom button style

SwiftUI: `struct Pill: ButtonStyle { func makeBody(configuration: Configuration) -> some View { configuration.label.padding(…).background(…) } }`

```rust
impl ButtonStyle for Pill {
  fn make_body(&self, ui: &mut Ui, mut c: ButtonConfiguration) { … }
}
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L905-L924)

![Custom button style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-button-style.png)

### Switch

SwiftUI: `Toggle("Live", isOn: $live)`

```rust
ui.toggle(&mut self.live, "Live")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L926-L928)

![Switch](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/switch.png)

### Check box

SwiftUI: `Toggle("Wrap", isOn: $wrap).toggleStyle(.checkbox)`

```rust
ui.toggle_style(&CheckboxToggleStyle).toggle(&mut self.wrap, "Wrap")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L929-L931)

![Check box](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/check-box.png)

### Button toggle

SwiftUI: `Toggle("Bold", isOn: $bold).toggleStyle(.button)`

```rust
ui.toggle_style(&ButtonToggleStyle).toggle(&mut self.bold, "Bold")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L932-L935)

![Button toggle](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/button-toggle.png)

### Toggle style

SwiftUI: `VStack { Toggle("Wrap", …); Toggle("Numbers", …) }.toggleStyle(.checkbox)`

```rust
ui.toggle_style(&CheckboxToggleStyle).col(Style::new().gap(6.0), |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L938-L944)

![Toggle style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/toggle-style.png)

### Custom toggle style

SwiftUI: `struct Dot: ToggleStyle { func makeBody(configuration: Configuration) -> some View { HStack { Circle()…; configuration.label } } }`

```rust
impl ToggleStyle for Dot {
  fn make_body(&self, ui: &mut Ui, mut c: ToggleConfiguration) { … }
}
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L945-L969)

![Custom toggle style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-toggle-style.png)

### Slider

SwiftUI: `Slider(value: $zoom, in: 0...200)`

```rust
ui.slider(&mut self.zoom, 0.0..=200.0)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L972-L975)

![Slider](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/slider.png)

### Slider steps

SwiftUI: `Slider(value: $level, in: 10...90, step: 10) { … } tick: { v in SliderTick(v) { … } }`

```rust
Slider::new(&mut self.level, 10.0..=90.0).step(10.0).show(ui)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L976-L981)

![Slider steps](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/slider-steps.png)

### Slider style

SwiftUI: `Slider(value: $zoom, in: 0...200) (SwiftUI has no slider style)`

```rust
ui.slider_style(&PlainSliderStyle).col(Style::new().w(grow()), |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L984-L991)

![Slider style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/slider-style.png)

### Custom slider style

SwiftUI: `struct Meter: ProgressViewStyle { … } (SwiftUI has no slider style)`

```rust
impl SliderStyle for Meter {
  fn make_body(&self, ui: &mut Ui, c: SliderConfiguration) { … }
}
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L992-L1020)

![Custom slider style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-slider-style.png)

### Picker

SwiftUI: `Picker("Size", selection: $size) { …; Divider(); … }`

```rust
Picker::new(&mut self.size).options(&SIZES).show(ui)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1022-L1025)

![Picker](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/picker.png)

### Segmented picker

SwiftUI: `Picker(…) { … }.pickerStyle(.segmented)`

```rust
ui.picker_style(&SegmentedPickerStyle).picker(&mut self.view, &views)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1026-L1033)

![Segmented picker](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/segmented-picker.png)

### Radio group

SwiftUI: `Picker(…) { … }.pickerStyle(.radioGroup); .horizontalRadioGroupLayout()`

```rust
ui.picker_style(&RadioGroupPickerStyle).picker(&mut self.size, &SIZES)
ui.picker_style(&RadioGroupPickerStyle).horizontal_radio_group_layout().picker(…)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1036-L1043)

![Radio group](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/radio-group.png)

### Picker style

SwiftUI: `VStack { Picker(…) { … } }.pickerStyle(.inline); Picker(…) { … }`

```rust
ui.picker_style(&InlinePickerStyle).row(row, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1046-L1052)

![Picker style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/picker-style.png)

### Custom picker style

SwiftUI: `struct Chips: PickerStyle (SwiftUI's is closed: its styles are the system's)`

```rust
impl PickerStyle for Chips {
  fn make_body(&self, ui: &mut Ui, mut c: PickerConfiguration) { … }
}
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1053-L1082)

![Custom picker style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-picker-style.png)

### Text field

SwiftUI: `TextField("Name", text: $name)`

```rust
ui.text_field(&mut self.name, "Name")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1084-L1086)

![Text field](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/text-field.png)

### Multi-line field

SwiftUI: `TextField("Notes", text: $notes, axis: .vertical)`

```rust
TextField::new(&mut self.notes, "Notes").axis(Axis::Vertical).show(ui)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1088-L1091)

![Multi-line field](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/multi-line-field.png)

### Spell checking

SwiftUI: `TextEditor(text: $draft) (checks by default; SwiftUI has no spell checking modifier)`

```rust
ui.spell_checking(true).text_field(&mut self.subject, "Subject")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1094-L1100)

![Spell checking](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/spell-checking.png)

### Invalid field

SwiftUI: `TextField("Port", text: $port) (SwiftUI has no invalid state; an app draws its own)`

```rust
let error = port_error(&self.listen);
ui.invalid(error).text_field(&mut self.listen, "Port")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1104-L1107)

![Invalid field](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/invalid-field.png)

### Secure field

SwiftUI: `SecureField("Password", text: $key)`

```rust
ui.secure_field(&mut self.key, "Password")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1109-L1111)

![Secure field](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/secure-field.png)

### Keychain

SwiftUI: `SecItemAdd(query, nil); SecItemCopyMatching(query, &item); SecItemDelete(query) (Security; SwiftUI has none)`

```rust
keychain::set("com.example.gallery", "ann", &self.key)
keychain::get("com.example.gallery", "ann")
keychain::delete("com.example.gallery", "ann")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1115-L1145)

![Keychain](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/keychain.png)

### Search field

SwiftUI: `.searchable(text: $query)`

```rust
ui.search_field(&mut self.query, "Search")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1147-L1149)

![Search field](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/search-field.png)

### Field accessories

SwiftUI: `TextField(…).overlay(alignment: .trailing) { Text("USD") } (SwiftUI has no accessory slot)`

```rust
TextField::new(&mut self.amount, "Amount").leading("$").trailing("USD").show(ui)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1152-L1163)

![Field accessories](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/field-accessories.png)

### Date picker

SwiftUI: `DatePicker("Start", selection: $start, in: ...end, displayedComponents: .date)`

```rust
DatePicker::new(&mut self.start).range(..=end).show(ui)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1167-L1170)

![Date picker](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/date-picker.png)

### Date picker style

SwiftUI: `DatePicker(…).datePickerStyle(.field)`

```rust
ui.date_picker_style(&FieldDatePickerStyle).date_picker(&mut self.start)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1171-L1175)

![Date picker style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/date-picker-style.png)

### Graphical date picker

SwiftUI: `DatePicker("Start", selection: $start, in: ...end, displayedComponents: .date).datePickerStyle(.graphical)`

```rust
let picker = DatePicker::new(&mut self.start).range(..=end);
picker.show(ui.date_picker_style(&GraphicalDatePickerStyle))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1179-L1183)

![Graphical date picker](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/graphical-date-picker.png)

### Character palette

SwiftUI: `NSApp.orderFrontCharacterPalette(nil), Edit ▸ Emoji & Symbols (AppKit; SwiftUI has none)`

```rust
ui.character_palette()
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1187-L1192)

![Character palette](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/character-palette.png)

### Text field style

SwiftUI: `VStack { TextField("Name", text: $name); TextField("City", text: $city) }.textFieldStyle(.plain)`

```rust
ui.text_field_style(&PlainTextFieldStyle).col(col, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1195-L1202)

![Text field style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/text-field-style.png)

### Custom text field style

SwiftUI: `struct Underline: TextFieldStyle { func _body(configuration: TextField<_Label>) -> some View { configuration.padding(…).overlay(alignment: .bottom) { … } } }`

```rust
impl TextFieldStyle for Underline {
  fn make_body(&self, ui: &mut Ui, mut c: TextFieldConfiguration) { … c.is_invalid() … f.get_invalid() … }
} // ui.text_field_style(&Underline).search_field(…) too
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1203-L1233)

![Custom text field style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-text-field-style.png)

### Progress

SwiftUI: `ProgressView(value: 0.42)`

```rust
ui.progress(Some(0.42))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1235-L1238)

![Progress](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/progress.png)

### Activity

SwiftUI: `ProcessInfo.processInfo.beginActivity(options: .idleDisplaySleepDisabled, reason: "Playing a video") (Foundation; SwiftUI has none)`

```rust
let display = ActivityOptions::IDLE_DISPLAY_SLEEP_DISABLED;
self.awake = self.playing.then(|| activity::begin(display, "Playing a video"))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1241-L1246)

![Activity](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/activity.png)

### Spinner

SwiftUI: `ProgressView()`

```rust
ui.spinner()
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1248-L1250)

![Spinner](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/spinner.png)

### Badge

SwiftUI: `.badge("New")`

```rust
ui.badge("New", Tone::Accent)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1251-L1257)

![Badge](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/badge.png)

### Hotkey recorder

SwiftUI: `KeyboardShortcut (SwiftUI has no recorder)`

```rust
ui.hotkey_recorder(&mut self.hotkey)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1259-L1266)

![Hotkey recorder](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/hotkey-recorder.png)

### Control behavior

SwiftUI: `Button(action:) { … }.buttonStyle(MyStyle()), a look of the app's own`

```rust
let b = ui.button_behavior(id);
ui.control(&b).canvas(s, move |f, r| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1269-L1291)

![Control behavior](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/control-behavior.png)

### Help marks

SwiftUI: `Image(systemName: "info.circle").help(tip); HelpLink { … }`

```rust
ui.help(…).info_button()
ui.help(…).help_button()
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1293-L1297)

![Help marks](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/help-marks.png)

## Form

### Section

SwiftUI: `Section { … } header: { … } footer: { … }`

```rust
let section = Section::new(head).footer("Kept until you clear it.");
ui.form_section(&fs, section, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1322-L1336)

![Section](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/section.png)

### Group box

SwiftUI: `HStack { GroupBox("Screen time") { Text("7h 42m") }; GroupBox("Most used") { … } }`

```rust
ui.group_box(&fs, "Screen time", |ui| { … });
ui.group_box(&fs, "Most used", |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1338-L1352)

![Group box](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/group-box.png)

### Form row

SwiftUI: `LabeledContent { Toggle(isOn: $on) {} } label: { Text(title); Text(subtitle) }`

```rust
FormRow::new("Open at login").caption("Starts with your Mac, in the menu bar.")
ui.form_row(&fs, row, |ui| ui.toggle(&mut self.on, ()))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1354-L1364)

![Form row](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/form-row.png)

### Composed label

SwiftUI: `label: { Text(name); Text("New").badge(…) }`

```rust
let label = |ui: &mut Ui, s: TextStyle| {
  ui.text("gigaam-v3", s.line_limit(1)); … ui.badge("Recommended", Tone::Accent);
};
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1366-L1386)

![Composed label](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/composed-label.png)

### Row tile

SwiftUI: `Label { Text(title) } icon: { Image(systemName: "folder") }`

```rust
let row = FormRow::new("Data folder").caption("~/Library/Application Support");
ui.form_row(&fs, row.tile(Icon::FOLDER), |ui| ui.button("Show"))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1388-L1397)

![Row tile](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/row-tile.png)

### Invalid row

SwiftUI: `LabeledContent("Port") { TextField(…) }; Text(error).foregroundStyle(.red) under it (System Settings' message; SwiftUI has no invalid state)`

```rust
let error = port_error(&self.listen);
ui.invalid(error).form_row(&fs, FormRow::new("Port"), |ui| ui.text_field(&mut self.listen, ""))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1400-L1412)

![Invalid row](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/invalid-row.png)

### Row footer

SwiftUI: `Section { VStack { Toggle(…); Slider(…) } }`

```rust
let footer = |ui: &mut Ui, _: TextStyle| { … };
let row = FormRow::new(&name).caption("Only on battery.").footer(footer);
ui.form_row(&fs, row, |ui| ui.toggle(&mut self.on, ()))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1414-L1430)

![Row footer](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/row-footer.png)

### Disclosure

SwiftUI: `DisclosureGroup("Other models") { … }`

```rust
let row = FormRow::new("Other models").caption("2 more");
ui.form_disclosure(&fs, row, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1432-L1443)

![Disclosure](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/disclosure.png)

### Toolbar tabs

SwiftUI: `TabView(selection: $page) { General().tabItem { Label("General", systemImage: "gear") }.tag(Page.general) } in a Settings scene`

```rust
let tabs = [Tag::new(0, "General").icon(Icon::GEAR), …];
ui.toolbar_tabs(&fs, &mut self.tab, &tabs)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1445-L1451)

![Toolbar tabs](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/toolbar-tabs.png)

### Footer

SwiftUI: `HelpLink { … } at a pane's end`

```rust
ui.help("Help on these settings").form_footer(&fs, |ui| _ = ui.button("Reset All…"))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1452-L1461)

![Footer](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/footer.png)

### About

SwiftUI: `Bundle.main.infoDictionary?["CFBundleShortVersionString"]; NSApp.orderFrontStandardAboutPanel(options: [.credits: credits]); ProcessInfo.processInfo.operatingSystemVersionString; URL.documentsDirectory`

```rust
AppInfo::new("com.example.gallery", "Gallery").version(env!("CARGO_PKG_VERSION")).credits(&CREDITS)
os::pretty_name(); os::version()
paths::documents(); paths::logs_dir(id); paths::temp_dir()
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1465-L1516)

![About](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/about.png)

## List

### List

SwiftUI: `List(items, selection: $sel) { … }`

```rust
let list = List::new(40, 22.0).multi().selection(&mut self.rows);
list.show(ui, |ui, row| …)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1748-L1753)

![List](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/list.png)

### List selection

SwiftUI: `List(crew, selection: $picked) { Text($0.name) }.onChange(of: picked) { name = … }`

```rust
let list = List::new(CREW.len(), 22.0).key(&key).selection(&mut self.crew);
if list.show(ui, |ui, row| …).changed { self.crew_name = …self.crew.selected()… }
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1830-L1841)

![List selection](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/list-selection.png)

### List sections

SwiftUI: `Section(header:) in a List; .listStyle(…)`

```rust
let list = List::new(6, 30.0).sections(&[0, 3], 24.0, &head);
list.show(ui.list_style(&InsetGroupedListStyle), |ui, row| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1843-L1851)

![List sections](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/list-sections.png)

### List style

SwiftUI: `List(items, selection: $sel) { … }.listStyle(.plain)`

```rust
let plain = List::new(40, 22.0).style(frame).selection(plain_rows);
plain.show(ui.list_style(&PlainListStyle), |ui, row| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1757-L1772)

![List style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/list-style.png)

### Custom list style

SwiftUI: `struct Stripes: ListStyle (SwiftUI's has no public makeBody)`

```rust
impl ListStyle for Stripes {
  fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: ListConfiguration<'_, 'a>) { … }
}
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1773-L1803)

![Custom list style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-list-style.png)

### List behavior

SwiftUI: `List(rows, selection: $sel) { … }.listRowBackground(…)`

```rust
let b = ui.list_behavior(id, ListRows::new(40, 22.0), &mut self.own_rows, &key);
ui.list_rows(&b, |ui, i, k| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1806-L1826)

![List behavior](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/list-behavior.png)

## Charts

### Bar chart

SwiftUI: `Chart(hours) { BarMark(x: .value("Hour", $0.hour), y: .value("Minutes", $0.minutes)).annotation(position: .top) { … } }.chartXSelection(value: $hour)`

```rust
ui.chart(style, |c| { let at = c.x_selection(&mut self.hour); … })
c.bar_mark(x..x + 1.0, m).opacity(0.45)
c.bar_mark(…).annotation(AnnotationPosition::Top, …)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L414-L437)

![Bar chart](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/bar-chart.png)

### Line chart

SwiftUI: `Chart(readings) { LineMark(x: .value("Hour", $0.hour), y: .value("°C", $0.celsius), series: …); RuleMark(x: selected).annotation(position: .bottom) { … } }.chartYAxis { AxisMarks(position: .leading) }`

```rust
c.x_scale(0.0..24.0).y_axis(AxisMarks::automatic().position(AxisMarkPosition::Leading));
c.line_mark(x, y).series(part);
c.rule_mark_x(x).annotation(AnnotationPosition::Bottom, …)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L439-L467)

![Line chart](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/line-chart.png)

## Containers

### Tabs

SwiftUI: `TabView { … }`

```rust
Tabs::new(&mut self.tab, &["General", "Advanced"]).show(ui, |ui, i| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L494-L500)

![Tabs](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/tabs.png)

### Split

SwiftUI: `HSplitView { … }`

```rust
Split::new(Axis::Horizontal).ratio(&mut self.side).show(ui, |ui, pane| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L503-L521)

![Split](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/split.png)

### Navigation split

SwiftUI: `NavigationSplitView { Sidebar().navigationSplitViewColumnWidth(min: 80, ideal: 104, max: 180) } detail: { … }`

```rust
let split = Split::navigation().ratio(&mut self.side).min(80.0, 80.0);
split.max(180.0, f32::INFINITY).show(ui, |ui, pane| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L523-L540)

![Navigation split](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/navigation-split.png)

### Navigation stack

SwiftUI: `NavigationStack(path: $path) { List { NavigationLink(name, value: i) }.navigationDestination(for: Int.self) { … } }`

```rust
ui.navigation_stack(&self.path.clone(), |ui| match self.path.last().copied() { … })
if ui.navigation_bar(title, |ui| …).clicked { self.path.pop(); }
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L544-L579)

![Navigation stack](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/navigation-stack.png)

### Custom split style

SwiftUI: `struct Groove: SplitStyle (SwiftUI's split views have no style; AppKit's NSSplitView.dividerStyle)`

```rust
impl SplitStyle for Groove {
  fn make_body(&self, ui: &mut Ui, c: SplitConfiguration) { … }
}
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L581-L612)

![Custom split style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-split-style.png)

### Toolbar

SwiftUI: `Detail().toolbar { ToolbarItem(placement: .principal) { … }; ToolbarItem(placement: .primaryAction) { … } } in a NavigationSplitView`

```rust
ui.toolbar(|ui| …)
ui.toolbar_item(ToolbarItemPlacement::Principal, |ui| ui.label("Notes"))
ui.toolbar_item(ToolbarItemPlacement::PrimaryAction, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L617-L645)

![Toolbar](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/toolbar.png)

### Navigation title

SwiftUI: `Detail().navigationTitle("Activity").toolbarTitleDisplayMode(.inlineLarge)`

```rust
ui.toolbar_title_display_mode(ToolbarTitleDisplayMode::InlineLarge)
  .navigation_title("Activity")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L647-L659)

![Navigation title](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/navigation-title.png)

### Unified toolbar

SwiftUI: `.windowToolbarStyle(.unified)`

```rust
ui.window_toolbar_style(WindowToolbarStyle::Unified)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L662-L672)

![Unified toolbar](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/unified-toolbar.png)

### Disclosure group

SwiftUI: `DisclosureGroup("Remotes", isExpanded: $open) { … }`

```rust
DisclosureGroup::new("Remotes").expanded(&mut self.remotes).show(ui, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L688-L695)

![Disclosure group](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/disclosure-group.png)

### Custom disclosure style

SwiftUI: `struct Caps: DisclosureGroupStyle { func makeBody(configuration: Configuration) -> some View { … } }`

```rust
impl DisclosureGroupStyle for Caps {
  fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: DisclosureGroupConfiguration<'_, 'a>) { … }
}
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L698-L727)

![Custom disclosure style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-disclosure-style.png)

### Menu

SwiftUI: `Menu("Actions") { Button(…) }`

```rust
ui.menu("Actions", |ui| {
  ui.menu_item("Copy");
})
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L729-L734)

![Menu](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/menu.png)

### Icon menu

SwiftUI: `Menu { Button(…) } label: { Image(systemName: "gearshape") }`

```rust
ui.menu(Icon::GEAR, |ui| {
  ui.menu_item("Copy");
})
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L735-L740)

![Icon menu](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/icon-menu.png)

### Menu indicator

SwiftUI: `HStack { Menu("Actions") { … }; Menu { … } label: { Image(systemName: "ellipsis.circle") } }.menuIndicator(.hidden)`

```rust
ui.menu_indicator(Visibility::Hidden).row(Style::new().gap(10.0), |ui| {
  ui.menu("Actions", …); ui.menu(Icon::MORE, …);
})
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L743-L748)

![Menu indicator](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/menu-indicator.png)

### Custom menu style

SwiftUI: `struct Flat: MenuStyle { func makeBody(configuration: Configuration) -> some View { Menu(configuration) } } (SwiftUI's styles the button; the menu is the system's)`

```rust
impl MenuStyle for Flat { fn make_item(&self, ui: &mut Ui, c: MenuItemConfiguration) { … } }
ui.menu_style(&Flat).menu("Actions", |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L749-L785)

![Custom menu style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-menu-style.png)

### Lazy column

SwiftUI: `ScrollView { LazyVStack { ForEach(0..<1000) { i in … } } }`

```rust
ui.lazy_col(Style::new(), 1000, |i| i, row)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L788-L798)

![Lazy column](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/lazy-column.png)

### Scroll behavior

SwiftUI: `ScrollView { … }.scrollIndicators(.hidden).onScrollGeometryChange(…) { … }`

```rust
let b = ui.scroll_behavior(id, Axes::VERTICAL);
ui.with_id(b.thumb(Axis::Vertical)).float(at).el(thumb)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L801-L823)

![Scroll behavior](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/scroll-behavior.png)

### Scroll indicators

SwiftUI: `NSScroller.knobStyle = .light (AppKit; SwiftUI has none)`

```rust
let red = ScrollerKnob::DARK.color(alpha(t.danger(), 0.6));
ui.set_environment(Some(red))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L826-L840)

![Scroll indicators](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/scroll-indicators.png)

### Stack queries

SwiftUI: `Divider() follows its stack's axis (SwiftUI has no API for it)`

```rust
let (axis, n) = (ui.parent_axis(), ui.child_count());
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L675-L685)

![Stack queries](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/stack-queries.png)

## Presentation

### Alert

SwiftUI: `.alert("Save the changes?", isPresented: $closing) { Button("Save") { … }; Button("Don't Save", role: .destructive) { … }; Button("Cancel", role: .cancel) {} } message: { … }.dialogSuppressionToggle(isSuppressed: $suppressed)`

```rust
let alert = Alert::new("Save the changes?").button("Save", ButtonRole::Confirm, Close::Save)…;
alert.suppression_toggle("Don't ask again").show(ui, &mut self.closing)
main.alert(alert, move |main, a| …)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2555-L2579)

![Alert](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/alert.png)

### Dialog

SwiftUI: `.alert("Delete?", isPresented: $ask) { Button("Delete", role: .destructive) }, drawn in the window`

```rust
Dialog::new("Delete the file?").button("Delete", ButtonRole::Destructive).show(ui, &mut self.ask)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2581-L2594)

![Dialog](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/dialog.png)

### Dialog field

SwiftUI: `.alert("Rename", isPresented: $renaming) { TextField("Name", text: $name); Button("Rename") { … }.disabled(name.isEmpty) }, drawn in the window`

```rust
let d = Dialog::new("Rename the document").text_field(&mut self.rename, "Name");
let d = d.button("Rename", ButtonRole::Confirm).disabled(off);
d.show(ui.invalid(error), &mut self.renaming)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2597-L2620)

![Dialog field](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/dialog-field.png)

### File importer

SwiftUI: `.fileImporter(isPresented: $pick, allowedContentTypes: [.folder], allowsMultipleSelection: true) { result in … }`

```rust
ui.file_dialog(FileDialog::folder("Add Folders").multiple(true))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2624-L2639)

![File importer](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/file-importer.png)

### Popover

SwiftUI: `.popover(isPresented: $naming) { TextField("Name", text: $name) }`

```rust
let r = ui.button("Untitled");
ui.popover(r.id, &mut self.naming, |ui| { ui.text_field(&mut self.new_name, "Name"); })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2641-L2657)

![Popover](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/popover.png)

### Context menu

SwiftUI: `.contextMenu { Button("Copy", systemImage: "doc.on.doc") { … } }`

```rust
let copy = Item::button(Action::Copy, "Copy").icon(Icon::COPY);
ui.context_menu(r.id, || Menu::new(vec![copy, …]))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2659-L2675)

![Context menu](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/context-menu.png)

### Menu bar

SwiftUI: `.commands { CommandMenu("Track") { Button("Play", systemImage: "play.fill") { … } }; CommandGroup(replacing: .newItem) { … } }; Settings { … }`

```rust
main.set_commands(&Gallery::menu_bar(), …)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2710-L2717)

![Menu bar](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/menu-bar.png)

### App attention

SwiftUI: `let r = NSApp.requestUserAttention(.criticalRequest); NSApp.cancelUserAttentionRequest(r) (AppKit; SwiftUI has none)`

```rust
let r = main.request_attention(UserAttentionType::Critical);
main.cancel_attention_request(r?)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2722-L2757)

![App attention](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/app-attention.png)

### App icon badge

SwiftUI: `NSApp.dockTile.badgeLabel = "3" (AppKit; SwiftUI's .badge(3) is a tab's)`

```rust
main.set_badge(Some(self.unread))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2760-L2779)

![App icon badge](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/app-icon-badge.png)

### Notification

SwiftUI: `let c = UNMutableNotificationContent(); c.title = "Export finished"; c.body = "…"; UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: "export", content: c, trigger: nil)) (UserNotifications; SwiftUI has none)`

```rust
let n = Notification::new("Export finished").body("…").id("export");
self.posted = match notification::post(n) { … }
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2783-L2795)

![Notification](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/notification.png)

### Permissions

SwiftUI: `AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt: true]) (ApplicationServices); AVCaptureDevice.authorizationStatus(for: .audio) (AVFoundation); SwiftUI has none`

```rust
permissions::accessibility(); permissions::request_accessibility()
permissions::microphone()
permissions::open_pane(Pane::Microphone)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2799-L2818)

![Permissions](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/permissions.png)

### Global hotkey

SwiftUI: `RegisterEventHotKey(…) (Carbon), an event tap (CGEvent.tapCreate) for a modifier alone; SwiftUI's .keyboardShortcut works only in the app`

```rust
let mut keys = Hotkeys::new(move |edge| { … });
let space = Hotkey::Shortcut(Shortcut::char(' ').option());
keys.set(&[Some(space)]).and_then(|()| keys.start())
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2822-L2845)

![Global hotkey](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/global-hotkey.png)

### Paste into an app

SwiftUI: `NSPasteboard.general.setString(text, forType: .string); CGEvent(keyboardEventSource: nil, virtualKey: 9, keyDown: true) with .maskCommand, posted (ApplicationServices; SwiftUI has none)`

```rust
let target = focus::current();
paste::text("Hello from the gallery", Paste::new(target))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2849-L2872)

![Paste into an app](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/paste-into-an-app.png)

### Launch at login

SwiftUI: `SMAppService.mainApp.register(); SMAppService.mainApp.status (ServiceManagement; SwiftUI has none)`

```rust
autostart::set(&APP, self.login)
autostart::state(&APP)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2876-L2894)

![Launch at login](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/launch-at-login.png)

### Close request

SwiftUI: `func windowShouldClose(_ sender: NSWindow) -> Bool { !edited } (AppKit's NSWindowDelegate; SwiftUI has none); window.close()`

```rust
Event::CloseRequest if self.unsaved => { self.asking_close = true; true }
if alert.show(ui, &mut self.asking_close)… { ui.window().close() }
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2897-L2911)

![Close request](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/close-request.png)

### Quit request

SwiftUI: `func applicationShouldTerminate(_:) -> NSApplication.TerminateReply { .terminateLater }; NSApp.reply(toApplicationShouldTerminate: false) (AppKit; SwiftUI has none)`

```rust
main.on_quit_request(move |main| { main.alert(alert, |main, a| …); false })
main.quit() or main.cancel_quit()
main.set_warn_before_quitting(on)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2914-L2932)

![Quit request](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/quit-request.png)

### Frame autosave

SwiftUI: `window.setFrameAutosaveName("gallery") (AppKit's NSWindow); .defaultPosition(.top)`

```rust
Config::new("Gallery", w, h).frame_autosave_name("gallery").default_position(UnitPoint::TOP)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2934-L2943)

![Frame autosave](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/frame-autosave.png)

### Window control

SwiftUI: `.navigationTitle(title); window.center(), .miniaturize(nil), .zoom(nil), .toggleFullScreen(nil) (AppKit's NSWindow; SwiftUI has none)`

```rust
ui.window().set_title(&self.title);
if ui.button("Zoom").clicked { ui.window().zoom(); }
let s = ui.window().state();
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2947-L2983)

![Window control](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/window-control.png)

### Window level

SwiftUI: `.windowLevel(.floating) (macOS 15+); window.level = .floating (AppKit's NSWindow)`

```rust
Config::new("Note", 240.0, 160.0).window_level(WindowLevel::Floating)
ui.window().set_level(WindowLevel::Floating)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2986-L2997)

![Window level](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/window-level.png)

### Open URL

SwiftUI: `.onOpenURL { url in … }`

```rust
main.on_open(|main, items: &[Opened]| …)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2999-L3022)

![Open URL](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/open-url.png)

### Clipboard

SwiftUI: `NSPasteboard.general.writeObjects([image, html]); .data(forType: .png); .string(forType: .html) (AppKit; SwiftUI's PasteButton takes one type)`

```rust
ui.clipboard().write(Transfer::new().png(SUNSET_PNG).html(COPIED_HTML).text(COPIED_TEXT));
let (image, html) = (cb.read_image(), cb.read_html());
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3025-L3053)

![Clipboard](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/clipboard.png)

### Preferred color scheme

SwiftUI: `.preferredColorScheme(.dark), NSApp.appearance = NSAppearance(named: .darkAqua)`

```rust
main.set_color_scheme(Some(ColorScheme::Dark))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2679-L2707)

![Preferred color scheme](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/preferred-color-scheme.png)

### Tooltip

SwiftUI: `.help("Saves it")`

```rust
ui.help("Saves it").button("Save")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3085-L3087)

![Tooltip](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/tooltip.png)

### Menu bar extra

SwiftUI: `MenuBarExtra("Gallery", systemImage: "square.grid.2x2") { … }.menuBarExtraStyle(.window)`

```rust
tray.on_click(|main, _, icon| _ = main.open(&Config::new("Gallery", 260.0, 136.0).tray_window(icon), Extra));
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3055-L3061)

![Menu bar extra](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/menu-bar-extra.png)

### Overlay card

SwiftUI: `NSPanel(contentRect: …, styleMask: [.borderless, .nonactivatingPanel], …), its level .statusBar, ignoresMouseEvents false, under statusItem.button?.window?.frame, an NSPopover's look, isMovableByWindowBackground (AppKit; SwiftUI's .allowsHitTesting is a view's)`

```rust
let cfg = Config::new("Card", 372.0, 130.0).overlay(Anchor::Icon(icon));
main.open(&cfg.allows_hit_testing(true), Card)
ui.drags_window().callout(ui.tray_icon().map(…), card)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3064-L3084)

![Overlay card](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/overlay-card.png)

### Custom help style

SwiftUI: `.help("Saves it") (SwiftUI has no help style)`

```rust
impl HelpStyle for Note { … }
ui.help_style(&Note);
ui.help("Saves it").button("Save")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L3090-L3106)

![Custom help style](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/custom-help-style.png)

## Modifiers

### Disabled

SwiftUI: `.disabled(true)`

```rust
ui.disabled(true).button("Save")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1963-L1966)

![Disabled](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/disabled.png)

### Control size

SwiftUI: `.controlSize(.small)`

```rust
ui.control_size(ControlSize::Small).button("Save")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1967-L1971)

![Control size](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/control-size.png)

### Frame

SwiftUI: `Text("Celsius").frame(minWidth: 64, alignment: .leading); TextField("", text: $celsius).frame(width: 90); TextField("Name", text: $name).frame(maxWidth: 80)`

```rust
ui.min_frame(64.0, None).label("Celsius")
ui.frame(px(90.0), None).text_field(&mut self.celsius, "")
ui.max_frame(80.0, None).text_field(&mut self.name, "Name")
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1975-L1980)

![Frame](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/frame.png)

### Accessibility label

SwiftUI: `.accessibilityLabel("Reset")`

```rust
ui.a11y_label("Reset").icon_button(Icon::RESET)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1981-L1983)

![Accessibility label](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/accessibility-label.png)

### Keyboard shortcut

SwiftUI: `Button("Count") { … }.keyboardShortcut("k", modifiers: .command)`

```rust
Binding::new(Shortcut::char('k').cmd(), Command::Action("count"))
ui.keymap(KEYS).with_id(id).row(…)
if ui.command(id) == Some(Command::Action("count")) { … }
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L1986-L2000)

![Keyboard shortcut](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/keyboard-shortcut.png)

### Environment

SwiftUI: `.environment(\.tint, .green) { … }; @Environment(\.tint) var tint`

```rust
impl EnvironmentValue for Tint { … }
ui.environment(Tint(t.success())).row(row, |ui| …)
ui.environment_value::<Tint>().0
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2003-L2023)

![Environment](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/environment.png)

### App storage

SwiftUI: `@AppStorage("wrap") var wrap = true; Toggle("Wrap lines", isOn: $wrap)`

```rust
const WRAP: AppStorage<bool> = AppStorage::new("wrap", true);
ui.app_storage(&WRAP, |ui, on| ui.toggle(on, "Wrap lines"))
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2027-L2033)

![App storage](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/app-storage.png)

### Group

SwiftUI: `Group { Button("Save"); Toggle(…) }.disabled(true)`

```rust
ui.disabled(true).group(|ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2036-L2042)

![Group](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/group.png)

### Identity

SwiftUI: `Box().id(item.id); .allowsHitTesting(false)`

```rust
ui.with_id(id).row(tile, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2047-L2067)

![Identity](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/identity.png)

### Focus and pointer

SwiftUI: `.focusable(); .pointerStyle(.link)`

```rust
ui.focusable(true).pointer_style(Cursor::Pointer).row(tile, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2070-L2082)

![Focus and pointer](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/focus-and-pointer.png)

### Pointer visibility

SwiftUI: `.pointerVisibility(.hidden); NSCursor.setHiddenUntilMouseMoves(true)`

```rust
ui.pointer_style(Cursor::Hidden).row(area, |ui| …)
ui.hide_pointer_until_mouse_moves()
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2086-L2095)

![Pointer visibility](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/pointer-visibility.png)

### Widget parts

SwiftUI: `.environment(\.isEnabled, true); .help(tip) on a part`

```rust
ui.environment(Enabled(true)).button("Undo")
let tip = ui.help("Always enabled").take_help();
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2098-L2106)

![Widget parts](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/widget-parts.png)

### Frame request

SwiftUI: `TimelineView(.animation) { context in … }`

```rust
ui.request_frame();
let now = ui.now().as_secs_f32();
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2109-L2124)

![Frame request](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/frame-request.png)

### Timer

SwiftUI: `let timer = Timer.publish(every: 1, on: .main, in: .common).autoconnect(); .onReceive(timer) { _ in seconds += 1 }`

```rust
if self.counting {
  self.seconds += ui.timer(Id::of("seconds"), Duration::from_secs(1));
}
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2128-L2136)

![Timer](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/timer.png)

### Accessibility pair

SwiftUI: `.accessibilityLabeledPair(role: .label, id: "volume", in: ns)`

```rust
ui.a11y_labeled_pair(LabeledPairRole::Label, pair, |ui| ui.label("Volume"))
ui.a11y_labeled_pair(LabeledPairRole::Content, pair, |ui| { … })
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2139-L2146)

![Accessibility pair](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/accessibility-pair.png)

### Accessibility announcement

SwiftUI: `AccessibilityNotification.Announcement("Sent").post()`

```rust
AccessibilityNotification::Announcement("Sent".into()).post(ui)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2149-L2153)

![Accessibility announcement](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/accessibility-announcement.png)

### Updates frequently

SwiftUI: `.accessibilityAddTraits(.updatesFrequently)`

```rust
ui.a11y_add_traits(AccessibilityTraits::UPDATES_FREQUENTLY).text(level, s)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2156-L2161)

![Updates frequently](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/updates-frequently.png)

### Controls theme

SwiftUI: `@Environment(\.controlActiveState) var state`

```rust
let c = ui.controls_theme();
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2164-L2168)

![Controls theme](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/controls-theme.png)

### Color scheme

SwiftUI: `@Environment(\.colorScheme) var colorScheme`

```rust
ui.color_scheme().is_dark()
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2171-L2175)

![Color scheme](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/color-scheme.png)

### Reduce motion

SwiftUI: `@Environment(\.accessibilityReduceMotion) var reduceMotion`

```rust
ui.accessibility_reduce_motion()
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2178-L2183)

![Reduce motion](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/reduce-motion.png)

### System changes

SwiftUI: `.onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.willSleepNotification)) { _ in … }; NWPathMonitor().pathUpdateHandler`

```rust
main.watch(&[Change::Sleep, Change::Wake, Change::ScreenLock, Change::Network], …)
Event::System(Change::Network) => self.online = system::online()
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2186-L2202)

![System changes](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/system-changes.png)

### Displays

SwiftUI: `NSScreen.screens: .frame, .visibleFrame, .backingScaleFactor, .localizedName; NSApplication.didChangeScreenParametersNotification (AppKit; SwiftUI's DisplayProxy is a placement's)`

```rust
for d in system::displays() { … d.visible_frame … }
Event::System(Change::Displays) => self.displays = system::displays()
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2205-L2221)

![Displays](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/displays.png)

### Draggable

SwiftUI: `.draggable(fileURL); .draggable("Hello"); .draggable(image)`

```rust
ui.draggable(sunset_file()).row(chip, |ui| { … })
ui.draggable("Hello from nimbo").row(chip, |ui| …)
ui.draggable(Transfer::new().png(SUNSET_PNG)).image(photo, …)
```

[The block's code](https://github.com/vladkens/nimbo/blob/main/examples/gallery.rs#L2225-L2238)

![Draggable](https://raw.githubusercontent.com/vladkens/nimbo/assets/api/draggable.png)
