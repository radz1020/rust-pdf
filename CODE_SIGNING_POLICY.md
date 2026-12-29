# Code Signing & Privacy Policy

## Code Signing Policy

Free code signing is provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **Scope:** Official Windows binaries built by this repository's GitHub Actions release workflow (`RustPDF.exe` and `RustPDF-Setup-*-x64.exe`) are signed through SignPath Foundation. Third-party open-source dependencies bundled alongside the app (such as `pdfium.dll`, Apache-2.0) are not signed under this policy.
- **Build Provenance:** All signed release artifacts are built transparently from this public repository on GitHub-hosted Windows runners via `.github/workflows/release.yml`.
- **Roles:**
  - Maintainer / Committer / Approver: `radz1020`
  - External contributions are reviewed via pull requests before merging into `main`.
- **Verification:** Users can verify any official release by checking the file's Windows Digital Signatures tab (Signer: **SignPath Foundation**) and comparing its SHA-256 hash against `SHA256SUMS.txt` attached to each GitHub Release.

## Privacy Policy

- **Rust PDF collects zero telemetry, zero analytics, and zero crash reports.**
- All PDFs, annotations, highlights, flashcards, scratchpads, recorded voice notes, and settings are stored strictly locally on the user's device.
- Network requests are only made when the user actively uses an online feature:
  - **Software Updates:** Checks `api.github.com/repos/radz1020/rust-pdf/releases` (can be disabled anytime in *Software Updates*).
  - **Translation / Dictionary:** Sends only the selected text to the user's chosen translation or dictionary endpoint.
  - **Neural Voices:** Sends only the text being read aloud to Microsoft's neural speech endpoint (offline Windows voices are also available).
