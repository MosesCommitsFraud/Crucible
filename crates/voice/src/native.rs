//! The engine, reached through its C interface. This is the only place with unsafe code.
//!
//! The declarations follow `transcribe.h` of version 0.6.0. Before anything else is called, the library has to say
//! that it is that version and that its structs are as large as those here.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use libloading::Library;

use crate::RATE;
use crate::catalog::VERSION;
use crate::worker::{Heard, Recognize, RunError};

const CPU_ONLY: u32 = 1;
const EVERY_BACKEND: u32 = u32::MAX;

const OK: c_int = 0;
const ABORTED: c_int = 13;
const INPUT_TOO_LONG: c_int = 17;
const OUTPUT_TRUNCATED: c_int = 18;
const OUTPUT_REPETITION: c_int = 19;
const INPUT_TOO_SHORT: c_int = 21;

#[repr(C)]
struct BackendParams {
    struct_size: u64,
    artifact_dir: *const c_char,
    allowed_backends: u32,
}

#[repr(C)]
struct LoadParams {
    struct_size: u64,
    backend: u32,
    device: *mut c_void,
    no_mmap: bool,
    metadata_only: bool,
}

#[repr(C)]
struct SessionParams {
    struct_size: u64,
    n_threads: c_int,
    kv_type: u32,
    n_ctx: i32,
}

#[repr(C)]
struct RunParams {
    struct_size: u64,
    task: u32,
    timestamps: u32,
    pnc: u32,
    itn: u32,
    diarize: u32,
    language: *const c_char,
    target_language: *const c_char,
    keep_special_tags: bool,
    family: *const c_void,
    spec_k_drafts: i32,
    vocabulary: *const *const c_char,
    n_vocabulary: i32,
    prompt: *const c_char,
    prefix: *const c_char,
    transcript_style: u32,
}

#[repr(C)]
struct Capabilities {
    struct_size: u64,
    native_sample_rate: i32,
    n_languages: c_int,
    languages: *const *const c_char,
    max_timestamp_kind: u32,
    supports_language_detect: bool,
    supports_translate: bool,
    supports_streaming: bool,
    supports_spec_decode: bool,
    max_audio_ms: i64,
    n_translate_target_languages: c_int,
    translate_target_languages: *const *const c_char,
}

/// The numbers the library knows these structs by.
const STRUCTS: [(u32, usize); 5] = [
    (0, size_of::<LoadParams>()),
    (1, size_of::<SessionParams>()),
    (2, size_of::<RunParams>()),
    (4, size_of::<Capabilities>()),
    (15, size_of::<BackendParams>()),
];

macro_rules! api {
    ($($name:ident: $type:ty,)*) => {
        struct Api { $($name: $type,)* }

        impl Api {
            /// # Safety
            /// The library must be transcribe.cpp in the version of this module.
            unsafe fn new(library: &Library) -> Result<Self, libloading::Error> {
                // SAFETY: the names and types are those of `transcribe.h`, see above.
                Ok(Self { $($name: *unsafe { library.get::<$type>(concat!("transcribe_", stringify!($name)))? },)* })
            }
        }
    };
}

type Model = *mut c_void;
type Session = *mut c_void;
type Text = *const c_char;
type Log = Option<unsafe extern "C" fn(c_int, Text, *mut c_void)>;
type Abort = Option<unsafe extern "C" fn(*mut c_void) -> bool>;

api! {
    version: unsafe extern "C" fn() -> Text,
    abi_struct_size: unsafe extern "C" fn(u32) -> usize,
    status_string: unsafe extern "C" fn(c_int) -> Text,
    log_set: unsafe extern "C" fn(Log, *mut c_void),
    backend_init_params_init: unsafe extern "C" fn(*mut BackendParams),
    init_backends_ex: unsafe extern "C" fn(*const BackendParams) -> c_int,
    model_load_params_init: unsafe extern "C" fn(*mut LoadParams),
    model_load_file: unsafe extern "C" fn(Text, *const LoadParams, *mut Model) -> c_int,
    model_free: unsafe extern "C" fn(Model),
    model_backend: unsafe extern "C" fn(Model) -> Text,
    model_get_capabilities: unsafe extern "C" fn(Model, *mut Capabilities) -> c_int,
    capabilities_init: unsafe extern "C" fn(*mut Capabilities),
    session_params_init: unsafe extern "C" fn(*mut SessionParams),
    session_init: unsafe extern "C" fn(Model, *const SessionParams, *mut Session) -> c_int,
    session_free: unsafe extern "C" fn(Session),
    run_params_init: unsafe extern "C" fn(*mut RunParams),
    run: unsafe extern "C" fn(Session, *const f32, c_int, *const RunParams) -> c_int,
    full_text: unsafe extern "C" fn(Session) -> Text,
    detected_language: unsafe extern "C" fn(Session) -> Text,
    set_abort_callback: unsafe extern "C" fn(Session, Abort, *mut c_void),
}

/// A loaded model that is ready to listen.
pub struct Engine {
    api: Api,
    model: Model,
    session: Session,
    longest: usize,
    backend: String,
    /// The session holds a pointer to it.
    _stop: Arc<AtomicBool>,
    /// Goes last, the functions above are in it.
    _library: Library,
}

impl Engine {
    /// `stop` ends a run early. The library has to have been checked with its hash, see [`crate::store`].
    pub fn load(
        library: &Path,
        model: &Path,
        cpu: bool,
        threads: usize,
        stop: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        // Windows only looks beside a library for what it needs when its path has no slashes.
        let library = &std::path::absolute(library).map_err(|it| it.to_string())?;
        let folder = library.parent().ok_or("no folder")?;
        if !crate::store::contract(folder) {
            return Err("the engine is another version".into());
        }
        let library = open(library)?;
        // SAFETY: the hash of the package and its contract say that it is the version of this module.
        let api = unsafe { Api::new(&library) }.map_err(|it| it.to_string())?;
        // SAFETY: neither takes anything that could be wrong, and both exist since the first version.
        let (version, fits) = unsafe {
            (text((api.version)()), STRUCTS.iter().all(|(id, size)| (api.abi_struct_size)(*id) == *size))
        };
        if version != VERSION || !fits {
            return Err(format!("the engine is version {version}, not {VERSION}"));
        }

        let folder = path(folder)?;
        let model_path = path(model)?;
        // From here on `engine` frees whatever was made, whichever way this ends.
        let mut engine = Self {
            api,
            model: null_mut(),
            session: null_mut(),
            longest: 0,
            backend: String::new(),
            _stop: stop.clone(),
            _library: library,
        };
        let api = &engine.api;
        // SAFETY: every struct is filled in by its own init function, whose size was compared above, before a field
        // is set or it is handed on. The strings live until the end of this function, and `stop` as long as the
        // session: `Drop` frees that before the field goes.
        unsafe {
            (api.log_set)(Some(quiet), null_mut());
            let mut params = std::mem::zeroed::<BackendParams>();
            (api.backend_init_params_init)(&mut params);
            params.artifact_dir = folder.as_ptr();
            params.allowed_backends = if cpu { CPU_ONLY } else { EVERY_BACKEND };
            engine.check((api.init_backends_ex)(&params))?;

            let mut params = std::mem::zeroed::<LoadParams>();
            (api.model_load_params_init)(&mut params);
            let mut model = null_mut();
            let status = (api.model_load_file)(model_path.as_ptr(), &params, &mut model);
            engine.model = model;
            engine.check(status)?;

            let api = &engine.api;
            let mut capabilities = std::mem::zeroed::<Capabilities>();
            (api.capabilities_init)(&mut capabilities);
            engine.check((api.model_get_capabilities)(model, &mut capabilities))?;
            if capabilities.native_sample_rate != RATE as i32 {
                return Err(format!("the model hears {} Hz", capabilities.native_sample_rate));
            }

            let mut params = std::mem::zeroed::<SessionParams>();
            (api.session_params_init)(&mut params);
            params.n_threads = threads as c_int;
            let mut session = null_mut();
            let status = (api.session_init)(model, &params, &mut session);
            let backend = text((api.model_backend)(model));
            engine.session = session;
            engine.check(status)?;
            (engine.api.set_abort_callback)(session, Some(stopped), Arc::as_ptr(&stop).cast_mut().cast());
            engine.backend = backend;
            engine.longest = usize::try_from(capabilities.max_audio_ms).unwrap_or(0) * RATE / 1000;
        }
        Ok(engine)
    }

    fn check(&self, status: c_int) -> Result<(), String> {
        // SAFETY: the function takes every number and returns a string that is never freed.
        if status == OK { Ok(()) } else { Err(unsafe { text((self.api.status_string)(status)) }) }
    }
}

impl Recognize for Engine {
    fn longest(&self) -> usize {
        self.longest
    }

    fn backend(&self) -> &str {
        &self.backend
    }

    fn run(&mut self, samples: &[f32], language: Option<&str>) -> Result<Heard, RunError> {
        let broken = |it: String| RunError::Broken(it);
        let language = language.map(CString::new).transpose().map_err(|it| broken(it.to_string()))?;
        let length = c_int::try_from(samples.len()).map_err(|it| broken(it.to_string()))?;
        // SAFETY: `session` is one that was made in `load` and nobody else uses, as `self` is borrowed alone. The
        // samples and the language outlive the call, and the texts are copied before the next one.
        unsafe {
            let mut params = std::mem::zeroed::<RunParams>();
            (self.api.run_params_init)(&mut params);
            params.language = language.as_ref().map_or(null(), |it| it.as_ptr());
            let status = (self.api.run)(self.session, samples.as_ptr(), length, &params);
            let heard = |whole| Heard {
                text: text((self.api.full_text)(self.session)),
                language: Some(text((self.api.detected_language)(self.session))).filter(|it| !it.is_empty()),
                whole,
            };
            match status {
                OK => Ok(heard(true)),
                INPUT_TOO_SHORT => Ok(Heard { whole: true, ..Heard::default() }),
                INPUT_TOO_LONG => Ok(Heard::default()),
                OUTPUT_TRUNCATED | OUTPUT_REPETITION => Ok(heard(false)),
                ABORTED => Err(RunError::Stopped),
                status => Err(broken(text((self.api.status_string)(status)))),
            }
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: both were made by this library, are freed once, and the session goes before its model.
        unsafe {
            if !self.session.is_null() {
                (self.api.session_free)(self.session);
            }
            if !self.model.is_null() {
                (self.api.model_free)(self.model);
            }
        }
    }
}

/// Ends the process at once. The engine crashes when its libraries are torn down while it still works.
pub fn leave(code: u32) -> ! {
    #[cfg(windows)]
    // SAFETY: both functions take any process that is open, and this one always is.
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        TerminateProcess(GetCurrentProcess(), code);
    }
    #[cfg(unix)]
    // SAFETY: ends the process without running anything else.
    unsafe {
        libc::_exit(code as i32)
    }
    #[cfg(not(unix))]
    std::process::abort()
}

/// Said when Windows lacks what programs in C++ need.
pub const NO_RUNTIME: &str = "MSVCP140.dll is missing";

fn open(path: &Path) -> Result<Library, String> {
    #[cfg(windows)]
    {
        use libloading::os::windows;
        // SAFETY: the system's own library, whose start does nothing but set itself up.
        if unsafe { windows::Library::load_with_flags("msvcp140.dll", windows::LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .is_err()
        {
            return Err(NO_RUNTIME.into());
        }
        let flags = windows::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | windows::LOAD_LIBRARY_SEARCH_SYSTEM32;
        // SAFETY: the package was compared with its hash before it was unpacked. Only its own folder and that of
        // the system are searched for what it needs.
        let library = unsafe { windows::Library::load_with_flags(path, flags) };
        library.map(Library::from).map_err(|it| it.to_string())
    }
    #[cfg(not(windows))]
    // SAFETY: the package was compared with its hash before it was unpacked.
    unsafe {
        Library::new(path).map_err(|it| it.to_string())
    }
}

/// The library takes paths in UTF-8 on Windows and as they are elsewhere.
fn path(path: &Path) -> Result<CString, String> {
    #[cfg(unix)]
    let bytes = std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str());
    #[cfg(not(unix))]
    let bytes = path.to_str().ok_or("the path is not Unicode")?.as_bytes();
    CString::new(bytes).map_err(|it| it.to_string())
}

/// # Safety
/// `text` is null or a string that ends with a zero.
unsafe fn text(text: Text) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: see above.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

/// Nothing the engine says is kept: it could be about what was spoken.
unsafe extern "C" fn quiet(_: c_int, _: Text, _: *mut c_void) {}

unsafe extern "C" fn stopped(stop: *mut c_void) -> bool {
    // SAFETY: `load` gave it the flag, which lives as long as the session.
    unsafe { &*stop.cast::<AtomicBool>() }.load(Ordering::Relaxed)
}
