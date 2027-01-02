// Added by FundaCAD: the system's file picker. What it gives are paths in the app's own folder, which a `Keeper` keeps
// like the document. A document is named by its bookmark in hex, the one thing that still opens it after a restart.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use block2::RcBlock;
use futures::channel::oneshot;
use gpui_apple::main_thread_marker;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{
    NSArray, NSData, NSDataReadingOptions, NSDataWritingOptions, NSError, NSFileCoordinator,
    NSFileCoordinatorReadingOptions, NSFileCoordinatorWritingOptions, NSObject, NSObjectProtocol, NSString, NSURL,
    NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions,
};
use objc2_ui_kit::{UIDocumentPickerDelegate, UIDocumentPickerViewController};
use objc2_uniform_type_identifiers::UTType;

/// Keeps the app's own copies of picked documents. Both are called on a thread that may wait.
pub trait Keeper: Send + Sync {
    /// The path of the copy of the document at `uri`. `folder` is the name this document always gets.
    fn take(&self, folder: &str, uri: &str) -> Option<PathBuf>;
    /// A file was written in a folder that is watched.
    fn written(&self, path: &Path);
}

static KEEPER: OnceLock<Box<dyn Keeper>> = OnceLock::new();

pub fn keep_with(keeper: Box<dyn Keeper>) {
    let _ = KEEPER.set(keeper);
}

/// The folder the Files app shows as the app's.
pub fn documents() -> Option<PathBuf> {
    Some(home()?.join("Documents"))
}

/// The folder the system gave the app, which changes its name when the app is installed again.
pub fn home() -> Option<PathBuf> {
    let home = objc2_foundation::NSHomeDirectory().to_string();
    Some(std::fs::canonicalize(&home).unwrap_or_else(|_| home.into()))
}

enum Picked {
    /// In the app's own folder, so it is opened where it is.
    Own(PathBuf),
    Other {
        folder: String,
        uri: String,
    },
}

fn picked(url: &NSURL) -> Result<Picked, String> {
    let path = PathBuf::from(url.path().ok_or("the document has no path")?.to_string());
    let real = std::fs::canonicalize(&path).unwrap_or(path);
    if documents().is_some_and(|own| real.starts_with(own)) {
        return Ok(Picked::Own(real));
    }
    let _access = Access::new(url);
    let bookmark = url
        .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            NSURLBookmarkCreationOptions(0),
            None,
            None,
        )
        .map_err(|e| why(&e))?;
    let uri = bookmark.to_vec().iter().map(|b| format!("{b:02x}")).collect();
    // FNV, as the name must be the same with every version of the app.
    let hash = real
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
    Ok(Picked::Other { folder: format!("{hash:016x}"), uri })
}

fn why(error: &NSError) -> String {
    error.localizedDescription().to_string()
}

/// The app's paths of the documents at `urls`, which may take as long as their cloud does.
pub(crate) fn take(urls: &[Retained<NSURL>]) -> oneshot::Receiver<Vec<PathBuf>> {
    let (tx, rx) = oneshot::channel();
    let all: Vec<Picked> = urls
        .iter()
        .filter_map(|url| picked(url).inspect_err(|e| log::error!("a picked document cannot be kept: {e}")).ok())
        .collect();
    std::thread::spawn(move || {
        let path = |p| match p {
            Picked::Own(path) => Some(path),
            Picked::Other { folder, uri } => KEEPER.get()?.take(&folder, &uri),
        };
        let _ = tx.send(all.into_iter().filter_map(path).collect());
    });
    rx
}

type Waiting = RefCell<Option<oneshot::Sender<Vec<Retained<NSURL>>>>>;

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[name = "FundaPickerDelegate"]
    #[ivars = Waiting]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UIDocumentPickerDelegate for Delegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn did_pick(&self, _picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            self.answer(urls.to_vec());
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn was_cancelled(&self, _picker: &UIDocumentPickerViewController) {
            self.answer(Vec::new());
        }
    }
);

impl Delegate {
    fn new(tx: oneshot::Sender<Vec<Retained<NSURL>>>, main_thread: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(main_thread).set_ivars(RefCell::new(Some(tx)));
        unsafe { msg_send![super(this), init] }
    }

    fn answer(&self, urls: Vec<Retained<NSURL>>) {
        if let Some(tx) = self.ivars().take() {
            let _ = tx.send(urls);
        }
    }
}

thread_local! {
    // The picker holds its delegate weakly.
    static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
    static SAVES: Cell<u32> = const { Cell::new(0) };
}

type Paths = Result<Vec<PathBuf>, oneshot::Canceled>;

async fn present(picker: Option<Retained<UIDocumentPickerViewController>>) -> Paths {
    let (Some(picker), Some(main_thread)) = (picker, main_thread_marker()) else { return Ok(Vec::new()) };
    let Some(over) = super::platform::presented_view_controller() else { return Ok(Vec::new()) };
    let (tx, rx) = oneshot::channel();
    let delegate = Delegate::new(tx, main_thread);
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATE.set(Some(delegate));
    over.presentViewController_animated_completion(&picker, true, None);
    let urls = rx.await?;
    take(&urls).await
}

/// Files to open, none when the user backs out.
pub async fn pick(many: bool) -> Paths {
    let picker = main_thread_marker().and_then(|main_thread| {
        let any = UTType::typeWithIdentifier(&NSString::from_str("public.data"))?;
        let picker = UIDocumentPickerViewController::initForOpeningContentTypes(
            UIDocumentPickerViewController::alloc(main_thread),
            &NSArray::from_retained_slice(&[any]),
        );
        picker.setAllowsMultipleSelection(many);
        picker.setShouldShowFileExtensions(true);
        Some(picker)
    });
    present(picker).await
}

pub struct Staged(PathBuf);

impl Staged {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        if let Some(dir) = self.0.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

/// The picker proposes the name of the file it moves.
pub fn stage(name: &str) -> std::io::Result<Staged> {
    let count = SAVES.replace(SAVES.get() + 1);
    let dir = std::env::temp_dir().join(format!("save-{}-{count}", std::process::id()));
    std::fs::create_dir(&dir)?;
    Ok(Staged(dir.join(Path::new(name).file_name().unwrap_or("document".as_ref()))))
}

/// A place for an export that needs its destination before it can be made.
pub async fn create(name: &str) -> Paths {
    let Ok(file) = stage(name).inspect_err(|error| log::error!("{name}: {error}")) else {
        return Ok(Vec::new());
    };
    match std::fs::write(file.path(), b"") {
        Ok(()) => export(file.path()).await,
        Err(error) => {
            log::error!("{}: {error}", file.path().display());
            Ok(Vec::new())
        }
    }
}

/// Moves a finished file to the chosen destination, replacing an earlier one only with the whole file.
pub async fn export(file: &Path) -> Paths {
    let picker = main_thread_marker().map(|main_thread| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
        // Moved and not copied, as only then the app may write the file later.
        let picker = UIDocumentPickerViewController::initForExportingURLs_asCopy(
            UIDocumentPickerViewController::alloc(main_thread),
            &NSArray::from_retained_slice(&[url]),
            false,
        );
        picker.setShouldShowFileExtensions(true);
        picker
    });
    present(picker).await
}

/// The right to a document outside of the app's folder, for as long as this lives.
struct Access(Option<Retained<NSURL>>);

impl Access {
    fn new(url: &NSURL) -> Self {
        // SAFETY: each start that succeeds has its stop in `drop`.
        let started = unsafe { url.startAccessingSecurityScopedResource() };
        Self(started.then(|| objc2::Message::retain(url)))
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        if let Some(url) = self.0.take() {
            // SAFETY: as in `new`.
            unsafe { url.stopAccessingSecurityScopedResource() };
        }
    }
}

fn resolve(uri: &str) -> Result<Retained<NSURL>, String> {
    let digits = uri.as_bytes().chunks_exact(2).map(|pair| std::str::from_utf8(pair).ok());
    let bytes: Option<Vec<u8>> = digits.map(|d| u8::from_str_radix(d?, 16).ok()).collect();
    let data = NSData::with_bytes(&bytes.ok_or("the document's bookmark is damaged")?);
    let mut stale = Bool::NO;
    // SAFETY: `stale` outlives the call.
    let url = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            &data,
            NSURLBookmarkResolutionOptions(0),
            None,
            &mut stale,
        )
    };
    url.map_err(|e| why(&e))
}

fn path_of(url: &NSURL) -> std::io::Result<PathBuf> {
    let path = url.path().ok_or(std::io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(path.to_string()))
}

fn coordinated(
    uri: &str,
    run: impl FnOnce(&NSFileCoordinator, &NSURL, &mut Option<Retained<NSError>>, &block2::DynBlock<dyn Fn(NonNull<NSURL>)>),
    copy: impl Fn(&NSURL) -> std::io::Result<()> + 'static,
) -> Result<(), String> {
    autoreleasepool(|_| {
        let url = resolve(uri)?;
        let _access = Access::new(&url);
        let done = std::rc::Rc::new(RefCell::new(None));
        let block = RcBlock::new({
            let done = done.clone();
            move |url: NonNull<NSURL>| {
                // SAFETY: the coordinator keeps the URL alive during the accessor.
                *done.borrow_mut() = Some(copy(unsafe { url.as_ref() }));
            }
        });
        let coordinator = NSFileCoordinator::new();
        let mut error = None;
        run(&coordinator, &url, &mut error, &block);
        let done = done.take();
        match (done, error) {
            (Some(done), _) => done.map_err(|e| e.to_string()),
            (None, Some(error)) => Err(why(&error)),
            (None, None) => Err("the system did not answer".into()),
        }
    })
}

/// Copies the document at `uri` into the app's file `to`.
pub fn read(uri: &str, to: &Path) -> Result<(), String> {
    let to = to.to_owned();
    coordinated(
        uri,
        |coordinator, url, error, block| {
            let options = NSFileCoordinatorReadingOptions(0);
            coordinator.coordinateReadingItemAtURL_options_error_byAccessor(url, options, Some(error), block);
        },
        move |from| std::fs::write(&to, std::fs::read(path_of(from)?)?),
    )
}

/// Writes the app's file `from` over the document at `uri`.
pub fn write(uri: &str, from: &Path) -> Result<(), String> {
    let from = from.to_owned();
    coordinated(
        uri,
        |coordinator, url, error, block| {
            let options = NSFileCoordinatorWritingOptions::ForReplacing;
            coordinator.coordinateWritingItemAtURL_options_error_byAccessor(url, options, Some(error), block);
        },
        move |to| {
            let source = NSURL::fileURLWithPath(&NSString::from_str(&from.to_string_lossy()));
            let data = NSData::dataWithContentsOfURL_options_error(&source, NSDataReadingOptions::MappedIfSafe)
                .map_err(|e| std::io::Error::other(why(&e)))?;
            data.writeToURL_options_error(to, NSDataWritingOptions::Atomic).map_err(|e| std::io::Error::other(why(&e)))
        },
    )
}

/// The name the person sees the document under.
pub fn name(uri: &str) -> Option<String> {
    autoreleasepool(|_| Some(resolve(uri).ok()?.lastPathComponent()?.to_string()))
}

/// Nothing is held for a document between two uses of its bookmark.
pub fn release(_uri: &str) {}

type Seen = HashMap<PathBuf, Option<(SystemTime, u64)>>;

static WATCHED: Mutex<Option<HashMap<PathBuf, Seen>>> = Mutex::new(None);

fn files_in(folder: &Path) -> Seen {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|e| (e.path(), e.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len()))))).collect()
}

/// Tells the keeper of what is written into `folder` from now on.
pub fn watch(folder: &Path) {
    let mut watched = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
    let first = watched.is_none();
    watched.get_or_insert_default().entry(folder.to_owned()).or_insert_with(|| files_in(folder));
    drop(watched);
    if first {
        std::thread::spawn(look_again);
    }
}

// The kernel tells of a new name in a folder, not of bytes written to a file that is there, so this looks itself.
fn look_again() {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let mut written = Vec::new();
        if let Some(watched) = WATCHED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            for (folder, seen) in watched {
                let now = files_in(folder);
                written.extend(now.iter().filter(|(path, at)| seen.get(*path) != Some(*at)).map(|(p, _)| p.clone()));
                *seen = now;
            }
        }
        if let Some(keeper) = KEEPER.get() {
            written.iter().for_each(|path| keeper.written(path));
        }
    }
}
