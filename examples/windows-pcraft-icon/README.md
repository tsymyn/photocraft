# File-specific icons for locally available .pcraft files

This standalone Windows x64 experiment accompanies [PhotoCraft PR #9660](https://github.com/storytold/photocraft/pull/9660). It leaves the application, installer and thumbnail registration untouched. The code is adapted from my [CraftThumb](https://github.com/tsymyn/CraftThumb) project with Codex assistance. The tests generate their own PNGs and archives in memory.

## Why try this?

A local copy can show a thumbnail while a fully downloaded OneDrive file shows the default app icon. In testing with a separate IThumbnailProvider, Windows returned WTS_E_EXTRACTIONPENDING (0x8004B205) for synced originals. Pinning a test file did not help. The shell can still ask for an icon through IPersistFile and IExtractIconW. This lets Explorer display saved artwork even while a thumbnail-only request remains pending.

## Try it on a test account

With the PhotoCraft installer association Photocraft.Document, stable Rust MSVC and the Windows SDK, run these commands from this folder in 64-bit PowerShell.

```powershell
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
cargo build --release --locked
.\Register.ps1
```

Compare the same trusted project in a local folder and a downloaded OneDrive folder using Large icons. Refresh the folder. Check that double-click still opens PhotoCraft and that an online-only file stays online-only. The script refuses to replace another icon handler. To unregister, run the following before cleaning the build directory.

```powershell
.\Register.ps1 -Uninstall
```

The script copies the DLL to the current user's local application data and registers it under HKCU. If the host holds the DLL open, sign out and back in and repeat removal.

## Limits and integration questions

- Icon registration affects all files using Photocraft.Document, including local files. This is independent of the thumbnail provider. It cannot make a thumbnail-only API call succeed.
- The prototype skips offline and recall-marked files, reads thumb.png or composite/preview.png, and limits embedded previews to 8 MiB and 2048 pixels per side. Icons are capped at 256 pixels.
- Use trusted test inputs only. An icon handler can run inside Explorer. Before shipping, reuse the bounded reader from the thumbnail work or isolate decoding, bound ZIP directory work, review cache invalidation and unloading, and make registration opt-in with installer rollback.
- This is a source experiment. No changes to PhotoCraft's workspace or release packaging are required to evaluate it.
