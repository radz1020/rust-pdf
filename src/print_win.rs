#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use std::ptr;

#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HDC, HORZRES,
    LOGPIXELSX, SRCCOPY, StretchDIBits, VERTRES,
};
#[cfg(windows)]
use windows_sys::Win32::Storage::Xps::{DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
#[cfg(windows)]
use windows_sys::Win32::UI::Controls::Dialogs::{
    PD_ALLPAGES, PD_NOPAGENUMS, PD_NOSELECTION, PD_PAGENUMS, PD_RETURNDC, PRINTDLGW, PrintDlgW,
};
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::ShellExecuteW;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Debug, Clone)]
pub struct PrintJobSelection {
    pub pages: Vec<usize>,
    pub dpi: u32,
    /// Raw Windows HDC handle (passed safely to the print thread, closed after EndDoc)
    pub hdc_raw: isize,
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn open_url_in_browser(url: &str) {
    #[cfg(windows)]
    unsafe {
        let op = to_wide("open");
        let target = to_wide(url);
        ShellExecuteW(
            0,
            op.as_ptr(),
            target.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        );
    }
    #[cfg(not(windows))]
    {
        let _ = url;
    }
}

/// Opens the native Windows Print Dialog and returns selected pages + printer HDC.
pub fn show_native_print_dialog(page_count: usize) -> Option<PrintJobSelection> {
    #[cfg(windows)]
    unsafe {
        if page_count == 0 {
            return None;
        }
        let max_p = page_count.min(u16::MAX as usize) as u16;
        let mut pd: PRINTDLGW = std::mem::zeroed();
        pd.lStructSize = std::mem::size_of::<PRINTDLGW>() as u32;
        pd.Flags = PD_RETURNDC | PD_NOSELECTION | PD_ALLPAGES;
        pd.nFromPage = 1;
        pd.nToPage = max_p;
        pd.nMinPage = 1;
        pd.nMaxPage = max_p;
        pd.nCopies = 1;

        if PrintDlgW(&mut pd) == 0 || pd.hDC == 0 {
            return None;
        }

        let hdc = pd.hDC;
        let dpi = (GetDeviceCaps(hdc, LOGPIXELSX as i32) as u32).clamp(150, 300);

        let pages: Vec<usize> = if (pd.Flags & PD_PAGENUMS) != 0 && (pd.Flags & PD_NOPAGENUMS) == 0
        {
            let from = (pd.nFromPage.max(1) as usize - 1).min(page_count - 1);
            let to = (pd.nToPage.max(1) as usize - 1).min(page_count - 1);
            if from <= to {
                (from..=to).collect()
            } else {
                (0..page_count).collect()
            }
        } else {
            (0..page_count).collect()
        };

        Some(PrintJobSelection {
            pages,
            dpi,
            hdc_raw: hdc,
        })
    }

    #[cfg(not(windows))]
    {
        let _ = page_count;
        None
    }
}

/// Prints a sequence of RGBA bitmaps onto the Windows printer HDC and closes the HDC.
pub fn print_rgba_pages(
    hdc_raw: isize,
    doc_title: &str,
    rendered_pages: &[(usize, usize, Vec<u8>)],
) -> Result<usize, String> {
    #[cfg(windows)]
    unsafe {
        let hdc: HDC = hdc_raw;
        if hdc == 0 {
            return Err("Invalid printer device context".to_string());
        }

        let title_w = to_wide(doc_title);
        let di = DOCINFOW {
            cbSize: std::mem::size_of::<DOCINFOW>() as i32,
            lpszDocName: title_w.as_ptr(),
            lpszOutput: ptr::null(),
            lpszDatatype: ptr::null(),
            fwType: 0,
        };

        if StartDocW(hdc, &di) <= 0 {
            DeleteDC(hdc);
            return Err("Windows failed to start print job".to_string());
        }

        let paper_w = GetDeviceCaps(hdc, HORZRES as i32).max(1);
        let paper_h = GetDeviceCaps(hdc, VERTRES as i32).max(1);
        let mut printed = 0usize;

        for (w, h, rgba) in rendered_pages {
            if *w == 0 || *h == 0 || rgba.len() < w * h * 4 {
                continue;
            }
            if StartPage(hdc) <= 0 {
                continue;
            }

            // Convert RGBA -> BGRA for Windows GDI 32-bit DIB
            let mut bgra = Vec::with_capacity(w * h * 4);
            for px in rgba.chunks_exact(4) {
                bgra.push(px[2]);
                bgra.push(px[1]);
                bgra.push(px[0]);
                bgra.push(255);
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: *w as i32,
                    biHeight: -(*h as i32), // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [std::mem::zeroed()],
            };

            // Fit image cleanly within printable page area preserving aspect ratio
            let scale = (paper_w as f64 / *w as f64).min(paper_h as f64 / *h as f64);
            let dst_w = ((*w as f64 * scale).round() as i32).max(1);
            let dst_h = ((*h as f64 * scale).round() as i32).max(1);
            let dst_x = (paper_w - dst_w) / 2;
            let dst_y = (paper_h - dst_h) / 2;

            StretchDIBits(
                hdc,
                dst_x,
                dst_y,
                dst_w,
                dst_h,
                0,
                0,
                *w as i32,
                *h as i32,
                bgra.as_ptr() as *const _,
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );

            EndPage(hdc);
            printed += 1;
        }

        EndDoc(hdc);
        DeleteDC(hdc);
        Ok(printed)
    }

    #[cfg(not(windows))]
    {
        let _ = (hdc_raw, doc_title, rendered_pages);
        Err("Native printing is supported on Windows".to_string())
    }
}
