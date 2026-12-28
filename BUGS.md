# Browser regressions

## [#247](https://github.com/bernardopg/bitter-browser/issues/247) · SIGILL on older x86-64

WebKitGTK 2.54.6 can run SSE4.1 rounding instructions in optimized
clamped-array stores and WebAssembly on a Phenom II. At single-threaded
startup set each missing JavaScriptCore option independently. Keep explicit
values, including empty ones. Only an automatic WebAssembly change triggers
the first interactive window's notice. Other processors keep engine defaults.

2026-12-28 · The startup helper under QEMU's Phenom CPU reported both zeros,
preserved an explicit DFG value and returned the notice only once. Native
x86-64 with SSE4.1 kept both options unset. The daily smoke scenario exercises
three million clamped stores. Physical Phenom hardware remains unverified.
