//! Listens to what the Mac plays through a Core Audio tap. macOS asks the user
//! once whether this is allowed, and needs 14.4 or later.

use super::{analyse, Levels, BANDS, FRAME, N};
use crate::sources::audio::{self, address, Id, GLOBAL, SYSTEM};
use crate::sources::{post, Event};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::NSString;
use skylight_mac::cf;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::Duration;

type Object = Retained<AnyObject>;

#[repr(C)]
struct Buffer {
    channels: u32,
    bytes: u32,
    data: *const f32,
}

#[repr(C)]
struct BufferList {
    count: u32,
    first: [Buffer; 1],
}

type IoProc = unsafe extern "C" fn(
    Id, *const c_void, *const BufferList, *const c_void, *mut c_void, *const c_void, *mut c_void,
) -> i32;

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioDeviceCreateIOProcID(device: Id, proc: IoProc, data: *mut c_void, out: *mut *mut c_void) -> i32;
    fn AudioDeviceDestroyIOProcID(device: Id, id: *mut c_void) -> i32;
    fn AudioDeviceStart(device: Id, id: *mut c_void) -> i32;
    fn AudioDeviceStop(device: Id, id: *mut c_void) -> i32;
    fn AudioHardwareCreateAggregateDevice(description: cf::CFDictionaryRef, out: *mut Id) -> i32;
    fn AudioHardwareDestroyAggregateDevice(device: Id) -> i32;
}

/// The newest samples, and how many have come in all.
struct Ring {
    samples: [f32; N],
    total: u64,
}

unsafe extern "C" fn listen(
    _: Id, _: *const c_void, input: *const BufferList, _: *const c_void, _: *mut c_void, _: *const c_void,
    data: *mut c_void,
) -> i32 {
    unsafe {
        let ring = &*(data as *const Mutex<Ring>);
        let Some(list) = input.as_ref().filter(|l| l.count > 0) else { return 0 };
        // The tap comes after what the output device itself records.
        let buffer = &*list.first.as_ptr().add(list.count as usize - 1);
        let channels = buffer.channels.max(1) as usize;
        let count = buffer.bytes as usize / size_of::<f32>() / channels;
        if buffer.data.is_null() || count == 0 {
            return 0;
        }
        // Never make the audio thread wait.
        let Ok(mut ring) = ring.try_lock() else { return 0 };
        let keep = count.min(N);
        ring.samples.copy_within(keep.., 0);
        for i in 0..keep {
            ring.samples[N - keep + i] = *buffer.data.add((count - keep + i) * channels);
        }
        ring.total += count as u64;
    }
    0
}

/// Destroys what was made, in the reverse order.
struct Tap {
    tap: Id,
    device: Id,
    proc: *mut c_void,
}

impl Drop for Tap {
    fn drop(&mut self) {
        unsafe {
            if !self.proc.is_null() {
                AudioDeviceStop(self.device, self.proc);
                AudioDeviceDestroyIOProcID(self.device, self.proc);
            }
            if self.device != 0 {
                AudioHardwareDestroyAggregateDevice(self.device);
            }
            if let Some(destroy) = symbol::<unsafe extern "C" fn(Id) -> i32>(c"AudioHardwareDestroyProcessTap") {
                destroy(self.tap);
            }
        }
    }
}

/// A function that older systems may lack.
fn symbol<F>(name: &std::ffi::CStr) -> Option<F> {
    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
    }
    // Search everything that is loaded.
    let found = unsafe { dlsym(-2isize as *mut c_void, name.as_ptr()) };
    (!found.is_null()).then(|| unsafe { std::mem::transmute_copy(&found) })
}

/// The processes that play for `app`, whose helpers share its identifier.
fn playing(app: &str) -> Vec<Id> {
    let all = audio::processes();
    all.iter().filter(|p| !app.is_empty() && p.bundle.starts_with(app)).map(|p| p.object).collect()
}

/// Starts to hear `app`, or everything the Mac plays.
fn open(app: &str, ring: &Mutex<Ring>) -> Option<(Tap, f32)> {
    let create = symbol::<unsafe extern "C" fn(*const AnyObject, *mut Id) -> i32>(c"AudioHardwareCreateProcessTap")?;
    let class = AnyClass::get(c"CATapDescription")?;
    let processes = playing(app);
    let numbers: Vec<Object> =
        processes.iter().map(|p| unsafe { msg_send![class!(NSNumber), numberWithUnsignedInt: *p] }).collect();
    let pointers: Vec<*const AnyObject> = numbers.iter().map(Retained::as_ptr).collect();
    unsafe {
        let list: Object = msg_send![class!(NSArray), arrayWithObjects: pointers.as_ptr(), count: pointers.len()];
        let made: Allocated<AnyObject> = msg_send![class, alloc];
        let description: Option<Object> = if processes.is_empty() {
            msg_send![made, initStereoGlobalTapButExcludeProcesses: &*list]
        } else {
            msg_send![made, initStereoMixdownOfProcesses: &*list]
        };
        let description = description?;
        let _: () = msg_send![&*description, setPrivate: Bool::YES];
        let uuid: Object = msg_send![&*description, UUID];
        let uuid: Retained<NSString> = msg_send![&*uuid, UUIDString];

        let mut tap = Tap { tap: 0, device: 0, proc: std::ptr::null_mut() };
        if create(Retained::as_ptr(&description), &mut tap.tap) != 0 {
            return None;
        }
        let output = audio::text(audio::default_output()?, address(b"uid ", GLOBAL))?;
        let (yes, no) = (cf::integer(1), cf::integer(0));
        let text = |s: &str| cf::string(s);
        let (uid_key, output_uid, uuid) = (text("uid"), text(&output), text(&uuid.to_string()));
        let drift = text("drift");
        let sub = cf::dictionary(&[(uid_key.0, output_uid.0)]);
        let tapped = cf::dictionary(&[(uid_key.0, uuid.0), (drift.0, yes.0)]);
        let (subs, taps) = (cf::array(&[sub.0]), cf::array(&[tapped.0]));
        // Each device needs a name of its own.
        let own = format!("com.coppsary.skylight.meter.{}.{}", std::process::id(), tap.tap);
        let pairs = [
            (text("name"), text("Skylight meter")),
            (text("uid"), text(&own)),
        ];
        let keys = [text("private"), text("stacked"), text("tapautostart"), text("master"), text("subdevices"), text("taps")];
        let values = [yes.0, no.0, yes.0, output_uid.0, subs.0, taps.0];
        let mut all: Vec<_> = pairs.iter().map(|(k, v)| (k.0, v.0)).collect();
        all.extend(keys.iter().zip(values).map(|(k, v)| (k.0, v)));
        let description = cf::dictionary(&all);
        if AudioHardwareCreateAggregateDevice(description.0, &mut tap.device) != 0 {
            return None;
        }
        let data = ring as *const Mutex<Ring> as *mut c_void;
        if AudioDeviceCreateIOProcID(tap.device, listen, data, &mut tap.proc) != 0
            || AudioDeviceStart(tap.device, tap.proc) != 0
        {
            return None;
        }
        let rate = audio::get::<f64>(tap.device, address(b"nsrt", GLOBAL)).unwrap_or(48_000.0);
        Some((tap, rate as f32))
    }
}

/// Returns when another app is wanted, or after a silence so a new output or
/// process is picked up.
fn capture(shared: &Levels, app: &str) -> Option<()> {
    let ring = Box::new(Mutex::new(Ring { samples: [0.0; N], total: 0 }));
    let output = audio::get::<u32>(SYSTEM, address(b"dOut", GLOBAL));
    // Declared after the ring, so it stops writing before the ring goes.
    let (_tap, rate) = open(app, &ring)?;
    let mut shown = [0f32; BANDS];
    let mut peak = 0f32;
    let (mut quiet, mut starved, mut had, mut age) = (0, 0, 0, 0);
    // Longer than on Windows, as making a tap costs more.
    while shared.wants(app) && quiet < 600 {
        std::thread::sleep(FRAME);
        age += 1;
        if age % 30 == 0 && audio::get::<u32>(SYSTEM, address(b"dOut", GLOBAL)) != output {
            break;
        }
        let (mut samples, total) = {
            let ring = ring.lock().unwrap();
            (ring.samples, ring.total)
        };
        starved = if total == had { starved + 1 } else { 0 };
        had = total;
        if starved >= 4 {
            samples = [0.0; N];
        }
        let bands = analyse(&samples, rate);
        let loudest = bands.iter().copied().fold(0.0, f32::max);
        quiet = if loudest < 1e-6 { quiet + 1 } else { 0 };
        // Follow the song's own loudness so quiet tracks still move.
        peak = (peak * 0.99).max(loudest).max(0.0003);
        for (now, new) in shown.iter_mut().zip(bands) {
            let new = (new / peak).sqrt().min(1.0);
            *now = if new > *now { new } else { *now * 0.78 + new * 0.22 };
        }
        post(Event::Levels(shown));
    }
    Some(())
}

impl Levels {
    pub fn start() -> Self {
        let me = Self::default();
        let shared = me.clone();
        std::thread::spawn(move || loop {
            let (app, wake) = &*shared.0;
            let app = wake.wait_while(app.lock().unwrap(), |app| app.is_none()).unwrap().clone();
            let app = app.unwrap_or_default();
            objc2::rc::autoreleasepool(|_| {
                if capture(&shared, &app).is_none() {
                    // No output device, not allowed, or an older system.
                    std::thread::sleep(Duration::from_secs(10));
                }
            });
        });
        me
    }
}
