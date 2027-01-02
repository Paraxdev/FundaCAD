//! Drives the built DLL as Explorer does, loaded by hand so nothing is registered.
#![cfg(windows)]

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::io::Cursor;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use fundacad_thumbs::CLASS;
use windows::core::{s, IUnknown, Interface, Result, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, ERROR_ALREADY_INITIALIZED, E_FAIL, E_POINTER, S_FALSE, S_OK,
};
use windows::Win32::Graphics::Gdi::{DeleteObject, GetObjectW, DIBSECTION, HBITMAP};
use windows::Win32::System::Com::{IClassFactory, IStream, STGM_READ};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
use windows::Win32::UI::Shell::{
    IThumbnailProvider, SHCreateMemStream, SHCreateStreamOnFileEx, WTSAT_RGB, WTSAT_UNKNOWN,
};

const DOC: &str = "{\n  \"version\": 11,\n  \"features\": []\n}";

type GetClass = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
type CanUnload = unsafe extern "system" fn() -> HRESULT;

/// One test at a time, the DLL counts its objects for the whole process.
struct Dll {
    get_class: GetClass,
    can_unload: CanUnload,
    _alone: MutexGuard<'static, ()>,
}

static ALONE: Mutex<()> = Mutex::new(());

fn dll() -> Dll {
    let alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let path = std::env::current_exe().unwrap().with_file_name("fundacad_thumbs.dll");
    unsafe {
        let lib = LoadLibraryW(PCWSTR(wide(&path).as_ptr())).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        Dll {
            get_class: std::mem::transmute::<unsafe extern "system" fn() -> isize, GetClass>(
                GetProcAddress(lib, s!("DllGetClassObject")).unwrap(),
            ),
            can_unload: std::mem::transmute::<unsafe extern "system" fn() -> isize, CanUnload>(
                GetProcAddress(lib, s!("DllCanUnloadNow")).unwrap(),
            ),
            _alone: alone,
        }
    }
}

impl Dll {
    fn factory(&self, class: &GUID) -> Result<IClassFactory> {
        let mut object = std::ptr::null_mut();
        unsafe {
            (self.get_class)(class, &IClassFactory::IID, &mut object).ok()?;
            Ok(IClassFactory::from_raw(object))
        }
    }

    fn handler(&self, file: &IStream) -> Result<IThumbnailProvider> {
        unsafe {
            let handler: IInitializeWithStream = self.factory(&CLASS)?.CreateInstance(None::<&IUnknown>)?;
            handler.Initialize(file, STGM_READ.0)?;
            handler.cast()
        }
    }

    fn picture(&self, file: &IStream, size: u32) -> Result<Picture> {
        let (mut bitmap, mut alpha) = (HBITMAP::default(), WTSAT_UNKNOWN);
        unsafe { self.handler(file)?.GetThumbnail(size, &mut bitmap, &mut alpha)? };
        assert_eq!(alpha, WTSAT_RGB);
        Ok(Picture::take(bitmap))
    }
}

#[derive(Debug)]
struct Picture {
    size: (i32, i32),
    bgra: Vec<u8>,
}

impl Picture {
    fn take(bitmap: HBITMAP) -> Self {
        let mut dib = DIBSECTION::default();
        unsafe {
            let n = size_of::<DIBSECTION>() as i32;
            assert_eq!(GetObjectW(bitmap.into(), n, Some((&raw mut dib).cast())), n, "a DIB section");
            let bm = dib.dsBm;
            assert_eq!(bm.bmBitsPixel, 32);
            let len = (bm.bmWidthBytes * bm.bmHeight) as usize;
            let bgra = std::slice::from_raw_parts(bm.bmBits.cast::<u8>(), len).to_vec();
            assert!(DeleteObject(bitmap.into()).as_bool());
            Self { size: (bm.bmWidth, bm.bmHeight), bgra }
        }
    }

    fn rgb(&self, x: i32, y: i32) -> [u8; 3] {
        let at = ((y * self.size.0 + x) * 4) as usize;
        [self.bgra[at + 2], self.bgra[at + 1], self.bgra[at]]
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn memory(bytes: &[u8]) -> IStream {
    unsafe { SHCreateMemStream(Some(bytes)) }.unwrap()
}

/// Red above, blue below.
fn jpeg(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |_, y| image::Rgb(if y < h / 2 { [220, 30, 20] } else { [20, 40, 210] }));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

fn document(name: &str, jpeg: Option<&[u8]>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-thumbs-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let none = BTreeMap::new();
    if name.ends_with(".fundab") {
        fundacad_format::container::write_container(&path, DOC, &none, &none, &[], jpeg, "t").unwrap();
    } else {
        fundacad_format::json_doc::write_json_document(&path, DOC, &none, jpeg).unwrap();
    }
    path
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 12)
}

#[test]
fn both_formats_show_their_picture_upright_and_never_enlarged() {
    let dll = dll();
    for name in ["part.funda", "part.fundab"] {
        let path = document(name, Some(&jpeg(480, 300)));
        for (size, want) in [(16, (16, 10)), (96, (96, 60)), (256, (256, 160)), (1024, (480, 300))] {
            let file = unsafe { SHCreateStreamOnFileEx(PCWSTR(wide(&path).as_ptr()), STGM_READ.0, 0, false, None) };
            let pic = dll.picture(&file.unwrap(), size).unwrap();
            assert_eq!(pic.size, want, "{name} at {size}");
            assert!(near(pic.rgb(want.0 / 2, want.1 / 5), [220, 30, 20]), "{name} at {size}, top");
            assert!(near(pic.rgb(want.0 / 2, want.1 * 4 / 5), [20, 40, 210]), "{name} at {size}, bottom");
        }
    }
}

#[test]
fn a_file_without_a_sound_picture_fails_and_keeps_its_icon() {
    let dll = dll();
    let fails = |bytes: &[u8]| dll.picture(&memory(bytes), 96).unwrap_err().code() == E_FAIL;
    assert!(fails(b""));
    assert!(fails(b"FUNDACAD"));
    // Sound as far as the file goes, but no picture, or one that claims a size that would fill the memory.
    let mut huge = jpeg(64, 40);
    let frame = huge.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
    huge[frame + 5..frame + 9].copy_from_slice(&[0xFF; 4]);
    for (name, bad) in [("noise", [&[0xFF, 0xD8, 0xFF][..], &[7; 900]].concat()), ("huge", huge)] {
        for ext in ["funda", "fundab"] {
            assert!(fails(&std::fs::read(document(&format!("{name}.{ext}"), Some(&bad))).unwrap()), "{name}.{ext}");
        }
    }
    for name in ["bare.funda", "bare.fundab"] {
        assert!(fails(&std::fs::read(document(name, None)).unwrap()), "{name}");
    }
}

#[test]
fn a_damaged_file_shows_its_true_picture_or_none() {
    let dll = dll();
    for name in ["damaged.funda", "damaged.fundab"] {
        let whole = std::fs::read(document(name, Some(&jpeg(24, 16)))).unwrap();
        let right = dll.picture(&memory(&whole), 96).unwrap();
        let check = |bytes: &[u8], what: String| match dll.picture(&memory(bytes), 96) {
            Ok(pic) => assert!(pic.size == right.size && pic.bgra == right.bgra, "{name} {what}"),
            Err(e) => assert_eq!(e.code(), E_FAIL, "{name} {what}"),
        };
        for at in 0..whole.len() {
            check(&whole[..at], format!("cut at {at}"));
            let mut bytes = whole.clone();
            bytes[at] ^= 0x41;
            check(&bytes, format!("changed at {at}"));
        }
    }
}

#[test]
fn the_class_keeps_to_the_rules_of_com() {
    let dll = dll();
    assert_eq!(dll.factory(&GUID::from_u128(1)).unwrap_err().code(), CLASS_E_CLASSNOTAVAILABLE);
    assert_eq!(unsafe { (dll.get_class)(&CLASS, &IClassFactory::IID, std::ptr::null_mut()) }, E_POINTER);
    let unload = || unsafe { (dll.can_unload)() };
    assert_eq!(unload(), S_OK);

    let factory = dll.factory(&CLASS).unwrap();
    assert_eq!(unload(), S_FALSE);
    unsafe { factory.LockServer(true) }.unwrap();
    drop(factory);
    assert_eq!(unload(), S_FALSE, "locked");
    unsafe { dll.factory(&CLASS).unwrap().LockServer(false) }.unwrap();
    assert_eq!(unload(), S_OK);

    let bytes = std::fs::read(document("rules.funda", Some(&jpeg(48, 30)))).unwrap();
    let handler = dll.handler(&memory(&bytes)).unwrap();
    assert_eq!(unload(), S_FALSE);
    let (mut bitmap, mut alpha) = (HBITMAP::default(), WTSAT_UNKNOWN);
    unsafe {
        let again: IInitializeWithStream = handler.cast().unwrap();
        let twice = again.Initialize(&memory(&bytes), STGM_READ.0).unwrap_err();
        assert_eq!(twice.code(), ERROR_ALREADY_INITIALIZED.to_hresult());
        assert_eq!(handler.GetThumbnail(96, std::ptr::null_mut(), &mut alpha).unwrap_err().code(), E_POINTER);
        for _ in 0..2 {
            handler.GetThumbnail(96, &mut bitmap, &mut alpha).unwrap();
            assert_eq!(Picture::take(bitmap).size, (48, 30));
        }
        let blank: IThumbnailProvider = dll.factory(&CLASS).unwrap().CreateInstance(None::<&IUnknown>).unwrap();
        assert!(blank.GetThumbnail(96, &mut bitmap, &mut alpha).is_err(), "before it has a file");
    }
    drop(handler);
    assert_eq!(unload(), S_OK);
}
