#!/bin/sh
# Builds the spike into target/: WavoIM.app (keyboard type), WavoPalette.app (palette type), ctl.
# SIGN="Developer ID Application: …" signs with that identity, ad hoc otherwise.
set -eu
cd "$(dirname "$0")"
out=target
mkdir -p $out
flags="-O -swift-version 5 -target arm64-apple-macos14 -framework Cocoa -framework InputMethodKit -framework Carbon"
xcrun swiftc $flags im.swift -o $out/im
xcrun swiftc -O -swift-version 5 -target arm64-apple-macos14 -framework Carbon ctl.swift -o $out/ctl
sips -s format tiff -z 32 32 /System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/GenericApplicationIcon.icns --out $out/icon.tiff >/dev/null

# bundle <name> <id suffix> <extra plist xml>
bundle() {
  app=$out/$1.app
  rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp $out/im "$app/Contents/MacOS/$1"
  cp $out/icon.tiff "$app/Contents/Resources/"
  cat > "$app/Contents/Info.plist" <<PL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>$1</string>
  <key>CFBundleIdentifier</key><string>me.vladkens.inputmethod.$2</string>
  <key>CFBundleName</key><string>$1</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSBackgroundOnly</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>InputMethodConnectionName</key><string>$2_Connection</string>
  <key>InputMethodServerControllerClass</key><string>WavoController</string>
  <key>TISInputSourceID</key><string>me.vladkens.inputmethod.$2</string>
  <key>TISIntendedLanguage</key><string>en</string>
  <key>tsInputMethodCharacterRepertoireKey</key><array><string>Latn</string></array>
  <key>tsInputMethodIconFileKey</key><string>icon.tiff</string>
  <key>WavoPortName</key><string>me.vladkens.wavo.$2</string>
  $3
</dict></plist>
PL
  codesign --force --options runtime --sign "${SIGN:--}" "$app"
}
bundle WavoIM wavoim ""
bundle WavoPalette wavopalette "<key>InputMethodType</key><string>palette</string>"
bundle WavoPaletteHidden wavopalettehidden "<key>InputMethodType</key><string>palette</string><key>ComponentInvisibleInSystemUI</key><true/>"
echo built
