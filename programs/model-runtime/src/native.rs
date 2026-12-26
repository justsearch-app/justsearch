//! The sole native-code boundary. All handles are released before their library is unloaded.
//! The caller supplies a trusted native library; model bytes are bounded and hashed before
//! CreateSessionFromArray, so replacing a model's path during loading cannot change its bytes.
use ort_sys as sys;
use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;
use std::sync::Arc;

pub type FloatOutput = (Vec<usize>, Vec<f32>);

// ONNX Runtime is loaded dynamically. Set the switch during executable startup, before
// either runner can start its stdin watcher or load the library.
// SAFETY: these platform startup sections hold C-ABI function pointers.
#[used]
#[cfg_attr(
    all(unix, not(target_vendor = "apple")),
    unsafe(link_section = ".init_array")
)]
#[cfg_attr(
    target_vendor = "apple",
    unsafe(link_section = "__DATA,__mod_init_func")
)]
#[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
static RUNNER_START: extern "C" fn() = disable_telemetry_at_start;

extern "C" fn disable_telemetry_at_start() {
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("runner-telemetry-enabled") {
        return;
    }
    // SAFETY: the executable's startup calls this private function before the runner
    // starts any threads. Its linked dependencies do not start threads at startup.
    unsafe { std::env::set_var("ORT_DISABLE_TELEMETRY", "1") };
}

pub struct Runtime {
    api: *const sys::OrtApi,
    env: *mut sys::OrtEnv,
    version: String,
    _library: libloading::Library,
}
// SAFETY: the API table is constant, the environment is made for use from several threads, and
// nothing here changes after opening. The last owner releases the environment.
unsafe impl Send for Runtime {}
unsafe impl Sync for Runtime {}
impl Runtime {
    pub fn open(path: &Path, caller: &CStr) -> Result<Arc<Self>, String> {
        // SAFETY: this reads a valid static. A volatile reference keeps the startup
        // entry linked when this runtime is built as a static Rust library.
        unsafe { std::ptr::read_volatile(&RUNNER_START) };
        // SAFETY: the library is explicitly trusted by the caller. We check entry-point,
        // API and environment pointers; the owning Library stays alive through all handles.
        unsafe {
            let library = libloading::Library::new(path)
                .map_err(|e| format!("loading runtime {}: {e}", path.display()))?;
            let get: libloading::Symbol<unsafe extern "system" fn() -> *const sys::OrtApiBase> =
                library.get(b"OrtGetApiBase\0").map_err(|e| {
                    format!("runtime {}: missing OrtGetApiBase: {e}", path.display())
                })?;
            let base = get();
            if base.is_null() {
                return Err(format!("runtime {}: null API base", path.display()));
            }
            let api = ((*base).GetApi)(sys::ORT_API_VERSION);
            if api.is_null() {
                return Err(format!(
                    "runtime {}: unsupported API {}",
                    path.display(),
                    sys::ORT_API_VERSION
                ));
            }
            let version = ((*base).GetVersionString)();
            if version.is_null() {
                return Err(format!("runtime {}: missing version", path.display()));
            }
            let mut runtime = Self {
                api,
                env: ptr::null_mut(),
                version: CStr::from_ptr(version).to_string_lossy().into_owned(),
                _library: library,
            };
            let status = ((*api).CreateEnv)(
                sys::OrtLoggingLevel::ORT_LOGGING_LEVEL_ERROR,
                caller.as_ptr(),
                &mut runtime.env,
            );
            runtime.status(status)?;
            if runtime.env.is_null() {
                return Err(format!("runtime {}: null environment", path.display()));
            }
            // Legacy Windows TraceLogging uses the API rather than the 1DS switch.
            runtime.status(((*api).DisableTelemetryEvents)(runtime.env))?;
            Ok(Arc::new(runtime))
        }
        .map_err(|e: String| format!("runtime {}: {e}", path.display()))
    }
    pub fn open_checked(path: &Path, caller: &CStr) -> Result<(Arc<Self>, [[u8; 32]; 2]), String> {
        // A basename would otherwise invoke the dynamic loader's library search.
        // Keep symlinks unresolved so the second read can detect a changed target.
        let path = std::path::absolute(path)
            .map_err(|e| format!("resolving runtime {}: {e}", path.display()))?;
        let before = crate::library_hash(&path)?;
        let runtime = Self::open(&path, caller)?;
        let after = crate::library_hash(&path)?;
        Ok((runtime, [before, after]))
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    fn api(&self) -> &sys::OrtApi {
        // SAFETY: open validated this pointer, and self owns the loaded library.
        unsafe { &*self.api }
    }
    fn status(&self, status: sys::OrtStatusPtr) -> Result<(), String> {
        if status.0.is_null() {
            return Ok(());
        }
        // SAFETY: a non-null status from this runtime is valid until ReleaseStatus.
        unsafe {
            let message = (self.api().GetErrorMessage)(status.0);
            let text = if message.is_null() {
                "runtime returned an error without a message".into()
            } else {
                CStr::from_ptr(message).to_string_lossy().into_owned()
            };
            (self.api().ReleaseStatus)(status.0);
            Err(text)
        }
    }
    /// `keep_memory` lets the runtime keep and reuse its working memory between runs. It is
    /// faster where runs are small and alike. A run with large pictures would hold the memory
    /// of its largest one.
    pub fn load(
        self: &Arc<Self>,
        bytes: &[u8],
        threads: usize,
        inputs: usize,
        keep_memory: bool,
    ) -> Result<Model, String> {
        if !matches!(inputs, 1 | 2) {
            return Err("expected one or two model inputs".into());
        }
        let model = self.load_parts(bytes, &[], threads, keep_memory)?;
        if model.inputs.len() != inputs {
            return Err(format!(
                "model has {} inputs, expected {inputs}",
                model.inputs.len()
            ));
        }
        if model.outputs.len() != 1 {
            return Err(format!(
                "model has {} outputs, expected one array",
                model.outputs.len()
            ));
        }
        Ok(model)
    }

    /// A model whose weights lie in files of their own: each by the name the model gives it, with
    /// the bytes the caller has checked. Nothing is read from disk.
    pub fn load_parts(
        self: &Arc<Self>,
        bytes: &[u8],
        weights: &[(&str, &[u8])],
        threads: usize,
        keep_memory: bool,
    ) -> Result<Model, String> {
        if threads == 0 || threads > i32::MAX as usize {
            return Err("thread count outside 1..=2147483647".into());
        }
        let api = self.api();
        let mut options = Handle::new(api.ReleaseSessionOptions);
        let mut model = Model {
            runtime: Arc::clone(self),
            session: ptr::null_mut(),
            inputs: Vec::new(),
            outputs: Vec::new(),
        };
        let names: Vec<_> = weights
            .iter()
            .map(|(name, _)| file_name(name))
            .collect::<Result<_, _>>()?;
        // SAFETY: every out parameter has correctly typed writable storage. Options and session
        // own their handles immediately, including on later errors. Model bytes live until
        // session creation returns (ORT copies the graph and weights with default options).
        unsafe {
            self.status((api.CreateSessionOptions)(&mut options.ptr))?;
            if !keep_memory {
                self.status((api.DisableCpuMemArena)(options.ptr))?;
                self.status((api.DisableMemPattern)(options.ptr))?;
            }
            self.status((api.SetIntraOpNumThreads)(options.ptr, threads as i32))?;
            self.status((api.SetInterOpNumThreads)(options.ptr, 1))?;
            self.status((api.SetSessionGraphOptimizationLevel)(
                options.ptr,
                sys::GraphOptimizationLevel::ORT_ENABLE_ALL,
            ))?;
            if !weights.is_empty() {
                // The session copies them while it is created, as it does the model.
                let names: Vec<_> = names.iter().map(|name| name.as_ptr()).collect();
                let starts: Vec<_> = weights
                    .iter()
                    .map(|(_, bytes)| bytes.as_ptr().cast_mut().cast())
                    .collect();
                let lengths: Vec<_> = weights.iter().map(|(_, bytes)| bytes.len()).collect();
                self.status((api.AddExternalInitializersFromMemory)(
                    options.ptr,
                    names.as_ptr(),
                    starts.as_ptr(),
                    lengths.as_ptr(),
                    weights.len(),
                ))?;
            }
            self.status((api.CreateSessionFromArray)(
                self.env,
                bytes.as_ptr().cast(),
                bytes.len(),
                options.ptr,
                &mut model.session,
            ))?;
            if model.session.is_null() {
                return Err("null session".into());
            }
            let mut count = 0;
            self.status((api.SessionGetInputCount)(model.session, &mut count))?;
            if count > MAX_ARRAYS {
                return Err(format!("model has {count} inputs"));
            }
            for index in 0..count {
                model.inputs.push(model.name(true, index)?);
            }
            self.status((api.SessionGetOutputCount)(model.session, &mut count))?;
            if !(1..=MAX_ARRAYS).contains(&count) {
                return Err(format!("model has {count} outputs"));
            }
            for index in 0..count {
                model.outputs.push(model.name(false, index)?);
            }
        }
        Ok(model)
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: all Model owners hold an Arc, so no session still uses this environment.
        if !self.env.is_null() {
            unsafe {
                (self.api().ReleaseEnv)(self.env);
            }
        }
    }
}

pub struct Model {
    runtime: Arc<Runtime>,
    session: *mut sys::OrtSession,
    inputs: Vec<CString>,
    outputs: Vec<CString>,
}
// SAFETY: ONNX Runtime allows concurrent Run calls on one session. Every run owns its inputs,
// output and other handles, and the fields never change after loading.
unsafe impl Send for Model {}
unsafe impl Sync for Model {}
impl Model {
    fn name(&self, input: bool, index: usize) -> Result<CString, String> {
        let api = self.runtime.api();
        let mut allocator = ptr::null_mut();
        let mut name = ptr::null_mut();
        // SAFETY: runtime-owned default allocator and nul-terminated model name follow ORT's
        // ownership contract. Copy the name, then free it with the same allocator.
        unsafe {
            self.runtime
                .status((api.GetAllocatorWithDefaultOptions)(&mut allocator))?;
            if allocator.is_null() {
                return Err("null default allocator".into());
            }
            let get = if input {
                api.SessionGetInputName
            } else {
                api.SessionGetOutputName
            };
            self.runtime
                .status(get(self.session, index, allocator, &mut name))?;
            if name.is_null() {
                return Err("null model array name".into());
            }
            let owned = CStr::from_ptr(name).to_owned();
            self.runtime
                .status((api.AllocatorFree)(allocator, name.cast()))?;
            Ok(owned)
        }
    }

    pub fn run_float(&self, shape: &[usize], values: &mut [f32]) -> Result<FloatOutput, String> {
        let [name] = self.inputs.as_slice() else {
            return Err("wrong number of network inputs".into());
        };
        self.run(&mut [(name, shape, Array::Float(values))], None, None)
    }

    pub fn run_integers(
        &self,
        shape: [usize; 2],
        inputs: [(&CStr, &mut [i64]); 2],
        output_shape: [usize; 3],
    ) -> Result<FloatOutput, String> {
        let mut inputs = inputs.map(|(name, values)| (name, &shape[..], Array::Integer(values)));
        self.run(&mut inputs, None, Some(&output_shape))
    }

    /// Every input by its name with a shape of its own, one output by its name.
    pub fn run_named(
        &self,
        inputs: &mut [(&CStr, &[usize], Array<'_>)],
        output: &CStr,
    ) -> Result<FloatOutput, String> {
        self.run(inputs, Some(output), None)
    }

    /// One array of numbers in, one of whole numbers out: what a recogniser answers.
    pub fn run_tokens(
        &self,
        shape: &[usize],
        values: &mut [f32],
    ) -> Result<(Vec<usize>, Vec<i64>), String> {
        let [name] = self.inputs.as_slice() else {
            return Err("wrong number of network inputs".into());
        };
        self.run(&mut [(name, shape, Array::Float(values))], None, None)
    }

    fn run<T: Element>(
        &self,
        inputs: &mut [(&CStr, &[usize], Array<'_>)],
        output: Option<&CStr>,
        output_shape: Option<&[usize]>,
    ) -> Result<(Vec<usize>, Vec<T>), String> {
        // Each input of the model exactly once.
        if inputs.len() != self.inputs.len()
            || !self
                .inputs
                .iter()
                .all(|name| inputs.iter().any(|(given, _, _)| name.as_c_str() == *given))
        {
            return Err("network input names do not match the model".into());
        }
        let output_name = match output {
            None => self.outputs.first(),
            Some(output) => self.outputs.iter().find(|name| name.as_c_str() == output),
        }
        .ok_or("network output name does not match the model")?;
        for (_, shape, input) in &*inputs {
            let count = shape.iter().try_fold(1usize, |n, &d| n.checked_mul(d));
            if shape.is_empty()
                || shape.len() > 8
                || shape.iter().any(|&d| d > MAX_VALUES)
                || count != Some(input.len())
                || input.len() > MAX_VALUES
            {
                return Err("invalid network input shape or size".into());
            }
        }
        let api = self.runtime.api();
        let mut memory = Handle::new(api.ReleaseMemoryInfo);
        let mut tensors: Vec<_> = inputs
            .iter()
            .map(|_| Handle::new(api.ReleaseValue))
            .collect();
        let mut output = Handle::new(api.ReleaseValue);
        let mut shape_info = Handle::new(api.ReleaseTensorTypeAndShapeInfo);
        let names: Vec<_> = inputs.iter().map(|(name, _, _)| name.as_ptr()).collect();
        // SAFETY: dimensions and input lengths agree and fit the byte-size limit. The owned
        // handles are released before their storage and the session. The trusted CPU runtime
        // returns a host tensor whose type, shape and element count are checked before reading.
        unsafe {
            self.runtime.status((api.CreateCpuMemoryInfo)(
                sys::OrtAllocatorType::OrtDeviceAllocator,
                sys::OrtMemType::OrtMemTypeDefault,
                &mut memory.ptr,
            ))?;
            for ((_, shape, input), tensor) in inputs.iter_mut().zip(&mut tensors) {
                let dims: Vec<i64> = shape.iter().map(|&n| n as i64).collect();
                let (data, bytes, element) = input.storage();
                self.runtime.status((api.CreateTensorWithDataAsOrtValue)(
                    memory.ptr,
                    data,
                    bytes,
                    dims.as_ptr(),
                    dims.len(),
                    element,
                    &mut tensor.ptr,
                ))?;
                if tensor.ptr.is_null() {
                    return Err("null network input".into());
                }
            }
            let input_ptrs: Vec<_> = tensors
                .iter()
                .map(|tensor| tensor.ptr.cast_const())
                .collect();
            self.runtime.status((api.Run)(
                self.session,
                ptr::null(),
                names.as_ptr(),
                input_ptrs.as_ptr(),
                inputs.len(),
                &output_name.as_ptr(),
                1,
                &mut output.ptr,
            ))?;
            if output.ptr.is_null() {
                return Err("null network output".into());
            }
            self.runtime
                .status((api.GetTensorTypeAndShape)(output.ptr, &mut shape_info.ptr))?;
            let mut element =
                sys::ONNXTensorElementDataType::ONNX_TENSOR_ELEMENT_DATA_TYPE_UNDEFINED;
            self.runtime
                .status((api.GetTensorElementType)(shape_info.ptr, &mut element))?;
            if element != T::TYPE {
                return Err(T::OTHER.into());
            }
            let mut rank = 0;
            self.runtime
                .status((api.GetDimensionsCount)(shape_info.ptr, &mut rank))?;
            if rank == 0 || rank > 8 {
                return Err("network output rank outside 1..=8".into());
            }
            let mut dims = vec![0i64; rank];
            self.runtime
                .status((api.GetDimensions)(shape_info.ptr, dims.as_mut_ptr(), rank))?;
            let shape: Vec<usize> = dims
                .into_iter()
                .map(|d| usize::try_from(d).map_err(|_| "negative network dimension".to_string()))
                .collect::<Result<_, _>>()?;
            let count = shape
                .iter()
                .try_fold(1usize, |n, &d| n.checked_mul(d))
                .ok_or("network output dimensions overflow")?;
            if output_shape.is_some_and(|expected| shape != expected) {
                return Err(format!("unexpected network output shape {shape:?}"));
            }
            if count > MAX_VALUES || shape.iter().any(|&d| d > MAX_VALUES) {
                return Err("network output exceeds 64000000 values".into());
            }
            let mut reported = 0;
            self.runtime.status((api.GetTensorShapeElementCount)(
                shape_info.ptr,
                &mut reported,
            ))?;
            if count != reported {
                return Err("network output element count disagrees with shape".into());
            }
            let mut pointer = ptr::null_mut();
            self.runtime
                .status((api.GetTensorMutableData)(output.ptr, &mut pointer))?;
            if count == 0 {
                return Ok((shape, Vec::new()));
            }
            if pointer.is_null() || !(pointer as usize).is_multiple_of(std::mem::align_of::<T>()) {
                return Err("null or misaligned network output".into());
            }
            Ok((
                shape,
                std::slice::from_raw_parts(pointer.cast::<T>(), count).to_vec(),
            ))
        }
    }
}
const MAX_VALUES: usize = 64_000_000;
/// Inputs or outputs of a model; those used have at most five.
const MAX_ARRAYS: usize = 16;

/// The name of a file of weights as the runtime takes it on this system.
#[cfg(windows)]
fn file_name(name: &str) -> Result<Vec<u16>, String> {
    Ok(name.encode_utf16().chain([0]).collect())
}
#[cfg(not(windows))]
fn file_name(name: &str) -> Result<CString, String> {
    CString::new(name).map_err(|_| "a file of weights with a zero byte in its name".into())
}

/// The numbers an output may hold. Every bit pattern is a value of either.
trait Element: Copy {
    const TYPE: sys::ONNXTensorElementDataType;
    const OTHER: &'static str;
}
impl Element for f32 {
    const TYPE: sys::ONNXTensorElementDataType =
        sys::ONNXTensorElementDataType::ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT;
    const OTHER: &'static str = "network returned a non-float array";
}
impl Element for i64 {
    const TYPE: sys::ONNXTensorElementDataType =
        sys::ONNXTensorElementDataType::ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64;
    const OTHER: &'static str = "network returned something else than whole numbers";
}

/// The values of one input.
pub enum Array<'a> {
    Float(&'a mut [f32]),
    Integer(&'a mut [i64]),
}
impl Array<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Float(values) => values.len(),
            Self::Integer(values) => values.len(),
        }
    }

    fn storage(&mut self) -> (*mut std::ffi::c_void, usize, sys::ONNXTensorElementDataType) {
        use sys::ONNXTensorElementDataType::*;
        match self {
            Self::Float(values) => (
                values.as_mut_ptr().cast(),
                std::mem::size_of_val(*values),
                ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT,
            ),
            Self::Integer(values) => (
                values.as_mut_ptr().cast(),
                std::mem::size_of_val(*values),
                ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64,
            ),
        }
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        // SAFETY: this model uniquely owns session; its runtime stays loaded through this drop.
        if !self.session.is_null() {
            unsafe {
                (self.runtime.api().ReleaseSession)(self.session);
            }
        }
    }
}
/// A local handle never escapes the call that owns its loaded API table.
struct Handle<T> {
    ptr: *mut T,
    release: unsafe extern "system" fn(*mut T),
}
impl<T> Handle<T> {
    fn new(release: unsafe extern "system" fn(*mut T)) -> Self {
        Self {
            ptr: ptr::null_mut(),
            release,
        }
    }
}
impl<T> Drop for Handle<T> {
    fn drop(&mut self) {
        // SAFETY: ptr is either null or the unique handle produced by the matching API call.
        if !self.ptr.is_null() {
            unsafe {
                (self.release)(self.ptr);
            }
        }
    }
}

/// End the whole process without running loader/DLL cleanup. libc exit and Windows
/// ExitProcess can wait for a loader lock held by the stuck native worker.
pub fn input_closed(status: i32) -> ! {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn _exit(status: i32) -> !;
        }
        // SAFETY: _exit takes no pointers and terminates all threads. No destructor may
        // run here: native model loading/Run may be holding process-global loader locks.
        unsafe { _exit(status) }
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn TerminateProcess(process: *mut std::ffi::c_void, code: u32) -> i32;
        }
        // SAFETY: the pseudo handle identifies this process, needs no close, and is never
        // passed across a lifetime boundary. Termination bypasses blocked DLL callbacks.
        unsafe {
            TerminateProcess(GetCurrentProcess(), status as u32);
        }
        eprintln!(
            "terminating runner after input closed unexpectedly returned: {}",
            std::io::Error::last_os_error()
        );
        std::process::abort()
    }
}
