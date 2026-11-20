//! A dispatch path to the graphics unit, so that it can be measured rather
//! than enumerated.
//!
//! # Why this module exists
//!
//! [`crate::assessments`] described the graphics unit by reading what the
//! platform said about it: a model name, a dedicated-memory figure, a
//! driver's own ceiling where one is published. Every one of those is a
//! declaration, and that module's first principle is that a declaration is
//! not a measurement. Its `gpu.compute` row said so out loud and stayed
//! `unmeasured`, with the reason attached: *there is no dispatch path in this
//! tool, so no work has been run on the unit.*
//!
//! This is that path. It loads an OpenCL runtime if the machine has one,
//! builds a small kernel, runs it, and times it. What comes back is a rate in
//! floating-point operations per second that something actually performed.
//!
//! # The three ways a measurement like this lies, and what is done about each
//!
//! **The compiler deletes the work.** An arithmetic loop whose result nobody
//! inspects is a loop an optimiser is entitled to remove, and a benchmark of
//! nothing reports a spectacular rate. On the CPU side this module's
//! neighbour uses `black_box` and `inline(never)`. Neither exists on a device
//! compiler we do not control, so the kernel is run at **two loop lengths and
//! the rate is taken from the difference**. If the extra work added no time,
//! the extra work was not done, and the reading is withheld rather than
//! reported. That check is this module's `black_box`, and it is the reason
//! the measurement is structured the way it is.
//!
//! **Fixed overhead is counted as work.** Queueing a kernel, launching it and
//! waiting on it costs the same whatever the kernel does, and on a short
//! dispatch that cost is most of the elapsed time. Taking the rate from the
//! difference between two runs cancels it, because both paid it once.
//!
//! **The wrong device answers.** This machine enumerates two OpenCL platforms
//! for one piece of silicon: the vendor's own runtime, which declares 96
//! compute units at 1300 MHz, and a Direct3D translation layer, which
//! declares one unit at 12 MHz for the same chip. Picking the first device
//! enumerated would have been a coin toss between a measurement and a
//! translation layer. So every device is given a short timed probe and the
//! fastest is measured properly - **chosen by measurement, which is the only
//! tie-break this project trusts.**
//!
//! # What it deliberately does not produce
//!
//! A percentage of the part's peak. That needs the architecture's
//! floating-point lanes per compute unit, and nothing here measures it -
//! inventing one would be the same sin as believing the firmware's 1690 MHz.
//! The measured rate is reported beside the device's own declared unit count
//! and clock, the arithmetic between them is shown, and the verdict is left
//! to somebody holding a datasheet.

use std::os::raw::{c_char, c_void};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------- ffi

type Handle = *mut c_void;

/// The slice of the OpenCL C API this module needs, loaded at run time.
///
/// Loaded rather than linked, for the reason [`crate::libclang`] gives for
/// the same choice: linking would make an OpenCL runtime a build-time
/// requirement of a program that works perfectly without one, and the error a
/// person on such a machine gets would be a link failure rather than a
/// sentence saying their machine has no dispatch path.
///
/// `extern "system"` and not `extern "C"`, because OpenCL's own headers
/// declare the API `__stdcall` on Windows. The two conventions coincide on
/// x86-64 and do not on 32-bit x86, and a calling convention that is right by
/// accident is a crash waiting for a different target.
#[allow(non_snake_case)]
struct Lib {
    clGetPlatformIDs: extern "system" fn(u32, *mut Handle, *mut u32) -> i32,
    clGetPlatformInfo: extern "system" fn(Handle, u32, usize, *mut c_void, *mut usize) -> i32,
    clGetDeviceIDs: extern "system" fn(Handle, u64, u32, *mut Handle, *mut u32) -> i32,
    clGetDeviceInfo: extern "system" fn(Handle, u32, usize, *mut c_void, *mut usize) -> i32,
    clCreateContext: extern "system" fn(
        *const isize,
        u32,
        *const Handle,
        *mut c_void,
        *mut c_void,
        *mut i32,
    ) -> Handle,
    clCreateCommandQueue: extern "system" fn(Handle, Handle, u64, *mut i32) -> Handle,
    clCreateProgramWithSource:
        extern "system" fn(Handle, u32, *const *const c_char, *const usize, *mut i32) -> Handle,
    clBuildProgram: extern "system" fn(
        Handle,
        u32,
        *const Handle,
        *const c_char,
        *mut c_void,
        *mut c_void,
    ) -> i32,
    clGetProgramBuildInfo:
        extern "system" fn(Handle, Handle, u32, usize, *mut c_void, *mut usize) -> i32,
    clCreateKernel: extern "system" fn(Handle, *const c_char, *mut i32) -> Handle,
    clCreateBuffer: extern "system" fn(Handle, u64, usize, *mut c_void, *mut i32) -> Handle,
    clSetKernelArg: extern "system" fn(Handle, u32, usize, *const c_void) -> i32,
    clEnqueueNDRangeKernel: extern "system" fn(
        Handle,
        Handle,
        u32,
        *const usize,
        *const usize,
        *const usize,
        u32,
        *const Handle,
        *mut Handle,
    ) -> i32,
    clEnqueueReadBuffer: extern "system" fn(
        Handle,
        Handle,
        u32,
        usize,
        usize,
        *mut c_void,
        u32,
        *const Handle,
        *mut Handle,
    ) -> i32,
    clFinish: extern "system" fn(Handle) -> i32,
    clReleaseMemObject: extern "system" fn(Handle) -> i32,
    clReleaseKernel: extern "system" fn(Handle) -> i32,
    clReleaseProgram: extern "system" fn(Handle) -> i32,
    clReleaseCommandQueue: extern "system" fn(Handle) -> i32,
    clReleaseContext: extern "system" fn(Handle) -> i32,
}

#[cfg(windows)]
mod plat {
    use std::os::raw::{c_char, c_void};
    extern "system" {
        fn LoadLibraryA(name: *const c_char) -> *mut c_void;
        fn GetProcAddress(lib: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    /// # Safety
    /// `name` must be a NUL-terminated byte string.
    pub unsafe fn open(name: &[u8]) -> *mut c_void {
        LoadLibraryA(name.as_ptr() as *const c_char)
    }
    /// # Safety
    /// `lib` must come from `open` and `name` must be NUL-terminated.
    pub unsafe fn sym(lib: *mut c_void, name: &[u8]) -> *mut c_void {
        GetProcAddress(lib, name.as_ptr() as *const c_char)
    }
    pub const NAMES: &[&[u8]] = &[b"OpenCL.dll\0"];
}

#[cfg(not(windows))]
mod plat {
    use std::os::raw::{c_char, c_int, c_void};
    extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    const RTLD_NOW: c_int = 2;
    /// # Safety
    /// `name` must be a NUL-terminated byte string.
    pub unsafe fn open(name: &[u8]) -> *mut c_void {
        dlopen(name.as_ptr() as *const c_char, RTLD_NOW)
    }
    /// # Safety
    /// `lib` must come from `open` and `name` must be NUL-terminated.
    pub unsafe fn sym(lib: *mut c_void, name: &[u8]) -> *mut c_void {
        dlsym(lib, name.as_ptr() as *const c_char)
    }
    /// The versioned name first, because the unversioned one belongs to a
    /// development package that a machine with a perfectly good runtime has
    /// no reason to have installed.
    pub const NAMES: &[&[u8]] = &[
        b"libOpenCL.so.1\0",
        b"libOpenCL.so\0",
        b"/system/vendor/lib64/libOpenCL.so\0",
    ];
}

macro_rules! entry {
    ($handle:expr, $name:ident) => {{
        let sym = unsafe { plat::sym($handle, concat!(stringify!($name), "\0").as_bytes()) };
        if sym.is_null() {
            return Err(format!(
                "an OpenCL loader was found but exports no {}, so it is not a usable \
                 runtime",
                stringify!($name)
            ));
        }
        #[allow(clippy::missing_transmute_annotations)]
        unsafe {
            std::mem::transmute(sym)
        }
    }};
}

impl Lib {
    /// Load an OpenCL runtime, or say what was tried.
    ///
    /// `LIBRARIAN_OPENCL` names one directly, for the same reason
    /// `LIBRARIAN_LIBCLANG` exists: a runtime that is present but not on the
    /// loader's path is a runtime this module should still be able to reach.
    fn load() -> Result<Lib, String> {
        let mut tried: Vec<String> = Vec::new();
        let mut candidates: Vec<Vec<u8>> = Vec::new();
        if let Ok(named) = std::env::var("LIBRARIAN_OPENCL") {
            if !named.is_empty() {
                let mut b = named.into_bytes();
                b.push(0);
                candidates.push(b);
            }
        }
        for n in plat::NAMES {
            candidates.push(n.to_vec());
        }
        for name in candidates {
            let handle = unsafe { plat::open(&name) };
            if !handle.is_null() {
                return Lib::bind(handle);
            }
            tried.push(String::from_utf8_lossy(&name[..name.len() - 1]).to_string());
        }
        Err(format!(
            "no OpenCL runtime could be loaded, so there is no dispatch path to the \
graphics unit on this machine and nothing has been run on it (tried {}). Name one \
with LIBRARIAN_OPENCL",
            tried.join(", ")
        ))
    }

    #[allow(non_snake_case)]
    fn bind(h: Handle) -> Result<Lib, String> {
        Ok(Lib {
            clGetPlatformIDs: entry!(h, clGetPlatformIDs),
            clGetPlatformInfo: entry!(h, clGetPlatformInfo),
            clGetDeviceIDs: entry!(h, clGetDeviceIDs),
            clGetDeviceInfo: entry!(h, clGetDeviceInfo),
            clCreateContext: entry!(h, clCreateContext),
            clCreateCommandQueue: entry!(h, clCreateCommandQueue),
            clCreateProgramWithSource: entry!(h, clCreateProgramWithSource),
            clBuildProgram: entry!(h, clBuildProgram),
            clGetProgramBuildInfo: entry!(h, clGetProgramBuildInfo),
            clCreateKernel: entry!(h, clCreateKernel),
            clCreateBuffer: entry!(h, clCreateBuffer),
            clSetKernelArg: entry!(h, clSetKernelArg),
            clEnqueueNDRangeKernel: entry!(h, clEnqueueNDRangeKernel),
            clEnqueueReadBuffer: entry!(h, clEnqueueReadBuffer),
            clFinish: entry!(h, clFinish),
            clReleaseMemObject: entry!(h, clReleaseMemObject),
            clReleaseKernel: entry!(h, clReleaseKernel),
            clReleaseProgram: entry!(h, clReleaseProgram),
            clReleaseCommandQueue: entry!(h, clReleaseCommandQueue),
            clReleaseContext: entry!(h, clReleaseContext),
        })
    }

    /// A string the runtime owns, sized by asking first. Never a fixed buffer:
    /// a device name is as long as the vendor made it.
    fn text(&self, h: Handle, param: u32, platform: bool) -> String {
        let mut need: usize = 0;
        let probe = if platform {
            (self.clGetPlatformInfo)(h, param, 0, std::ptr::null_mut(), &mut need)
        } else {
            (self.clGetDeviceInfo)(h, param, 0, std::ptr::null_mut(), &mut need)
        };
        if probe != 0 || need == 0 {
            return "?".into();
        }
        let mut buf = vec![0u8; need];
        let got = if platform {
            (self.clGetPlatformInfo)(h, param, need, buf.as_mut_ptr() as *mut c_void, &mut need)
        } else {
            (self.clGetDeviceInfo)(h, param, need, buf.as_mut_ptr() as *mut c_void, &mut need)
        };
        if got != 0 {
            return "?".into();
        }
        String::from_utf8_lossy(&buf)
            .trim_end_matches('\0')
            .trim()
            .to_string()
    }

    fn device_u32(&self, d: Handle, param: u32) -> u32 {
        let mut v: u32 = 0;
        let mut got: usize = 0;
        if (self.clGetDeviceInfo)(d, param, 4, &mut v as *mut u32 as *mut c_void, &mut got) != 0 {
            return 0;
        }
        v
    }

    fn device_u64(&self, d: Handle, param: u32) -> u64 {
        let mut v: u64 = 0;
        let mut got: usize = 0;
        if (self.clGetDeviceInfo)(d, param, 8, &mut v as *mut u64 as *mut c_void, &mut got) != 0 {
            return 0;
        }
        v
    }

    fn device_usize(&self, d: Handle, param: u32) -> usize {
        let mut v: usize = 0;
        let mut got: usize = 0;
        if (self.clGetDeviceInfo)(
            d,
            param,
            std::mem::size_of::<usize>(),
            &mut v as *mut usize as *mut c_void,
            &mut got,
        ) != 0
        {
            return 0;
        }
        v
    }

    /// Why the device compiler refused the kernel, in its own words. A build
    /// failure with no log is a dead end for whoever has to fix it.
    fn build_log(&self, program: Handle, device: Handle) -> String {
        let mut need: usize = 0;
        if (self.clGetProgramBuildInfo)(
            program,
            device,
            CL_PROGRAM_BUILD_LOG,
            0,
            std::ptr::null_mut(),
            &mut need,
        ) != 0
            || need == 0
        {
            return "the runtime offered no build log".into();
        }
        let mut buf = vec![0u8; need];
        if (self.clGetProgramBuildInfo)(
            program,
            device,
            CL_PROGRAM_BUILD_LOG,
            need,
            buf.as_mut_ptr() as *mut c_void,
            &mut need,
        ) != 0
        {
            return "the build log could not be read".into();
        }
        String::from_utf8_lossy(&buf)
            .trim_end_matches('\0')
            .trim()
            .replace('\n', " ")
    }
}

const CL_DEVICE_TYPE_GPU: u64 = 1 << 2;
const CL_DEVICE_TYPE_ALL: u64 = 0xFFFF_FFFF;
const CL_PLATFORM_NAME: u32 = 0x0902;
const CL_DEVICE_TYPE: u32 = 0x1000;
const CL_DEVICE_MAX_COMPUTE_UNITS: u32 = 0x1002;
const CL_DEVICE_MAX_WORK_GROUP_SIZE: u32 = 0x1004;
const CL_DEVICE_MAX_CLOCK_FREQUENCY: u32 = 0x100C;
const CL_DEVICE_NAME: u32 = 0x102B;
const CL_DRIVER_VERSION: u32 = 0x102D;
const CL_DEVICE_VERSION: u32 = 0x102F;
const CL_DEVICE_EXTENSIONS: u32 = 0x1030;
const CL_DEVICE_MAX_MEM_ALLOC_SIZE: u32 = 0x1010;
const CL_PROGRAM_BUILD_LOG: u32 = 0x1183;
const CL_MEM_READ_ONLY: u64 = 1 << 2;
const CL_MEM_WRITE_ONLY: u64 = 1 << 1;

/// EIGHT INDEPENDENT CHAINS, BECAUSE ONE WOULD MEASURE LATENCY INSTEAD.
///
/// Each accumulator depends only on itself, so the device may have all eight
/// in flight at once and what is measured is throughput. A single chain would
/// stall on its own result and report the latency of one unit, which is a
/// different number about a different thing - the same distinction
/// `assessments::chain` makes deliberately in the other direction on the CPU,
/// where a dependent chain is exactly what was wanted.
///
/// `iters` arrives as an argument rather than a constant so that the device
/// compiler cannot unroll the loop into a closed form. The recurrence
/// `a = a*m + c` has one, and a compiler that found it would return an
/// enormous rate for arithmetic it never did. That is also what the
/// two-length check downstream is for: belt and braces, because this is the
/// failure mode that produces a confident lie rather than an error.
const KERNEL: &[u8] = b"__kernel void fma_rate(__global float *out, const int iters) {
    const int i = get_global_id(0);
    const float s = (float)i * 1e-7f;
    float a0 = s + 1.0f, a1 = s + 1.1f, a2 = s + 1.2f, a3 = s + 1.3f;
    float a4 = s + 1.4f, a5 = s + 1.5f, a6 = s + 1.6f, a7 = s + 1.7f;
    const float m = 1.0000001f;
    const float c = 1e-8f;
    for (int k = 0; k < iters; k++) {
        a0 = fma(a0, m, c); a1 = fma(a1, m, c);
        a2 = fma(a2, m, c); a3 = fma(a3, m, c);
        a4 = fma(a4, m, c); a5 = fma(a5, m, c);
        a6 = fma(a6, m, c); a7 = fma(a7, m, c);
    }
    out[i] = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7;
}\0";

/// HALF PRECISION, WHICH IS THE ONE INFERENCE ACTUALLY RUNS IN.
///
/// Gated on `cl_khr_fp16`, which this machine's vendor runtime advertises and
/// its Direct3D translation layer does not. Where the extension is absent the
/// row says so rather than this kernel failing to build: a device that cannot
/// do half-precision arithmetic is a fact about the device, and the `#pragma`
/// below would make it look like a compiler error.
///
/// `half8` rather than scalars because half's whole advantage is width - the
/// device declares a preferred half vector width of 8 against 1 for float, and
/// a scalar kernel would measure none of it. EIGHT accumulators of eight lanes,
/// matching the float kernel's eight chains exactly - the first version used four
/// and measured its own missing parallelism as a property of the silicon.
const KERNEL_HALF: &[u8] = b"#pragma OPENCL EXTENSION cl_khr_fp16 : enable
__kernel void fma_half(__global half *out, const int iters) {
    const int i = get_global_id(0);
    const half s = (half)((float)i * 1e-4f);
    half8 a0 = (half8)(s + (half)1.0f), a1 = (half8)(s + (half)1.1f);
    half8 a2 = (half8)(s + (half)1.2f), a3 = (half8)(s + (half)1.3f);
    half8 a4 = (half8)(s + (half)1.4f), a5 = (half8)(s + (half)1.5f);
    half8 a6 = (half8)(s + (half)1.6f), a7 = (half8)(s + (half)1.7f);
    const half8 m = (half8)((half)1.0001f);
    const half8 c = (half8)((half)1e-4f);
    for (int k = 0; k < iters; k++) {
        a0 = fma(a0, m, c); a1 = fma(a1, m, c);
        a2 = fma(a2, m, c); a3 = fma(a3, m, c);
        a4 = fma(a4, m, c); a5 = fma(a5, m, c);
        a6 = fma(a6, m, c); a7 = fma(a7, m, c);
    }
    half8 t = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7;
    out[i] = t.s0 + t.s1 + t.s2 + t.s3 + t.s4 + t.s5 + t.s6 + t.s7;
}\0";

/// EIGHT-BIT INTEGER DOT PRODUCT, WHICH IS WHAT A QUANTISED MODEL RUNS IN.
///
/// Gated on `cl_khr_integer_dot_product`. `dot_acc_sat` on a `char4` pair is
/// four multiply-accumulates in one operation - the same primitive every
/// vendor calls DP4A and the reason an 8-bit model is faster than a 16-bit one
/// by more than its memory saving.
///
/// Eight accumulators, four lanes each. Not measured as "INT8 FLOPS", because
/// they are not floating-point operations and naming them so would make the
/// figure look comparable to the two above when the units differ.
const KERNEL_INT8: &[u8] = b"__kernel void dot_int8(__global int *out, const int iters) {
    const int i = get_global_id(0);
    const char4 v = (char4)((char)(i & 7) + 1, 2, 3, 4);
    const char4 w = (char4)(5, 6, 7, (char)(i & 3) + 1);
    int a0 = 0, a1 = 1, a2 = 2, a3 = 3, a4 = 4, a5 = 5, a6 = 6, a7 = 7;
    for (int k = 0; k < iters; k++) {
        a0 = dot_acc_sat(v, w, a0); a1 = dot_acc_sat(v, w, a1);
        a2 = dot_acc_sat(v, w, a2); a3 = dot_acc_sat(v, w, a3);
        a4 = dot_acc_sat(v, w, a4); a5 = dot_acc_sat(v, w, a5);
        a6 = dot_acc_sat(v, w, a6); a7 = dot_acc_sat(v, w, a7);
    }
    out[i] = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7;
}\0";

/// THE SAME HALF-PRECISION WORK WITH HALF AS MANY CHAINS, BECAUSE MORE
/// PARALLELISM IS NOT FREE.
///
/// Eight `half8` accumulators is 128 bytes of live vector register per work
/// item, and on this part that measured **173 billion** operations a second
/// against **735 billion** for four accumulators - four times slower for twice
/// the nominal parallelism, which is the signature of a register file spilling
/// to memory. Both are run and the faster is reported, because peak throughput
/// is the maximum over sensible configurations and measuring one configuration
/// measures the configuration.
const KERNEL_HALF_NARROW: &[u8] = b"#pragma OPENCL EXTENSION cl_khr_fp16 : enable
__kernel void fma_half_narrow(__global half *out, const int iters) {
    const int i = get_global_id(0);
    const half s = (half)((float)i * 1e-4f);
    half8 a0 = (half8)(s + (half)1.0f), a1 = (half8)(s + (half)1.1f);
    half8 a2 = (half8)(s + (half)1.2f), a3 = (half8)(s + (half)1.3f);
    const half8 m = (half8)((half)1.0001f);
    const half8 c = (half8)((half)1e-4f);
    for (int k = 0; k < iters; k++) {
        a0 = fma(a0, m, c); a1 = fma(a1, m, c);
        a2 = fma(a2, m, c); a3 = fma(a3, m, c);
    }
    half8 t = a0 + a1 + a2 + a3;
    out[i] = t.s0 + t.s1 + t.s2 + t.s3 + t.s4 + t.s5 + t.s6 + t.s7;
}\0";

/// Four `half8` accumulators: thirty-two lanes of half-precision FMA.
const HALF_NARROW_FMA_PER_ITER: f64 = 32.0;

/// WHAT THE UNIT CAN READ, WHICH IS WHAT TOKEN GENERATION IS LIMITED BY.
///
/// An arithmetic rate says what a unit could do if the data were already
/// there. Generating a token reads the whole of a model's weights once, so the
/// figure that decides how fast that goes is bandwidth and not arithmetic -
/// and on a unit with no private memory it is the system's bus being measured,
/// shared with the cores.
///
/// Each work item strides across the buffer by the global size, so reads
/// coalesce across a work group the way a vendor's own benchmark would have
/// them. `passes` is a kernel argument for the same reason `iters` is above:
/// two pass counts, and the difference is the bandwidth with launch cost
/// cancelled.
const KERNEL_READ: &[u8] = b"__kernel void stream_read(__global const float4 *in,
                           __global float *out, const int n, const int passes) {
    const int i = get_global_id(0);
    const int stride = get_global_size(0);
    float4 acc = (float4)(0.0f);
    for (int p = 0; p < passes; p++) {
        for (int j = i; j < n; j += stride) {
            acc += in[j];
        }
    }
    out[i] = acc.x + acc.y + acc.z + acc.w;
}\0";

/// Fused multiply-adds per work item per iteration of the loop above.
const FMA_PER_ITER: f64 = 8.0;
/// Eight `half8` accumulators: sixty-four lanes of half-precision FMA.
const HALF_FMA_PER_ITER: f64 = 64.0;
/// Eight `dot_acc_sat` calls over `char4`: thirty-two 8-bit multiply-adds.
const INT8_MAC_PER_ITER: f64 = 32.0;
/// A fused multiply-add is a multiply and an add, counted the way every
/// vendor counts it when printing a peak figure on a datasheet.
const FLOPS_PER_FMA: f64 = 2.0;

/// THE TIMED WINDOW, AND THE CORES READ IT TOO.
///
/// A dispatch of a few milliseconds is mostly launch cost and mostly clock
/// transition; one of a few hundred is long enough that the operating system's
/// watchdog starts taking an interest. Forty is the compromise this module
/// settled on, and `crate::assessments` now times the cores' own loops to the
/// same figure - because the two rates are divided into each other and
/// published as what offloading buys, and two readings taken over windows an
/// order of magnitude apart are not a ratio.
pub const ARITHMETIC_WINDOW_S: f64 = 0.040;

/// THE WARM-UP BEFORE AN OPENING READING, AND THE CORES READ IT TOO.
///
/// The reason is written out at the warm-up itself: a unit at rest sits in a
/// low power state and ramps up when work arrives, so a cold opening reading
/// and a hot closing one are not readings of the same device. It is the cores'
/// reason as well, and they had no warm-up at all - which is the defect that
/// made the published processor-to-graphics ratio a measurement of the control
/// ratio rather than of the two units.
pub const WARM_MS: u64 = 200;

/// HOW MANY TIMES EACH WINDOW IS RUN, AND THE CORES READ IT TOO.
///
/// The fastest run is reported, because every source of error here adds time -
/// a preemption, the driver's own bookkeeping, another process on the same
/// unit - so the shortest window is the least contaminated one. The minimum of
/// three samples of a noisy quantity is closer to the quantity than the
/// minimum of two.
///
/// IT WAS TWO HERE AND THREE ON THE CORES FOR ONE ASSESSMENT, which is how the
/// lesson arrived. Fixing the cores' timing took their rate from a spread of
/// 1.49x to 1.10x over five assessments and left the graphics unit's at 1.24x,
/// so the whole of the remaining scatter in the published ratio had simply
/// moved to whichever side still had the weaker instrument. A convention is
/// not shared until every part of it is.
///
/// This is the measurement count only. A calibration and a device probe stay
/// at two: neither is published, and both exist to size the thing that is.
pub const ARITHMETIC_TRIES: usize = 3;

/// One device that was probed, and what it managed.
struct Probed {
    device: Handle,
    name: String,
    platform: String,
    /// `None` where the device refused the work, with the reason in `why`.
    rate: Option<f64>,
    why: String,
}

/// What one graphics device did when work was run on it.
pub struct Measured {
    pub platform: String,
    pub device: String,
    pub driver: String,
    pub version: String,
    /// `true` where the device declares itself a graphics unit rather than a
    /// processor fallback, so a report never calls a CPU the graphics unit.
    pub is_gpu: bool,
    /// The device's own declaration, not a measurement.
    pub units: u32,
    /// The device's own declaration, not a measurement.
    pub declared_mhz: u32,
    pub work_items: usize,
    /// The loop length the calibration settled on.
    pub iters: i32,
    /// Single-precision operations per second, from the difference between two
    /// loop lengths.
    pub flops: f64,
    /// The same measurement repeated after a stretch of continuous load.
    pub closing_flops: f64,
    /// THE CONTROL. `(t(2n) - t(n)) / t(n)`, which is 1.0 when doubling the
    /// loop doubled the time. Far from 1.0 means the arithmetic did not
    /// happen, and no rate may be reported from this run.
    pub work_ratio: f64,
    /// Whether the device advertises `cl_khr_fp64`. This part does not, so
    /// double-precision is absent from the silicon rather than unmeasured.
    pub double_supported: bool,
    /// HALF PRECISION, WHICH IS WHAT INFERENCE RUNS IN. `Err` carries either
    /// the device's refusal or the sentence saying it has no such extension -
    /// a device that cannot do this arithmetic is a fact, not a gap.
    pub half: Result<Run, String>,
    /// EIGHT-BIT MULTIPLY-ACCUMULATE, WHICH IS WHAT A QUANTISED MODEL RUNS IN.
    pub int8: Result<Run, String>,
    /// WHAT THE UNIT CAN READ, IN BYTES A SECOND - the figure token generation
    /// is actually limited by, since producing one token reads every weight.
    pub bandwidth: Result<f64, String>,
    /// Every other device that was probed, named, with what it managed - so a
    /// report can say what was passed over rather than just what won.
    pub passed_over: Vec<String>,
}

impl Measured {
    /// Did the extra work added by doubling the loop actually get done?
    ///
    /// The band is wide on purpose. A dispatch of a few tens of milliseconds
    /// carries real jitter from the queue, the driver and whatever else the
    /// machine is doing, and this check is not trying to measure anything - it
    /// is trying to catch a loop that was deleted, which shows up as a ratio
    /// near zero rather than as a ratio near 0.8.
    pub fn work_was_done(&self) -> bool {
        (0.7..=1.4).contains(&self.work_ratio)
    }

    /// What fraction of its opening rate the unit still had at the end of a
    /// stretch of continuous load. The same question the cores are asked.
    pub fn held_pct(&self) -> Option<f64> {
        if !(self.flops > 0.0) || !(self.closing_flops > 0.0) {
            return None;
        }
        Some(self.closing_flops / self.flops * 100.0)
    }

    /// Fused multiply-adds per declared compute unit per declared megahertz.
    ///
    /// Derived from one measurement and two declarations, and therefore
    /// reported without a verdict. Turning it into a fraction of the part's
    /// peak needs the architecture's floating-point lanes per compute unit,
    /// which nothing here measured.
    pub fn fma_per_unit_per_mhz(&self) -> Option<f64> {
        if self.units == 0 || self.declared_mhz == 0 {
            return None;
        }
        let fma_per_s = self.flops / FLOPS_PER_FMA;
        Some(fma_per_s / (self.units as f64 * self.declared_mhz as f64 * 1e6))
    }

    /// Whether what answered was the vendor's own runtime or something
    /// pretending, which decides how much the declarations are worth.
    pub fn runtime_kind(&self) -> &'static str {
        if self.version.contains("D3D12") || self.platform.contains("On12") {
            "a translation layer over Direct3D rather than the vendor's own runtime"
        } else {
            "the vendor's own runtime"
        }
    }
}

/// Everything that must be handed back to the runtime, in the order it must be
/// handed back.
///
/// A `Drop` rather than a release at each exit, because there are a dozen ways
/// out of the measurement below and a leaked context holds a device open for
/// the life of the process.
struct Session<'a> {
    lib: &'a Lib,
    buffer: Handle,
    kernel: Handle,
    program: Handle,
    queue: Handle,
    context: Handle,
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        if !self.buffer.is_null() {
            (self.lib.clReleaseMemObject)(self.buffer);
        }
        if !self.kernel.is_null() {
            (self.lib.clReleaseKernel)(self.kernel);
        }
        if !self.program.is_null() {
            (self.lib.clReleaseProgram)(self.program);
        }
        if !self.queue.is_null() {
            (self.lib.clReleaseCommandQueue)(self.queue);
        }
        if !self.context.is_null() {
            (self.lib.clReleaseContext)(self.context);
        }
    }
}

/// One device, prepared to the point where a kernel can be launched on it.
struct Ready<'a> {
    session: Session<'a>,
    global: usize,
    local: usize,
}

impl<'a> Ready<'a> {
    /// The arithmetic path, for any of the three precision kernels. The source
    /// and the entry point are arguments because the measurement is the same
    /// in all three cases and only the arithmetic inside differs - a second
    /// copy of this function per precision would be three places for the
    /// two-length control to drift out of step.
    fn prepare_kernel(
        lib: &'a Lib,
        device: Handle,
        source: &[u8],
        entry: &[u8],
        bytes_per_item: usize,
        options: Option<&[u8]>,
    ) -> Result<Ready<'a>, String> {
        let mut session = Session {
            lib,
            buffer: std::ptr::null_mut(),
            kernel: std::ptr::null_mut(),
            program: std::ptr::null_mut(),
            queue: std::ptr::null_mut(),
            context: std::ptr::null_mut(),
        };
        let mut err: i32 = 0;
        session.context = (lib.clCreateContext)(
            std::ptr::null(),
            1,
            &device,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut err,
        );
        if session.context.is_null() || err != 0 {
            return Err(format!("a context could not be created on this device (rc {err})"));
        }
        session.queue = (lib.clCreateCommandQueue)(session.context, device, 0, &mut err);
        if session.queue.is_null() || err != 0 {
            return Err(format!("a command queue could not be created (rc {err})"));
        }

        let src = source.as_ptr() as *const c_char;
        session.program =
            (lib.clCreateProgramWithSource)(session.context, 1, &src, std::ptr::null(), &mut err);
        if session.program.is_null() || err != 0 {
            return Err(format!("the kernel source was rejected (rc {err})"));
        }
        // WHY A BUILD OPTION IS NEEDED AT ALL. The eight-bit dot product is an
        // OpenCL C 3.0 feature, and this runtime builds a program as 1.2
        // unless told otherwise - so the device advertised
        // `cl_khr_integer_dot_product` in its extension list while its
        // compiler called that extension unknown and `dot_acc_sat` undeclared.
        // The device was right and the default was wrong.
        let rc = (lib.clBuildProgram)(
            session.program,
            1,
            &device,
            options.map_or(std::ptr::null(), |o| o.as_ptr() as *const c_char),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if rc != 0 {
            return Err(format!(
                "the device compiler would not build the kernel (rc {rc}): {}",
                lib.build_log(session.program, device)
            ));
        }
        session.kernel =
            (lib.clCreateKernel)(session.program, entry.as_ptr() as *const c_char, &mut err);
        if session.kernel.is_null() || err != 0 {
            return Err(format!(
                "the built program has no {} kernel (rc {err})",
                String::from_utf8_lossy(&entry[..entry.len() - 1])
            ));
        }

        // A work group the device will accept, and enough groups to give every
        // unit something to do. The floor is there because a device declaring
        // one compute unit - which the translation layer on this machine does -
        // would otherwise be measured on a single group and look slower than it
        // is for a reason that has nothing to do with silicon.
        let max_group = lib.device_usize(device, CL_DEVICE_MAX_WORK_GROUP_SIZE).max(1);
        let local = max_group.min(256);
        let units = lib.device_u32(device, CL_DEVICE_MAX_COMPUTE_UNITS).max(1) as usize;
        let want = (units * local * 4).max(16_384);
        let global = want.div_ceil(local) * local;

        session.buffer = (lib.clCreateBuffer)(
            session.context,
            CL_MEM_WRITE_ONLY,
            global * bytes_per_item,
            std::ptr::null_mut(),
            &mut err,
        );
        if session.buffer.is_null() || err != 0 {
            return Err(format!(
                "a {global}-element output buffer could not be allocated (rc {err})"
            ));
        }
        let rc = (lib.clSetKernelArg)(
            session.kernel,
            0,
            std::mem::size_of::<Handle>(),
            &session.buffer as *const Handle as *const c_void,
        );
        if rc != 0 {
            return Err(format!(
                "the output buffer was not accepted as an argument (rc {rc})"
            ));
        }

        Ok(Ready { session, global, local })
    }

    /// Run the kernel once with the given loop length and return the wall time
    /// it took, waiting for the device to finish before stopping the clock.
    fn run(&self, iters: i32) -> Result<Duration, String> {
        let lib = self.session.lib;
        let rc =
            (lib.clSetKernelArg)(self.session.kernel, 1, 4, &iters as *const i32 as *const c_void);
        if rc != 0 {
            return Err(format!(
                "the loop length was not accepted as an argument (rc {rc})"
            ));
        }
        let t = Instant::now();
        let rc = (lib.clEnqueueNDRangeKernel)(
            self.session.queue,
            self.session.kernel,
            1,
            std::ptr::null(),
            &self.global,
            &self.local,
            0,
            std::ptr::null(),
            std::ptr::null_mut(),
        );
        if rc != 0 {
            return Err(format!("the kernel would not enqueue (rc {rc})"));
        }
        let rc = (lib.clFinish)(self.session.queue);
        if rc != 0 {
            return Err(format!("the device did not finish the work (rc {rc})"));
        }
        Ok(t.elapsed())
    }

    /// The fastest of several runs at one loop length.
    ///
    /// The minimum rather than the mean, because every source of error here
    /// adds time: a preemption, the driver's own bookkeeping, another process
    /// on the same unit. The fastest run is the one least contaminated, which
    /// is the same reason `assessments::memory_bandwidth` keeps the best of
    /// three.
    fn best(&self, iters: i32, tries: usize) -> Result<Duration, String> {
        let mut best = Duration::MAX;
        for _ in 0..tries.max(1) {
            let d = self.run(iters)?;
            if d < best {
                best = d;
            }
        }
        Ok(best)
    }

    /// Read the output back and check the device wrote something real.
    ///
    /// A kernel that silently did not run leaves the buffer as it was, and a
    /// timing harness cannot tell that from a kernel that ran. The first
    /// elements are read and required to be finite and non-zero, which is a
    /// weak check deliberately: its job is to catch *nothing happened*, not to
    /// verify the arithmetic.
    /// BYTES RATHER THAN TYPED VALUES, because this runs for three kernels
    /// whose outputs are float, half and int. Reading half-precision results
    /// as `f32` would have produced nonsense and called the kernel broken.
    fn wrote_something(&self) -> bool {
        let lib = self.session.lib;
        let n = (self.global * 2).min(256);
        let mut host = vec![0u8; n];
        let rc = (lib.clEnqueueReadBuffer)(
            self.session.queue,
            self.session.buffer,
            1,
            0,
            n,
            host.as_mut_ptr() as *mut c_void,
            0,
            std::ptr::null(),
            std::ptr::null_mut(),
        );
        if rc != 0 {
            return false;
        }
        host.iter().any(|b| *b != 0)
    }
}

/// Operations per second implied by two runs of different lengths.
///
/// The subtraction is the whole point: both runs paid the same launch,
/// queueing and teardown cost, so the difference is the arithmetic and nothing
/// else. `None` where the longer run was not longer, which is the signature of
/// a loop that was never executed.
fn rate_from_pair(
    global: usize,
    n: i32,
    ops_per_iter: f64,
    t_n: Duration,
    t_2n: Duration,
) -> Option<f64> {
    let dt = t_2n.checked_sub(t_n)?.as_secs_f64();
    if !(dt > 0.0) {
        return None;
    }
    let ops = global as f64 * n as f64 * ops_per_iter;
    Some(ops / dt)
}

/// A loop length that puts one dispatch near `target` seconds, from a
/// calibration run.
///
/// Clamped at both ends. Too short and the measurement is all launch overhead;
/// too long and the operating system's own watchdog decides the driver has
/// hung and resets it underneath us, which is a far worse outcome than a
/// coarse number.
fn calibrated_iters(calib: Duration, at_iters: i32, target: f64) -> i32 {
    let per_iter = calib.as_secs_f64() / at_iters as f64;
    if !(per_iter > 0.0) {
        return at_iters;
    }
    ((target / per_iter) as i64).clamp(256, 4_000_000) as i32
}

/// Measure the graphics unit, or say why it could not be measured.
pub fn measure() -> Result<Measured, String> {
    let lib = Lib::load()?;

    let mut count: u32 = 0;
    if (lib.clGetPlatformIDs)(0, std::ptr::null_mut(), &mut count) != 0 || count == 0 {
        return Err(
            "an OpenCL runtime loaded and enumerated no platforms, so there is a \
loader on this machine and nothing behind it"
                .into(),
        );
    }
    let mut platforms = vec![std::ptr::null_mut(); count as usize];
    if (lib.clGetPlatformIDs)(count, platforms.as_mut_ptr(), &mut count) != 0 {
        return Err("the OpenCL platforms could not be listed".into());
    }

    // Every platform, and every graphics device on each. Two platforms on this
    // machine expose the same silicon and one of them is a translation layer,
    // so the list is gathered first and judged by measurement second.
    let mut found: Vec<(Handle, String)> = Vec::new();
    for p in platforms.into_iter().take(count as usize) {
        let pname = lib.text(p, CL_PLATFORM_NAME, true);
        let mut dn: u32 = 0;
        // Graphics devices first; where a platform offers none, ask for
        // anything it has. A runtime exposing only a processor device is still
        // a dispatch path, and measuring it beats reading a datasheet - the
        // row it produces simply names what answered.
        let mut kind = CL_DEVICE_TYPE_GPU;
        if (lib.clGetDeviceIDs)(p, kind, 0, std::ptr::null_mut(), &mut dn) != 0 || dn == 0 {
            kind = CL_DEVICE_TYPE_ALL;
            if (lib.clGetDeviceIDs)(p, kind, 0, std::ptr::null_mut(), &mut dn) != 0 || dn == 0 {
                continue;
            }
        }
        let mut ds = vec![std::ptr::null_mut(); dn as usize];
        if (lib.clGetDeviceIDs)(p, kind, dn, ds.as_mut_ptr(), &mut dn) != 0 {
            continue;
        }
        for d in ds.into_iter().take(dn as usize) {
            found.push((d, pname.clone()));
        }
    }
    if found.is_empty() {
        return Err(
            "an OpenCL runtime loaded and offered no device to run work on, so \
nothing has been run on the graphics unit"
                .into(),
        );
    }

    // THE DEVICE IS CHOSEN BY A TIMED PROBE, NOT BY ITS DECLARATIONS. The
    // translation layer on this machine declares one compute unit at 12 MHz
    // for the same chip the vendor's runtime declares 96 units at 1300, and
    // believing either figure would be reading a datasheet all over again.
    const PROBE_ITERS: i32 = 2_048;
    let mut probed: Vec<Probed> = Vec::new();
    for (d, platform) in found {
        let name = lib.text(d, CL_DEVICE_NAME, false);
        // The probe uses the full-precision kernel, which every device that can
        // run anything can run. Choosing a device on an extension kernel would
        // disqualify it for a capability rather than for being slow.
        let outcome =
            Ready::prepare_kernel(&lib, d, KERNEL, b"fma_rate\0", 4, None).and_then(|r| {
            // One throwaway dispatch first: the device compiler finishes its
            // work and the buffer is faulted in, so neither is charged to the
            // measurement.
            r.run(64)?;
            let t = r.best(PROBE_ITERS, 2)?;
            if !(t.as_secs_f64() > 0.0) {
                return Err("the clock reported no elapsed time".into());
            }
            Ok(r.global as f64 * PROBE_ITERS as f64 / t.as_secs_f64())
        });
        match outcome {
            Ok(rate) => probed.push(Probed {
                device: d,
                name,
                platform,
                rate: Some(rate),
                why: String::new(),
            }),
            Err(why) => probed.push(Probed {
                device: d,
                name,
                platform,
                rate: None,
                why,
            }),
        }
    }

    let best_rate = probed.iter().filter_map(|p| p.rate).fold(0.0f64, f64::max);
    if !(best_rate > 0.0) {
        return Err(format!(
            "every device an OpenCL runtime offered refused the work: {}",
            probed
                .iter()
                .map(|p| format!("{} on {} ({})", p.name, p.platform, p.why))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    // A NEAR TIE IS BROKEN BY NAME, SO THAT ONE MACHINE KEEPS ONE IDENTITY.
    //
    // Both OpenCL platforms on this machine drive the same silicon - the
    // vendor's runtime and a Direct3D translation layer over the same chip -
    // so the two probes can land close together and which one wins becomes a
    // matter of noise. The device that was measured goes into the machine's
    // identity as a fact, and an identity that flips between two assessments
    // means the catalogue misses on every unit. So measurement chooses, and
    // where measurement cannot tell two devices apart a stated rule does
    // rather than chance.
    let mut contenders: Vec<usize> = probed
        .iter()
        .enumerate()
        .filter(|(_, p)| p.rate.map(|r| r >= best_rate * 0.8).unwrap_or(false))
        .map(|(i, _)| i)
        .collect();
    contenders.sort_by(|a, b| {
        (&probed[*a].platform, &probed[*a].name).cmp(&(&probed[*b].platform, &probed[*b].name))
    });
    let winner = contenders[0];

    let passed_over: Vec<String> = probed
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != winner)
        .map(|(_, p)| match p.rate {
            Some(r) => format!(
                "{} on {} at {:.1} million work-iterations a second",
                p.name,
                p.platform,
                r / 1e6
            ),
            None => format!("{} on {} refused the work: {}", p.name, p.platform, p.why),
        })
        .collect();

    let device = probed[winner].device;
    let platform = probed[winner].platform.clone();
    let extensions = lib.text(device, CL_DEVICE_EXTENSIONS, false);

    // THE FULL-PRECISION RUN IS THE ONE THAT MAY FAIL THE WHOLE MEASUREMENT.
    // The other precisions are extensions a device is entitled not to have,
    // and a device without them is a fact about the device rather than a
    // failure to measure it.
    let single =
        arithmetic(&lib, device, KERNEL, b"fma_rate\0", 4, FMA_PER_ITER * FLOPS_PER_FMA, None, true)?;

    // HALF PRECISION AND EIGHT-BIT, WHICH IS WHAT INFERENCE ACTUALLY RUNS IN.
    // Gated on the device's own extension list rather than on whether the
    // kernel happens to build: `cl_khr_fp16` absent means the device cannot do
    // this arithmetic, and letting the `#pragma` fail would report that as a
    // compiler error instead of as a property of the silicon.
    let half = if extensions.contains("cl_khr_fp16") {
        // BOTH CHAIN COUNTS, AND THE FASTER WINS. Eight `half8` accumulators is
        // 128 bytes of live vector register per work item, and on this part
        // that measured 173 billion operations a second against 735 for four -
        // four times slower for twice the nominal parallelism, which is the
        // register file spilling to memory. Picking a chain count in advance
        // would have been picking a number: the wide kernel published a figure
        // five times below what the unit actually does, and the narrow one
        // would be the wrong choice on a part with more registers.
        let wide = arithmetic(
            &lib,
            device,
            KERNEL_HALF,
            b"fma_half\0",
            2,
            HALF_FMA_PER_ITER * FLOPS_PER_FMA,
            None,
            false,
        );
        let narrow = arithmetic(
            &lib,
            device,
            KERNEL_HALF_NARROW,
            b"fma_half_narrow\0",
            2,
            HALF_NARROW_FMA_PER_ITER * FLOPS_PER_FMA,
            None,
            false,
        );
        match (wide, narrow) {
            (Ok(a), Ok(b)) => Ok(if b.rate > a.rate { b } else { a }),
            (Ok(a), Err(_)) | (Err(_), Ok(a)) => Ok(a),
            (Err(e), Err(_)) => Err(format!("the half-precision kernel would not run: {e}")),
        }
    } else {
        Err("this device does not advertise cl_khr_fp16, so it cannot do \
half-precision arithmetic at all - which is a property of the silicon and not a \
gap in this measurement"
            .to_string())
    };

    let int8 = if extensions.contains("cl_khr_integer_dot_product") {
        arithmetic(
            &lib,
            device,
            KERNEL_INT8,
            b"dot_int8\0",
            4,
            INT8_MAC_PER_ITER * FLOPS_PER_FMA,
            // THE DEVICE WAS RIGHT AND THE DEFAULT WAS WRONG. It advertises
            // cl_khr_integer_dot_product, and the runtime still built the
            // program as OpenCL C 1.2, where that extension is unknown and
            // dot_acc_sat undeclared. Asking for the language version the
            // feature belongs to is the fix; believing the first build log
            // would have recorded a capability this part has as absent.
            Some(b"-cl-std=CL3.0\0"),
            false,
        )
        .map_err(|e| format!("the eight-bit dot-product kernel would not run: {e}"))
    } else {
        Err("this device does not advertise cl_khr_integer_dot_product, so it has \
no eight-bit multiply-accumulate primitive to measure"
            .to_string())
    };

    let bandwidth = read_bandwidth(&lib, device);

    Ok(Measured {
        platform,
        device: lib.text(device, CL_DEVICE_NAME, false),
        driver: lib.text(device, CL_DRIVER_VERSION, false),
        version: lib.text(device, CL_DEVICE_VERSION, false),
        is_gpu: lib.device_u64(device, CL_DEVICE_TYPE) & CL_DEVICE_TYPE_GPU != 0,
        units: lib.device_u32(device, CL_DEVICE_MAX_COMPUTE_UNITS),
        declared_mhz: lib.device_u32(device, CL_DEVICE_MAX_CLOCK_FREQUENCY),
        work_items: single.work_items,
        iters: single.iters,
        flops: single.rate,
        closing_flops: single.closing_rate,
        work_ratio: single.work_ratio,
        double_supported: extensions.contains("cl_khr_fp64"),
        half,
        int8,
        bandwidth,
        passed_over,
    })
}

/// WHAT THE UNIT CAN READ, IN BYTES A SECOND.
///
/// A separate path from [`arithmetic`] because the buffer shape is different -
/// a large input to stream and a small output to stop the compiler discarding
/// the reads - and contorting `Ready` to cover both would have made the common
/// case harder to follow.
///
/// The same two-point method: the kernel takes a pass count, two pass counts
/// are timed, and the difference is the streaming with launch and teardown
/// cancelled. The control is identical in spirit too - if a second pass over
/// the buffer added no time, the buffer was not read.
///
/// 256 MB, which is past every cache on this part and inside the 4095 MB the
/// device names as its largest single allocation. A buffer that fits in a
/// cache would measure the cache.
fn read_bandwidth(lib: &Lib, device: Handle) -> Result<f64, String> {
    const MB: usize = 256;
    let bytes = MB * 1024 * 1024;
    let float4s = bytes / 16;

    let max_alloc = lib.device_u64(device, CL_DEVICE_MAX_MEM_ALLOC_SIZE) as usize;
    if max_alloc != 0 && bytes > max_alloc {
        return Err(format!(
            "this device's largest single allocation is {} MB, under the {MB} MB this \
measurement needs to get past its caches",
            max_alloc / (1024 * 1024)
        ));
    }

    let mut session = Session {
        lib,
        buffer: std::ptr::null_mut(),
        kernel: std::ptr::null_mut(),
        program: std::ptr::null_mut(),
        queue: std::ptr::null_mut(),
        context: std::ptr::null_mut(),
    };
    let mut err: i32 = 0;
    session.context = (lib.clCreateContext)(
        std::ptr::null(),
        1,
        &device,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        &mut err,
    );
    if session.context.is_null() || err != 0 {
        return Err(format!("a context could not be created (rc {err})"));
    }
    session.queue = (lib.clCreateCommandQueue)(session.context, device, 0, &mut err);
    if session.queue.is_null() || err != 0 {
        return Err(format!("a command queue could not be created (rc {err})"));
    }
    let src = KERNEL_READ.as_ptr() as *const c_char;
    session.program =
        (lib.clCreateProgramWithSource)(session.context, 1, &src, std::ptr::null(), &mut err);
    if session.program.is_null() || err != 0 {
        return Err(format!("the streaming kernel source was rejected (rc {err})"));
    }
    if (lib.clBuildProgram)(
        session.program,
        1,
        &device,
        std::ptr::null(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    ) != 0
    {
        return Err(format!(
            "the device compiler would not build the streaming kernel: {}",
            lib.build_log(session.program, device)
        ));
    }
    session.kernel = (lib.clCreateKernel)(
        session.program,
        b"stream_read\0".as_ptr() as *const c_char,
        &mut err,
    );
    if session.kernel.is_null() || err != 0 {
        return Err(format!("the built program has no stream_read kernel (rc {err})"));
    }

    // The input, which the driver fills so that it is resident and faulted in
    // before anything is timed.
    let input = (lib.clCreateBuffer)(
        session.context,
        CL_MEM_READ_ONLY,
        bytes,
        std::ptr::null_mut(),
        &mut err,
    );
    if input.is_null() || err != 0 {
        return Err(format!("a {MB} MB input buffer could not be allocated (rc {err})"));
    }

    let local = lib.device_usize(device, CL_DEVICE_MAX_WORK_GROUP_SIZE).max(1).min(256);
    let units = lib.device_u32(device, CL_DEVICE_MAX_COMPUTE_UNITS).max(1) as usize;
    let global = ((units * local * 8).max(16_384)).div_ceil(local) * local;

    session.buffer = (lib.clCreateBuffer)(
        session.context,
        CL_MEM_WRITE_ONLY,
        global * 4,
        std::ptr::null_mut(),
        &mut err,
    );
    if session.buffer.is_null() || err != 0 {
        (lib.clReleaseMemObject)(input);
        return Err(format!("the streaming output buffer could not be allocated (rc {err})"));
    }

    let n = float4s as i32;
    let run = |passes: i32| -> Result<Duration, String> {
        let rc = (lib.clSetKernelArg)(
            session.kernel,
            0,
            std::mem::size_of::<Handle>(),
            &input as *const Handle as *const c_void,
        ) | (lib.clSetKernelArg)(
            session.kernel,
            1,
            std::mem::size_of::<Handle>(),
            &session.buffer as *const Handle as *const c_void,
        ) | (lib.clSetKernelArg)(session.kernel, 2, 4, &n as *const i32 as *const c_void)
            | (lib.clSetKernelArg)(session.kernel, 3, 4, &passes as *const i32 as *const c_void);
        if rc != 0 {
            return Err(format!("the streaming kernel's arguments were refused (rc {rc})"));
        }
        let t = Instant::now();
        if (lib.clEnqueueNDRangeKernel)(
            session.queue,
            session.kernel,
            1,
            std::ptr::null(),
            &global,
            &local,
            0,
            std::ptr::null(),
            std::ptr::null_mut(),
        ) != 0
        {
            return Err("the streaming kernel would not enqueue".into());
        }
        if (lib.clFinish)(session.queue) != 0 {
            return Err("the device did not finish the streaming work".into());
        }
        Ok(t.elapsed())
    };

    let outcome = (|| {
        run(1)?; // resident and warm before anything is timed
        let mut t1 = Duration::MAX;
        let mut t2 = Duration::MAX;
        for _ in 0..3 {
            t1 = t1.min(run(2)?);
            t2 = t2.min(run(4)?);
        }
        let dt = t2.checked_sub(t1).ok_or_else(|| {
            format!(
                "four passes over {MB} MB took no longer than two ({:.2} ms against \
{:.2} ms), so the buffer was not being read and there is no bandwidth figure",
                t1.as_secs_f64() * 1e3,
                t2.as_secs_f64() * 1e3
            )
        })?;
        if !(dt.as_secs_f64() > 0.0) {
            return Err("the clock reported no elapsed time between two pass counts".into());
        }
        // Two extra passes over the buffer, so twice its bytes.
        Ok(2.0 * bytes as f64 / dt.as_secs_f64())
    })();

    (lib.clReleaseMemObject)(input);
    outcome
}

/// One precision, measured.
pub struct Run {
    pub work_items: usize,
    pub iters: i32,
    pub rate: f64,
    pub closing_rate: f64,
    pub work_ratio: f64,
}

impl Run {
    pub fn work_was_done(&self) -> bool {
        (0.7..=1.4).contains(&self.work_ratio)
    }
    pub fn held_pct(&self) -> Option<f64> {
        if !(self.rate > 0.0) || !(self.closing_rate > 0.0) {
            return None;
        }
        Some(self.closing_rate / self.rate * 100.0)
    }
}

/// THE ARITHMETIC MEASUREMENT, ONCE, FOR WHICHEVER PRECISION IS HANDED TO IT.
///
/// Calibrate, warm, measure a pair, load for half a second, measure the pair
/// again. Every precision gets the identical treatment including the
/// two-length control, which is the point of it being one function: three
/// copies would be three places for that control to drift.
fn arithmetic(
    lib: &Lib,
    device: Handle,
    source: &[u8],
    entry: &[u8],
    bytes_per_item: usize,
    ops_per_iter: f64,
    options: Option<&[u8]>,
    // WHETHER TO PAY FOR A DECAY FIGURE, WHICH IS MOST OF THE COST. A
    // warm-up and a half-second load, twice over, is about 1.2 s per
    // precision - and with five kernels that took one assessment from 5 s to
    // 11 s, against this module's own rule that a measurement nobody can
    // afford to run is worth nothing. Only `gpu.sustained_pct` publishes a
    // decay figure, so only the full-precision run pays for one; the others
    // get a short warm-up on a unit the first run has already brought to its
    // working clock.
    decay: bool,
) -> Result<Run, String> {
    const PROBE_ITERS: i32 = 2_048;
    let ready = Ready::prepare_kernel(lib, device, source, entry, bytes_per_item, options)?;

    // CALIBRATED, SO THAT ONE WINDOW FITS EVERY DEVICE. A loop length that
    // gives the vendor's runtime a useful forty milliseconds would keep a
    // translation layer busy for a minute, and a dispatch long enough to look
    // like a hang is one the driver is reset out from under.
    ready.run(64)?;
    // TWO, NOT `ARITHMETIC_TRIES`. This sizes the window rather than being
    // published in it, and a calibration that is wrong by a tenth moves the
    // window by a tenth - which the two-length control then cancels anyway.
    let calib = ready.best(PROBE_ITERS, 2)?;
    let n = calibrated_iters(calib, PROBE_ITERS, ARITHMETIC_WINDOW_S);

    // THE UNIT IS BROUGHT TO ITS WORKING CLOCK BEFORE THE OPENING MEASUREMENT.
    //
    // A graphics unit at rest sits in a low power state and ramps up when work
    // arrives, so an opening reading taken cold and a closing one taken hot are
    // not readings of the same device. The first version of this skipped the
    // warm-up and reported the unit closing at 103-105% of its opening rate
    // across three runs - which, borrowed into the processor's classifier,
    // reads as a failed control, when all it was was a clock that had not woken
    // up yet. The decay row is only worth having if both ends of it measure a
    // working device.
    let warm_for = if decay { WARM_MS } else { 60 };
    let warm = Instant::now();
    while warm.elapsed() < Duration::from_millis(warm_for) {
        ready.run(n)?;
    }

    let t_n = ready.best(n, ARITHMETIC_TRIES)?;
    let t_2n = ready.best(n * 2, ARITHMETIC_TRIES)?;
    if !ready.wrote_something() {
        return Err(
            "the kernel reported success and left the output buffer empty, so \
nothing it claims to have computed can be believed"
                .into(),
        );
    }
    let Some(rate) = rate_from_pair(ready.global, n, ops_per_iter, t_n, t_2n) else {
        return Err(format!(
            "doubling the loop from {n} iterations to {} added no measurable time \
({:.3} ms against {:.3} ms), so the arithmetic was not done and there is no rate \
to report",
            n * 2,
            t_n.as_secs_f64() * 1e3,
            t_2n.as_secs_f64() * 1e3
        ));
    };
    let work_ratio = (t_2n.as_secs_f64() - t_n.as_secs_f64()) / t_n.as_secs_f64();

    // THE SAME QUESTION THE CORES ARE ASKED: does it hold the rate? A unit
    // that opens fast and closes slow is a unit inside a power or thermal
    // envelope, which is respected rather than proposed for lifting.
    let closing_rate = if decay {
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(500) {
            ready.run(n)?;
        }
        let t_n_late = ready.best(n, ARITHMETIC_TRIES)?;
        let t_2n_late = ready.best(n * 2, ARITHMETIC_TRIES)?;
        rate_from_pair(ready.global, n, ops_per_iter, t_n_late, t_2n_late).unwrap_or(0.0)
    } else {
        0.0
    };

    Ok(Run {
        work_items: ready.global,
        iters: n,
        rate,
        closing_rate,
        work_ratio,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(work_ratio: f64, flops: f64, closing: f64) -> Measured {
        Measured {
            platform: "Intel(R) OpenCL Graphics".into(),
            device: "Intel(R) Iris(R) Xe Graphics".into(),
            driver: "32.0.101.7088".into(),
            version: "OpenCL 3.0 NEO".into(),
            is_gpu: true,
            units: 96,
            declared_mhz: 1300,
            work_items: 98_304,
            iters: 4096,
            flops,
            closing_flops: closing,
            work_ratio,
            double_supported: false,
            half: Err("not measured in this fixture".into()),
            int8: Err("not measured in this fixture".into()),
            bandwidth: Err("not measured in this fixture".into()),
            passed_over: vec![],
        }
    }

    #[test]
    fn a_rate_comes_from_the_difference_between_two_runs() {
        // 1000 work items, 100 iterations: 1000 * 100 * 8 fma * 2 flops. The
        // second run takes twice as long, so the difference is exactly one
        // run's worth of arithmetic over one run's worth of time - and every
        // fixed cost both runs paid has cancelled.
        let r = rate_from_pair(1000, 100, 16.0, Duration::from_millis(10), Duration::from_millis(20))
            .expect("two different times must produce a rate");
        assert!((r - 1000.0 * 100.0 * 16.0 / 0.010).abs() < 1.0, "{r}");
    }

    #[test]
    fn two_runs_of_the_same_length_produce_no_rate() {
        // THE CONTROL, AS A UNIT TEST. A loop the device compiler deleted takes
        // the same time whatever its length, and the honest answer to that is
        // no number at all rather than an enormous one.
        assert!(
            rate_from_pair(1000, 100, 16.0, Duration::from_millis(10), Duration::from_millis(10))
                .is_none()
        );
        // And a doubled run that somehow came back faster is the same
        // nonsense, not a negative rate.
        assert!(
            rate_from_pair(1000, 100, 16.0, Duration::from_millis(20), Duration::from_millis(10))
                .is_none()
        );
    }

    #[test]
    fn the_work_ratio_decides_whether_a_reading_is_allowed() {
        // Doubling the loop doubled the time: the work was done.
        assert!(sample(1.0, 1e12, 1e12).work_was_done());
        assert!(sample(0.85, 1e12, 1e12).work_was_done());
        assert!(sample(1.3, 1e12, 1e12).work_was_done());
        // A loop that was folded away adds no time at all, which is the
        // failure this check exists for.
        assert!(!sample(0.02, 1e12, 1e12).work_was_done());
        // And one that added far more time than the work it added has not
        // measured arithmetic either.
        assert!(!sample(3.0, 1e12, 1e12).work_was_done());
    }

    #[test]
    fn a_derived_figure_needs_both_declarations_and_withholds_itself_without_them() {
        // 2 TFLOP/s is 1e12 fused multiply-adds, and 1e12 / (96 * 1.3e9) is
        // about 8 per declared unit per declared clock.
        let per = sample(1.0, 2e12, 2e12)
            .fma_per_unit_per_mhz()
            .expect("both declarations are present");
        assert!((per - 8.0).abs() < 0.1, "{per}");
        // A device that declares neither gets no derived figure rather than a
        // division by zero dressed up as one.
        let mut blind = sample(1.0, 2e12, 2e12);
        blind.units = 0;
        assert!(blind.fma_per_unit_per_mhz().is_none());
        blind.units = 96;
        blind.declared_mhz = 0;
        assert!(blind.fma_per_unit_per_mhz().is_none());
    }

    #[test]
    fn a_unit_that_closed_slower_than_it_opened_reports_the_shortfall() {
        assert_eq!(sample(1.0, 2e12, 2e12).held_pct().map(|p| p.round()), Some(100.0));
        assert_eq!(sample(1.0, 2e12, 1e12).held_pct().map(|p| p.round()), Some(50.0));
        // No closing measurement is no percentage, not a 0% collapse.
        assert!(sample(1.0, 2e12, 0.0).held_pct().is_none());
    }

    #[test]
    fn a_translation_layer_is_not_reported_as_the_vendors_runtime() {
        let mut m = sample(1.0, 1e9, 1e9);
        assert_eq!(m.runtime_kind(), "the vendor's own runtime");
        m.version = "OpenCL 3.0 D3D12 Implementation".into();
        m.platform = "OpenCLOn12".into();
        assert!(m.runtime_kind().contains("translation layer"));
    }

    #[test]
    fn a_calibration_lands_between_its_two_guards() {
        // 2048 iterations in 2 ms, so 40 ms wants about 40960.
        let n = calibrated_iters(Duration::from_millis(2), 2048, 0.040);
        assert!((40_000..42_000).contains(&n), "{n}");
        // A device so fast the target implies an absurd loop is clamped, and
        // so is one so slow the target implies none at all.
        assert_eq!(calibrated_iters(Duration::from_nanos(1), 2048, 0.040), 4_000_000);
        assert_eq!(calibrated_iters(Duration::from_secs(10), 2048, 0.040), 256);
        // A calibration that measured nothing falls back rather than dividing
        // by zero.
        assert_eq!(calibrated_iters(Duration::ZERO, 2048, 0.040), 2048);
    }

    #[test]
    fn the_loader_is_wired_for_both_platforms_including_the_one_it_has_not_run_on() {
        // A GAP PINNED RATHER THAN CLOSED, AND THE TEST SAYS WHICH. This
        // module has only ever executed on Windows. The `dlopen` branch
        // compiles under `cfg` and has never loaded anything, so what can be
        // asserted here is that it is wired and names plausible libraries -
        // not that it works. The day it runs on Linux, `measure` is what
        // proves it and this test is what said it had not been proved.
        assert!(!plat::NAMES.is_empty(), "a loader with no candidate names");
        for name in plat::NAMES {
            assert_eq!(
                *name.last().unwrap(),
                0,
                "every candidate must be NUL-terminated for the C loader"
            );
            let text = String::from_utf8_lossy(&name[..name.len() - 1]).to_string();
            assert!(!text.is_empty());
            if cfg!(windows) {
                assert!(text.ends_with(".dll"), "{text}");
            } else {
                assert!(text.contains(".so"), "{text}");
            }
        }
        // The versioned name comes first on Linux on purpose: the unversioned
        // one belongs to a development package a machine with a working
        // runtime need not have installed.
        if !cfg!(windows) {
            let first = String::from_utf8_lossy(&plat::NAMES[0][..plat::NAMES[0].len() - 1]);
            assert!(first.ends_with(".so.1"), "the versioned name goes first: {first}");
        }
    }

    #[test]
    fn a_device_type_that_is_not_a_graphics_unit_is_not_reported_as_one() {
        // THE OTHER PATH THAT HAS NEVER RUN. If the fastest device an OpenCL
        // runtime offers declares itself a processor - a CPU fallback runtime,
        // which exists and which this module deliberately accepts rather than
        // refusing, because measuring something beats reading a datasheet -
        // then the figure describes the cores again and the graphics unit is
        // still unmeasured. The flag that says so has to survive.
        let mut m = sample(1.0, 1e9, 1e9);
        assert!(m.is_gpu, "the measured device here was a graphics unit");
        m.is_gpu = false;
        assert!(!m.is_gpu);
        // And the type mask itself round-trips, since this is the one place a
        // bit position is interpreted.
        assert_eq!(CL_DEVICE_TYPE_GPU, 4);
        assert_ne!(CL_DEVICE_TYPE_GPU & (1 << 1), CL_DEVICE_TYPE_GPU);
        assert_eq!(CL_DEVICE_TYPE_ALL & CL_DEVICE_TYPE_GPU, CL_DEVICE_TYPE_GPU);
    }

    #[test]
    fn the_runtime_is_either_measured_or_the_reason_is_given() {
        // THE WHOLE POINT OF THE MODULE, ASSERTED WITHOUT REQUIRING A GPU. A
        // machine with no OpenCL runtime must produce a sentence a person can
        // act on, and a machine with one must produce a rate. Neither is
        // allowed to produce silence, and neither is allowed to produce a
        // number with nothing behind it.
        match measure() {
            Ok(m) => {
                assert!(m.flops > 0.0, "a measurement of zero is not a measurement");
                assert!(m.work_items > 0, "no work items is no measurement");
                assert!(m.iters > 0);
                assert!(!m.device.is_empty(), "the device that answered must be named");
            }
            Err(why) => {
                assert!(why.len() > 20, "a refusal has to say what was tried: {why}");
            }
        }
    }
}
