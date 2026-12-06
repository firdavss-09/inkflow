#ifndef RUNNER_WIN32_WINDOW_H_
#define RUNNER_WIN32_WINDOW_H_

#include <windows.h>

#include <functional>
#include <memory>
#include <string>

// A class abstraction for a high DPI-aware Win32 Window. Intended to be
// inherited from by classes that wish to specialize with custom
// rendering and handling.
class Win32Window {
 public:
  struct Point {
    unsigned int x;
    unsigned int y;
    Point(unsigned int x, unsigned int y) : x(x), y(y) {}
  };

  struct Size {
    unsigned int width;
    unsigned int height;
    Size(unsigned int width, unsigned int height)
        : width(width), height(height) {}
  };

  Win32Window();
  virtual ~Win32Window();

  // Creates and shows a win32 window with |title| and |origin| and |size|.
  bool Create(const std::wstring& title, const Point& origin, const Size& size);

  // Show the current window.
  void Show();

  // Release the window.
  void Destroy();

  // Quit the application when the window is closed.
  void SetQuitOnClose(bool quit_on_close);

  // Returns the bounds of the client area of the window.
  RECT GetClientArea();

  HWND GetHandle() const;

  // Win32 window procedure. The first parameter is the window handle,
  // and the rest are the standard Win32 message parameters. Subclasses
  // can override this to handle messages. The base implementation
  // handles some messages, and returns 0 for handled messages and
  // DefWindowProc for unhandled messages.
  virtual LRESULT MessageHandler(HWND window,
                                 UINT const message,
                                 WPARAM const wparam,
                                 LPARAM const lparam) noexcept;

  // Called when the window is created. Subclasses can override this to
  // perform setup. The base implementation returns true if the window
  // was created successfully.
  virtual bool OnCreate();

  // Called when the window is destroyed. Subclasses can override this to
  // perform cleanup. The base implementation does nothing.
  virtual void OnDestroy();

 protected:
  // Sets the child content of the window, which is used to host the
  // Flutter view.
  void SetChildContent(HWND content);

  // The window handle for this window.
  HWND window_handle_ = nullptr;

  // The child content of this window.
  HWND child_content_ = nullptr;

 private:
  // The window class name for this window.
  static const wchar_t kWindowClassName[];

  // The window procedure for this window class.
  static LRESULT CALLBACK WndProc(HWND const window,
                                  UINT const message,
                                  WPARAM const wparam,
                                  LPARAM const lparam) noexcept;

  // The callback for when the window is created.
  static void OnCreate(HWND const window, LPARAM const lparam) noexcept;

  // Whether to quit the application when the window is closed.
  bool quit_on_close_ = false;

  // A flag to indicate whether the window has been destroyed.
  bool destroyed_ = false;
};

#endif  // RUNNER_WIN32_WINDOW_H_
