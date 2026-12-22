//! How long ago a person last gave this machine input (spec 171 section
//! 3.2): the `HIDIdleTime` of the `IOHIDSystem` service on macOS, and no
//! reading on any other platform.
//!
//! The registry entry holds one number, the nanoseconds since the last
//! keyboard or pointer event. No event, key or pointer position is read, and
//! nothing here can receive one.

use statecraft_host::state::Reason;
use std::time::Duration;

/// The time since the last input, or `unsupported` where the platform gives
/// no reading and `unreadable` where the read failed.
#[cfg(target_os = "macos")]
pub fn idle() -> Result<Duration, Reason> {
    mac::idle().ok_or("unreadable")
}

/// No reading on this platform.
#[cfg(not(target_os = "macos"))]
pub fn idle() -> Result<Duration, Reason> {
    Err("unsupported")
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{c_char, c_void};
    use std::ptr;
    use std::time::Duration;

    /// Any Core Foundation object.
    type Object = *const c_void;

    /// `kCFStringEncodingUTF8`.
    const UTF8: u32 = 0x0800_0100;
    /// `kCFNumberSInt64Type`.
    const SINT64: isize = 4;
    /// `kIOMainPortDefault`, which is `MACH_PORT_NULL`.
    const MAIN_PORT: u32 = 0;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            allocator: Object,
            text: *const c_char,
            encoding: u32,
        ) -> Object;
        fn CFGetTypeID(object: Object) -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFNumberGetValue(number: Object, kind: isize, value: *mut c_void) -> u8;
        fn CFRelease(object: Object);
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const c_char) -> Object;
        fn IOServiceGetMatchingService(main_port: u32, matching: Object) -> u32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: Object,
            allocator: Object,
            options: u32,
        ) -> Object;
        fn IOObjectRelease(object: u32) -> i32;
    }

    /// A Core Foundation object this module created, released when dropped.
    struct Owned(Object);

    impl Owned {
        fn new(object: Object) -> Option<Owned> {
            (!object.is_null()).then_some(Owned(object))
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: not null, from a Create function, released once.
            unsafe { CFRelease(self.0) };
        }
    }

    /// A registry entry, released when dropped.
    struct Service(u32);

    impl Drop for Service {
        fn drop(&mut self) {
            // SAFETY: not zero, from a lookup that retained it, released once.
            unsafe { IOObjectRelease(self.0) };
        }
    }

    pub fn idle() -> Option<Duration> {
        // SAFETY: each string is NUL-terminated and outlives its call. The
        // lookup consumes `matching`; every other object is checked for null
        // and released by its owner. The number's type is checked before it
        // is read into an `i64`, which is what `SINT64` writes.
        unsafe {
            let matching = IOServiceMatching(c"IOHIDSystem".as_ptr());
            if matching.is_null() {
                return None;
            }
            let service = match IOServiceGetMatchingService(MAIN_PORT, matching) {
                0 => return None,
                found => Service(found),
            };
            let name = c"HIDIdleTime".as_ptr();
            let key = Owned::new(CFStringCreateWithCString(ptr::null(), name, UTF8))?;
            let value = Owned::new(IORegistryEntryCreateCFProperty(
                service.0,
                key.0,
                ptr::null(),
                0,
            ))?;
            if CFGetTypeID(value.0) != CFNumberGetTypeID() {
                return None;
            }
            let mut nanoseconds = 0i64;
            if CFNumberGetValue(value.0, SINT64, (&raw mut nanoseconds).cast()) == 0 {
                return None;
            }
            u64::try_from(nanoseconds).ok().map(Duration::from_nanos)
        }
    }
}
