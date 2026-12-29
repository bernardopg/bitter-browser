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

## [#248](https://github.com/bernardopg/bitter-browser/issues/248) · First-run protection

With no keyring the password form hid the key-file choice below the
scroll boundary. The two actions now live in the fixed bottom bar. The
length hint uses the existing English and Brazilian Portuguese catalog entry.
The button counts Unicode characters, and Enter checks the same minimum.

2026-12-28 · The regression failed on the original enabled button and
passed at 1366×768 with the change. The GTK test also checks the position
of both actions after an error, a mismatched confirmation and each choice.

## SEC-08.1 · Private information in diagnostic output

On 2026-12-29 the Flatpak smoke test failed to parse the profile list.
With `RUST_LOG=trace`, `bitter-ui --inspect-profile profiles` wrote a
startup event before its JSON. The Flatpak harness shared the verbose
environment between the browser and inspector. The native harness had
used separate environments, hiding the failure. Browser diagnostics now
go to stderr. Both harnesses request trace output during inspection and
parse the complete stdout as JSON.

Before 2026-12-28, the automation audit accepted user-supplied names even
on failed authentication. Trace messages included control, filter, export
and temporary profile paths, along with arbitrary error text. Session-local
connection numbers now replace names. Browser traces use fixed descriptions
for failures. The daily smoke scenario checks both streams and the audit
file with synthetic data. Prior logs are unchanged.
