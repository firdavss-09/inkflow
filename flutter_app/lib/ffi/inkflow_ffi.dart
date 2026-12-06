import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';

/// dart:ffi bindings to the Inkflow Rust core compiled as a cdylib.
///
/// Expected Rust exports (see rust/src/lib.rs — NOT built yet, so this
/// binding is a contract, not a verified integration):
///
///   const char* inkflow_hardware_json(void);
///   void        inkflow_free_string(char* s);
///   int         inkflow_handwrite(const char* text, const char* style,
///                                 const char* font_style, const char* pen,
///                                 int clean_white, const char* out_path);
///   // returns 0 on success, non-zero on error
///
/// The library name is platform-dependent:
///   Android/Linux: libinkflow.so
///   iOS/macOS:     libinkflow.dylib
///   Windows:       inkflow.dll
///
/// If the library cannot be loaded (the normal case until the Rust core is
/// built as a cdylib), [isAvailable] is false and every call throws
/// [UnsupportedError]. The app then falls back to the CLI backend and,
/// finally, to clearly-labelled demo data — it never pretends FFI works.
final class InkflowFfi {
  InkflowFfi._(this._lib);

  factory InkflowFfi.tryLoad() {
    final lib = DynamicLibrary.open(_libraryName);
    return InkflowFfi._(lib);
  }

  static String get _libraryName {
    if (Platform.isAndroid || Platform.isLinux) {
      return 'libinkflow.so';
    }
    if (Platform.isIOS || Platform.isMacOS) {
      return 'libinkflow.dylib';
    }
    if (Platform.isWindows) {
      return 'inkflow.dll';
    }
    return 'libinkflow.so';
  }

  /// True only when the cdylib loads AND exports the expected symbols.
  /// Never throws.
  static bool get isAvailable {
    try {
      final lib = DynamicLibrary.open(_libraryName);
      lib.lookup<NativeFunction<Pointer<Utf8> Function()>>(
        'inkflow_hardware_json',
      );
      return true;
    } catch (_) {
      return false;
    }
  }

  final DynamicLibrary _lib;

  late final Pointer<Utf8> Function() _hardwareJson = _lib
      .lookup<NativeFunction<Pointer<Utf8> Function()>>('inkflow_hardware_json')
      .asFunction();

  late final void Function(Pointer<Utf8>) _freeString = _lib
      .lookup<NativeFunction<Void Function(Pointer<Utf8>)>>(
        'inkflow_free_string',
      )
      .asFunction();

  late final int Function(
    Pointer<Utf8>,
    Pointer<Utf8>,
    Pointer<Utf8>,
    Pointer<Utf8>,
    int,
    Pointer<Utf8>,
  )
  _handwrite = _lib
      .lookup<
        NativeFunction<
          Int32 Function(
            Pointer<Utf8>,
            Pointer<Utf8>,
            Pointer<Utf8>,
            Pointer<Utf8>,
            Int32,
            Pointer<Utf8>,
          )
        >
      >('inkflow_handwrite')
      .asFunction();

  /// Returns the hardware profiler JSON, e.g.
  /// {"ram_total_gb": 8.0, "ram_available_gb": 3.2, "cpu_cores": 8,
  ///  "cpu_model": "..."}.
  Map<String, dynamic> hardwareJson() {
    final ptr = _hardwareJson();
    if (ptr == nullptr) {
      throw const FormatException('inkflow_hardware_json returned null');
    }
    try {
      return jsonDecode(ptr.toDartString()) as Map<String, dynamic>;
    } finally {
      _freeString(ptr);
    }
  }

  /// Renders handwriting to [outPath] via the Rust core.
  /// [fontStyle] is '1'..'10' or 'random'. Throws [StateError] on non-zero return.
  void handwrite({
    required String text,
    required String style,
    required String fontStyle,
    required String pen,
    required bool cleanWhite,
    required String outPath,
  }) {
    final textPtr = text.toNativeUtf8();
    final stylePtr = style.toNativeUtf8();
    final fontStylePtr = fontStyle.toNativeUtf8();
    final penPtr = pen.toNativeUtf8();
    final outPtr = outPath.toNativeUtf8();
    try {
      final code = _handwrite(
        textPtr,
        stylePtr,
        fontStylePtr,
        penPtr,
        cleanWhite ? 1 : 0,
        outPtr,
      );
      if (code != 0) {
        throw StateError('inkflow_handwrite failed with code $code');
      }
    } finally {
      calloc.free(textPtr);
      calloc.free(stylePtr);
      calloc.free(fontStylePtr);
      calloc.free(penPtr);
      calloc.free(outPtr);
    }
  }
}
