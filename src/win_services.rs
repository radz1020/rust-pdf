use std::path::Path;
use std::process::{Child, Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Runs built-in Windows 10/11 WinRT OCR (`Windows.Media.Ocr.OcrEngine`) on a rendered PNG image.
/// Zero external binaries or model downloads required.
pub fn run_windows_ocr(png_path: &Path) -> Result<String, String> {
    #[cfg(windows)]
    {
        let escaped = png_path.to_string_lossy().replace('\'', "''");
        let script = format!(
            r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.SoftwareBitmap, Windows.Graphics, ContentType=WindowsRuntime]
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Media.Ocr.OcrResult, Windows.Foundation, ContentType=WindowsRuntime]

$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
}})[0]

function Await($op, $resultType) {{
    $netTask = $asTaskGeneric.MakeGenericMethod($resultType).Invoke($null, @($op))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}}

$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync('{escaped}')) ([Windows.Storage.StorageFile])
$stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bmp = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
if (-not $engine) {{
    $langs = [Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages
    if ($langs.Count -gt 0) {{ $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($langs[0]) }}
}}
if (-not $engine) {{ throw 'No Windows OCR language pack installed.' }}
$res = Await ($engine.RecognizeAsync($bmp)) ([Windows.Media.Ocr.OcrResult])
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$lines = $res.Lines | ForEach-Object {{ $_.Text }}
Write-Output ($lines -join "`n")
"#
        );

        let output = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed launching Windows OCR: {e}"))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Windows OCR failed to process this page.".to_string()
            } else {
                format!("Windows OCR error: {err}")
            });
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = png_path;
        Err("Windows OCR is only available on Windows 10/11.".to_string())
    }
}

/// Lightweight controller for native Windows Text-to-Speech (Read Aloud).
#[derive(Default)]
pub struct ReadAloudController {
    child: Option<Child>,
    pub rate: i32, // -4..=6 (0 = normal 1.0x)
}

impl ReadAloudController {
    pub fn new() -> Self {
        Self {
            child: None,
            rate: 0,
        }
    }

    pub fn is_speaking(&mut self) -> bool {
        if let Some(c) = self.child.as_mut() {
            match c.try_wait() {
                Ok(Some(_)) => {
                    self.child = None;
                    false
                }
                Ok(None) => true,
                Err(_) => {
                    self.child = None;
                    false
                }
            }
        } else {
            false
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn speak(&mut self, text: &str) -> Result<(), String> {
        self.stop();
        let clean = text.trim();
        if clean.is_empty() {
            return Err("No readable text on this page (try OCR first on scanned PDFs).".to_string());
        }

        #[cfg(windows)]
        {
            let tmp_txt = std::env::temp_dir().join("rust_pdf_tts.txt");
            std::fs::write(&tmp_txt, clean)
                .map_err(|e| format!("Failed preparing speech text: {e}"))?;
            let escaped = tmp_txt.to_string_lossy().replace('\'', "''");
            let rate = self.rate.clamp(-6, 8);
            let script = format!(
                "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = {rate}; $t = Get-Content -Raw -Encoding UTF8 '{escaped}'; $s.Speak($t); $s.Dispose()"
            );
            let child = Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    &script,
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Failed starting Read Aloud: {e}"))?;
            self.child = Some(child);
            Ok(())
        }
        #[cfg(not(windows))]
        {
            Err("Read Aloud requires Windows Speech Synthesis.".to_string())
        }
    }
}

impl Drop for ReadAloudController {
    fn drop(&mut self) {
        self.stop();
    }
}
