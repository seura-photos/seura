//! Whether the computer has a network connection, asked of the system, so a
//! download that can't arrive isn't waited for as long as a slow one (LIB-9).
//! Nothing is sent (CLAUDE.md rule 6).

/// False only if the system says there's no connection at all.
///
/// On the Mac, a read of a cloud-only file waits for the connection to come
/// back, rather than failing (seen with Google Drive and Dropbox, #162). On
/// Windows the services answer for themselves: Google Drive's reads fail at
/// once, and Dropbox may still have the photo. So only the Mac is asked.
pub fn is_online() -> bool {
    platform::is_online()
}

#[cfg(target_os = "macos")]
mod platform {
    #![allow(unsafe_code, reason = "SCNetworkReachability is a C API")]

    use std::ffi::c_void;

    /// `kSCNetworkReachabilityFlagsReachable`.
    const REACHABLE: u32 = 1 << 1;
    /// `kSCNetworkReachabilityFlagsConnectionRequired`: reachable only once
    /// something, such as a VPN, is connected first.
    const CONNECTION_REQUIRED: u32 = 1 << 2;

    #[link(name = "SystemConfiguration", kind = "framework")]
    unsafe extern "C" {
        fn SCNetworkReachabilityCreateWithAddress(
            allocator: *const c_void,
            address: *const libc::sockaddr,
        ) -> *const c_void;
        fn SCNetworkReachabilityGetFlags(target: *const c_void, flags: *mut u32) -> u8;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: *const c_void);
    }

    pub fn is_online() -> bool {
        [libc::AF_INET, libc::AF_INET6]
            .into_iter()
            .any(|family| flags(family).is_none_or(reachable))
    }

    pub(super) fn reachable(flags: u32) -> bool {
        flags & REACHABLE != 0 && flags & CONNECTION_REQUIRED == 0
    }

    /// The flags for the "any" address, which stands for the default route.
    /// `None` if the system doesn't say.
    fn flags(family: i32) -> Option<u32> {
        // SAFETY: all-zero bytes are a valid `sockaddr_storage`.
        let mut address: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
        address.ss_family = family as libc::sa_family_t;
        address.ss_len = match family {
            libc::AF_INET => size_of::<libc::sockaddr_in>(),
            _ => size_of::<libc::sockaddr_in6>(),
        } as u8;
        // SAFETY: `address` is a socket address of the length it states, and
        // lives through the call, which copies it. The target it creates is
        // checked, used, and released once.
        unsafe {
            let target = SCNetworkReachabilityCreateWithAddress(
                std::ptr::null(),
                (&raw const address).cast(),
            );
            if target.is_null() {
                return None;
            }
            let mut flags = 0;
            let asked = SCNetworkReachabilityGetFlags(target, &mut flags) != 0;
            CFRelease(target);
            asked.then_some(flags)
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    pub fn is_online() -> bool {
        true
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::platform::reachable;

    #[test]
    fn asking_the_system_answers() {
        // Whether this computer is online isn't the test's to say.
        let _ = super::is_online();
    }

    #[test]
    fn a_connection_that_must_be_made_first_isn_t_one() {
        assert!(reachable(0b010));
        assert!(!reachable(0b110));
        assert!(!reachable(0));
    }
}
