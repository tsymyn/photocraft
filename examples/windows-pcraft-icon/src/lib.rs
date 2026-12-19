use image::{ImageFormat, ImageReader, RgbaImage};
use std::{
    cell::OnceCell,
    ffi::c_void,
    io::{BufReader, Cursor, Read, Seek},
};
use windows::{
    core::*,
    Win32::{Foundation::*, Graphics::Gdi::*, System::Com::*, UI::Shell::*},
};

const MAX_PNG: u64 = 8 << 20;

fn preview(input: impl Read + Seek, side: u32) -> Option<RgbaImage> {
    let mut zip = zip::ZipArchive::new(input).ok()?;
    let mut names = ["thumb.png", "composite/preview.png"];
    if side > 256 {
        names.reverse()
    }
    names.into_iter().find_map(|name| {
        let entry = zip.by_name(name).ok()?;
        if entry.size() > MAX_PNG || entry.compressed_size() > MAX_PNG {
            return None;
        }
        let mut data = Vec::new();
        entry.take(MAX_PNG + 1).read_to_end(&mut data).ok()?;
        if data.len() as u64 > MAX_PNG {
            return None;
        }
        let mut reader = ImageReader::with_format(Cursor::new(data), ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(2048);
        limits.max_image_height = Some(2048);
        limits.max_alloc = Some(48 << 20);
        reader.limits(limits);
        let mut img = reader.decode().ok()?.into_rgba8();
        // Premultiply before filtering to avoid fringes on transparent designs.
        for p in img.pixels_mut() {
            let alpha = p[3] as u16;
            p.0.swap(0, 2);
            for c in &mut p.0[..3] {
                *c = ((*c as u16 * alpha + 127) / 255) as u8;
            }
        }
        let longest = img.width().max(img.height());
        if longest <= side {
            return Some(img);
        }
        let scale = |n: u32| ((n * side + longest / 2) / longest).max(1);
        Some(image::imageops::resize(
            &img,
            scale(img.width()),
            scale(img.height()),
            image::imageops::FilterType::Triangle,
        ))
    })
}

const ICON_CLASS: GUID = GUID::from_u128(0x014a1acc_b8b8_4ce8_bf96_7625bc517155);
#[implement(IClassFactory)]
struct Factory;
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        id: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if id.is_null() || out.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: COM supplies writable output storage after the null checks.
        unsafe {
            *out = std::ptr::null_mut();
        }
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }

        let art: IExtractIconW = Artwork(OnceCell::new()).into();
        // SAFETY: Both pointers were checked and the interface remains alive during QueryInterface.
        unsafe { art.query(id, out).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}
#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    cls: *const GUID,
    id: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if cls.is_null() || id.is_null() || out.is_null() {
        return E_POINTER;
    }
    *out = std::ptr::null_mut();
    if *cls != ICON_CLASS {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory.into();
    factory.query(id, out)
}
// Keep the module loaded for the lifetime of the host process.
#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
mod icon;
use icon::Artwork;
fn dib(img: &RgbaImage) -> Result<HBITMAP> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: img.width() as i32,
            biHeight: -(img.height() as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: A top-down 32-bit DIB has exactly four bytes per pixel with no extra row padding.
    unsafe {
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        std::ptr::copy_nonoverlapping(img.as_raw().as_ptr(), bits.cast(), img.as_raw().len());
        Ok(bmp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        RgbaImage::from_pixel(w, h, image::Rgba([200, 100, 50, 128]))
            .write_to(&mut buf, ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }
    fn bundle(entries: &[(&str, Vec<u8>)]) -> Cursor<Vec<u8>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap()
    }
    #[test]
    fn chooses_size_and_premultiplies() {
        let entries = [
            ("thumb.png", png(64, 32)),
            ("composite/preview.png", png(512, 256)),
        ];
        let small = preview(bundle(&entries), 128).unwrap();
        assert_eq!(small.dimensions(), (64, 32));
        assert_eq!(small.get_pixel(0, 0).0, [25, 50, 100, 128]);
        assert_eq!(
            preview(bundle(&entries), 384).unwrap().dimensions(),
            (384, 192)
        );
    }
    #[test]
    fn skips_bad_thumbnail() {
        assert_eq!(
            preview(
                bundle(&[("thumb.png", vec![0]), ("composite/preview.png", png(2, 4))]),
                1
            )
            .unwrap()
            .dimensions(),
            (1, 1)
        );
    }
    #[test]
    fn rejects_invalid_and_oversize() {
        assert!(preview(Cursor::new(b"invalid"), 64).is_none());
        assert!(preview(bundle(&[("thumb.png", png(2049, 1))]), 64).is_none());
        assert!(preview(bundle(&[("composite/full.png", png(4, 4))]), 64).is_none());
    }
}
