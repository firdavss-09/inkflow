# macOS Xcode project — regenerate with the Flutter SDK

`macos/Runner.xcodeproj` is intentionally NOT included here. It is a large
generated file that must match the installed Flutter SDK version exactly,
and it could not be verified in this environment (the Flutter SDK could not
be executed here — see the project README).

To generate it, once the Flutter SDK is approved and available:

```bash
cd flutter_app
flutter create --platforms=macos --overwrite .
```

This regenerates `macos/Runner.xcodeproj` (and `macos/Runner.xcworkspace`)
without touching `lib/`. The hand-written sources in this folder
(`AppDelegate.swift`, `MainFlutterWindow.swift`, `Info.plist`, `Configs/`)
are the standard template files and are kept by `flutter create`.
