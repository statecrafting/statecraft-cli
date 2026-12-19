//! The code signature, checked through the Security framework's static
//! code API: in this process, from the files on disk, without running
//! any of them and without the network.

use std::path::Path;

use crate::{Reason, Refusal};

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;
    use std::path::Path;
    use std::ptr;

    use core_foundation::base::{CFRelease, CFTypeRef, OSStatus, TCFType};
    use core_foundation::string::{CFString, CFStringRef};
    use core_foundation::url::{CFURL, CFURLRef};

    type SecStaticCodeRef = *const c_void;
    type SecRequirementRef = *const c_void;

    // SecCSFlags, from CSCommon.h and SecStaticCode.h.
    const CHECK_ALL_ARCHITECTURES: u32 = 1 << 0;
    const CHECK_NESTED_CODE: u32 = 1 << 3;
    const STRICT_VALIDATE: u32 = 1 << 4;
    const NO_NETWORK_ACCESS: u32 = 1 << 29;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecStaticCodeCreateWithPath(
            path: CFURLRef,
            flags: u32,
            static_code: *mut SecStaticCodeRef,
        ) -> OSStatus;
        fn SecRequirementCreateWithString(
            text: CFStringRef,
            flags: u32,
            requirement: *mut SecRequirementRef,
        ) -> OSStatus;
        fn SecStaticCodeCheckValidity(
            static_code: SecStaticCodeRef,
            flags: u32,
            requirement: SecRequirementRef,
        ) -> OSStatus;
    }

    /// Releases a Core Foundation object when dropped.
    struct Owned(CFTypeRef);

    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: the pointer came from a Create function and is
                // released exactly once.
                unsafe { CFRelease(self.0) };
            }
        }
    }

    /// Checks the code at `path` against `requirement`. `Err` carries
    /// the status of the call that failed.
    pub fn satisfies(path: &Path, requirement: &str, nested: bool) -> Result<(), i32> {
        let url = CFURL::from_path(path, path.is_dir()).ok_or(-1)?;
        let text = CFString::new(requirement);
        let mut code: SecStaticCodeRef = ptr::null();
        let mut parsed: SecRequirementRef = ptr::null();
        // SAFETY: both out-pointers are valid for the duration of the
        // calls, and what they receive is owned by the guards below.
        let status =
            unsafe { SecStaticCodeCreateWithPath(url.as_concrete_TypeRef(), 0, &mut code) };
        let _code = Owned(code);
        if status != 0 {
            return Err(status);
        }
        let status =
            unsafe { SecRequirementCreateWithString(text.as_concrete_TypeRef(), 0, &mut parsed) };
        let _parsed = Owned(parsed);
        if status != 0 {
            return Err(status);
        }
        let mut flags = CHECK_ALL_ARCHITECTURES | STRICT_VALIDATE | NO_NETWORK_ACCESS;
        if nested {
            flags |= CHECK_NESTED_CODE;
        }
        // SAFETY: `code` and `parsed` are live objects of the right kind.
        match unsafe { SecStaticCodeCheckValidity(code, flags, parsed) } {
            0 => Ok(()),
            status => Err(status),
        }
    }
}

#[cfg(target_os = "macos")]
fn satisfies(path: &Path, requirement: &str, nested: bool) -> Result<(), i32> {
    mac::satisfies(path, requirement, nested)
}

/// There is no code signature to check on another system: nothing
/// passes.
#[cfg(not(target_os = "macos"))]
fn satisfies(_path: &Path, _requirement: &str, _nested: bool) -> Result<(), i32> {
    Err(-1)
}

/// Checks the code at `path`: first who signed it, then under which
/// identifier, so that the refusal says which of the two was wrong.
pub fn check(path: &Path, authority: &str, identifier: &str, nested: bool) -> Result<(), Refusal> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    satisfies(path, authority, nested).map_err(|status| {
        Refusal::new(
            Reason::WrongTeam,
            format!("{name} is not validly signed by the expected team (status {status})"),
        )
    })?;
    let both = format!("({authority}) and identifier \"{identifier}\"");
    satisfies(path, &both, nested).map_err(|status| {
        Refusal::new(
            Reason::WrongIdentifier,
            format!("{name} is not signed as {identifier} (status {status})"),
        )
    })
}

/// Checks that the system holds a valid notarization for the bundle,
/// without asking the network. A stapled ticket is what makes that true
/// on a Mac that has never seen the bundle.
pub fn check_notarized(bundle: &Path) -> Result<(), Refusal> {
    satisfies(bundle, "notarized", false).map_err(|status| {
        Refusal::new(
            Reason::NotNotarized,
            format!("the bundle is not notarized (status {status})"),
        )
    })
}
