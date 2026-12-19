use super::*;
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
};
use windows::Win32::UI::WindowsAndMessaging::*;

// OneDrive can take over the thumbnail slot. Offer file-specific icons
// independently, and leave online-only documents alone.
#[implement(IPersistFile, IExtractIconW)]
pub(super) struct Artwork(pub(super) OnceCell<PathBuf>);
impl IPersist_Impl for Artwork_Impl {
    fn GetClassID(&self) -> Result<GUID> {
        Ok(ICON_CLASS)
    }
}
impl IPersistFile_Impl for Artwork_Impl {
    fn IsDirty(&self) -> HRESULT {
        S_FALSE
    }
    fn Load(&self, p: &PCWSTR, _: STGM) -> Result<()> {
        if p.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: IPersistFile supplies a terminated path valid during Load.
        let path = PathBuf::from(OsString::from_wide(unsafe { p.as_wide() }));
        if !matches!(
            path.extension()
                .and_then(|x| x.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("pcraft")
        ) {
            return Err(E_FAIL.into());
        }
        self.0.set(path).map_err(|_| Error::from_hresult(E_FAIL))
    }
    fn Save(&self, _: &PCWSTR, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn SaveCompleted(&self, _: &PCWSTR) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetCurFile(&self) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }
}
fn artwork_icon(img: &RgbaImage, size: u32) -> Result<HICON> {
    let side = size.clamp(1, 256);
    let longest = img.width().max(img.height());
    let scale = |x: u32| ((x * side + longest / 2) / longest).max(1);
    let scaled = image::imageops::resize(
        img,
        scale(img.width()),
        scale(img.height()),
        image::imageops::FilterType::Triangle,
    );
    let mut square = RgbaImage::new(side, side);
    image::imageops::replace(
        &mut square,
        &scaled,
        ((side - scaled.width()) / 2) as i64,
        ((side - scaled.height()) / 2) as i64,
    );
    let color = dib(&square)?;
    // SAFETY: The bitmaps remain valid until CreateIconIndirect copies them.
    unsafe {
        let mask = CreateBitmap(side as i32, side as i32, 1, 1, None);
        let result = if mask.is_invalid() {
            Err(E_FAIL.into())
        } else {
            let icon = CreateIconIndirect(&ICONINFO {
                fIcon: TRUE,
                hbmMask: mask,
                hbmColor: color,
                ..Default::default()
            });
            let _ = DeleteObject(mask.into());
            icon
        };
        let _ = DeleteObject(color.into());
        result
    }
}
impl IExtractIconW_Impl for Artwork_Impl {
    fn GetIconLocation(
        &self,
        _: u32,
        buf: PWSTR,
        len: u32,
        index: *mut i32,
        flags: *mut u32,
    ) -> Result<()> {
        if buf.is_null() || index.is_null() || flags.is_null() {
            return Err(E_POINTER.into());
        }
        let path = self.0.get().ok_or(E_FAIL)?;
        let meta = path.metadata().map_err(|_| Error::from_hresult(E_FAIL))?;
        // Offline, RecallOnOpen, RecallOnDataAccess
        if meta.file_attributes() & 0x441000 != 0 {
            return Err(E_FAIL.into());
        }
        let name = HSTRING::from(path.as_os_str());
        if name.len() >= len as usize {
            return Err(E_FAIL.into());
        }
        // SAFETY: The buffer has room for the name and terminator. Both output pointers were checked.
        unsafe {
            std::ptr::copy_nonoverlapping(name.as_ptr(), buf.0, name.len() + 1);
            *index = (meta.last_write_time() >> 12) as i32 & 0x7fffffff;
            *flags = GIL_NOTFILENAME | GIL_PERINSTANCE;
        }
        Ok(())
    }
    fn Extract(
        &self,
        _: &PCWSTR,
        _: u32,
        big: *mut HICON,
        small: *mut HICON,
        sizes: u32,
    ) -> Result<()> {
        // SAFETY: COM supplies either null or writable icon output slots.
        unsafe {
            if !big.is_null() {
                *big = HICON::default()
            }
            if !small.is_null() {
                *small = HICON::default()
            }
        }
        let path = self.0.get().ok_or(E_FAIL)?;
        std::panic::catch_unwind(|| -> Result<()> {
            let file = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(0x00100000)
                .open(path)
                .map_err(|_| Error::from_hresult(E_FAIL))?;
            if file
                .metadata()
                .map_err(|_| Error::from_hresult(E_FAIL))?
                .file_attributes()
                & 0x441000
                != 0
            {
                return Err(E_FAIL.into());
            }
            let img = preview(BufReader::new(file), 256).ok_or(E_FAIL)?;
            let large = if big.is_null() {
                None
            } else {
                Some(artwork_icon(&img, sizes & 65535)?)
            };
            // SAFETY: Only non-null outputs receive owned icons. A partial failure releases the first icon.
            unsafe {
                if !small.is_null() {
                    match artwork_icon(&img, sizes >> 16) {
                        Ok(i) => *small = i,
                        Err(e) => {
                            if let Some(i) = large {
                                let _ = DestroyIcon(i);
                            }
                            return Err(e);
                        }
                    }
                }
                if let Some(i) = large {
                    *big = i
                }
            }
            Ok(())
        })
        .unwrap_or(Err(E_FAIL.into()))
    }
}
