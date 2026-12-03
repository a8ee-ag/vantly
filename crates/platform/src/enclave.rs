//! Secure Enclave sealing of the session key (Swift bridge in `enclave.swift`).
//! Opening shows the system prompt: Touch ID, or the macOS account password.
//! `confirm_user` shows the same prompt without opening anything, for
//! destructive actions that have no key to open.

use thiserror::Error;
use zeroize::Zeroizing;

/// Why the enclave refused. The app turns it into an interface message.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EnclaveError {
    #[error("unlock cancelled")]
    Cancelled,
    #[error("Touch ID is locked after failed attempts")]
    Lockout,
    #[error("Secure Enclave is only available on macOS")]
    MacOnly,
    /// Text from macOS itself; shown as is, never contains secrets.
    #[error("{0}")]
    System(String),
}

/// Seals and opens small secrets with a Secure Enclave key that requires the user.
pub struct Enclave;

impl Enclave {
    pub fn available() -> bool {
        imp::available()
    }

    /// `account` is bound into the sealed data, so a blob cannot be swapped between accounts.
    pub fn seal(data: &[u8], account: &str) -> Result<Vec<u8>, EnclaveError> {
        imp::seal(data, account)
    }

    /// Shows the system prompt with `reason` before releasing the data.
    pub fn open(
        data: &[u8],
        account: &str,
        reason: &str,
    ) -> Result<Zeroizing<Vec<u8>>, EnclaveError> {
        imp::open(data, account, reason)
    }
}

/// Asks for Touch ID or the macOS account password; `Ok` once the user is
/// confirmed. Blocks until the prompt closes: call it off the UI thread.
pub fn confirm_user(reason: &str) -> Result<(), EnclaveError> {
    imp::confirm_user(reason)
}

/// LocalAuthentication (`LAError`): userCancel, systemCancel, appCancel, and
/// authenticationFailed (the user gave up after failed attempts).
#[cfg(any(target_os = "macos", test))]
const LA_DOMAIN: &str = "com.apple.LocalAuthentication";
#[cfg(any(target_os = "macos", test))]
const LA_CANCELLED: [isize; 4] = [-2, -4, -9, -1];
#[cfg(any(target_os = "macos", test))]
const LA_LOCKOUT: isize = -8;
/// CryptoKit reports a Secure Enclave key refused by the user through
/// CryptoTokenKit (`TKError`): canceledByUser, authenticationFailed.
#[cfg(any(target_os = "macos", test))]
const TK_DOMAIN: &str = "CryptoTokenKit";
#[cfg(any(target_os = "macos", test))]
const TK_CANCELLED: [isize; 2] = [-4, -5];

/// Turns a system error into ours; anything unknown keeps its system text.
#[cfg(any(target_os = "macos", test))]
fn classify(domain: &str, code: isize, description: impl FnOnce() -> String) -> EnclaveError {
    match domain {
        LA_DOMAIN if LA_CANCELLED.contains(&code) => EnclaveError::Cancelled,
        LA_DOMAIN if code == LA_LOCKOUT => EnclaveError::Lockout,
        TK_DOMAIN if TK_CANCELLED.contains(&code) => EnclaveError::Cancelled,
        _ => EnclaveError::System(description()),
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{EnclaveError, classify};
    use block2::RcBlock;
    use core_foundation::{
        base::TCFType,
        data::{
            CFData, CFDataAppendBytes, CFDataCreateMutable, CFDataGetMutableBytePtr, CFDataRef,
            CFMutableDataRef,
        },
        error::{CFError, CFErrorRef},
    };
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAPolicy};
    use std::{ffi::c_void, ptr, sync::mpsc};
    use zeroize::{Zeroize, Zeroizing};

    unsafe extern "C" {
        fn vantly_enclave_available() -> bool;
        fn vantly_enclave_seal(
            input: CFDataRef,
            account: CFDataRef,
            error: *mut CFErrorRef,
        ) -> CFDataRef;
        fn vantly_enclave_open(
            input: CFDataRef,
            account: CFDataRef,
            context: *const c_void,
            error: *mut CFErrorRef,
        ) -> CFDataRef;
    }

    pub fn available() -> bool {
        unsafe { vantly_enclave_available() }
    }

    pub fn seal(data: &[u8], account: &str) -> Result<Vec<u8>, EnclaveError> {
        let data = SecretData::new(data);
        let account = CFData::from_buffer(account.as_bytes());
        let mut error = ptr::null_mut();
        let output = unsafe {
            vantly_enclave_seal(
                data.0.as_concrete_TypeRef(),
                account.as_concrete_TypeRef(),
                &mut error,
            )
        };
        // Swift returns exactly one retained result or error, never both.
        if output.is_null() {
            return Err(describe(unsafe { CFError::wrap_under_create_rule(error) }));
        }
        Ok(unsafe { CFData::wrap_under_create_rule(output) }.to_vec())
    }

    pub fn open(
        data: &[u8],
        account: &str,
        reason: &str,
    ) -> Result<Zeroizing<Vec<u8>>, EnclaveError> {
        let data = CFData::from_buffer(data);
        let account = CFData::from_buffer(account.as_bytes());
        let context = unsafe { LAContext::new() };
        unsafe { context.setLocalizedReason(&NSString::from_str(reason)) };
        let mut error = ptr::null_mut();
        let output = unsafe {
            vantly_enclave_open(
                data.as_concrete_TypeRef(),
                account.as_concrete_TypeRef(),
                (&*context as *const LAContext).cast(),
                &mut error,
            )
        };
        if output.is_null() {
            return Err(describe(unsafe { CFError::wrap_under_create_rule(error) }));
        }
        let output = SecretData(unsafe { CFData::wrap_under_create_rule(output) });
        Ok(Zeroizing::new(output.0.to_vec()))
    }

    pub fn confirm_user(reason: &str) -> Result<(), EnclaveError> {
        let context = unsafe { LAContext::new() };
        let (sender, receiver) = mpsc::channel();
        // Called once, on a queue of LocalAuthentication's own.
        let reply = RcBlock::new(move |confirmed: Bool, error: *mut NSError| {
            let outcome = if confirmed.as_bool() {
                Ok(())
            } else {
                // SAFETY: on failure the reply carries a valid NSError or null.
                Err(match unsafe { error.as_ref() } {
                    Some(error) => classify(&error.domain().to_string(), error.code(), || {
                        error.localizedDescription().to_string()
                    }),
                    None => EnclaveError::Cancelled,
                })
            };
            let _ = sender.send(outcome);
        });
        unsafe {
            context.evaluatePolicy_localizedReason_reply(
                LAPolicy::DeviceOwnerAuthentication,
                &NSString::from_str(reason),
                &reply,
            )
        };
        // No reply at all (the block was dropped) counts as not confirmed.
        receiver.recv().unwrap_or(Err(EnclaveError::Cancelled))
    }

    fn describe(error: CFError) -> EnclaveError {
        classify(&error.domain().to_string(), error.code(), || {
            error.description().to_string()
        })
    }

    struct SecretData(CFData);

    impl SecretData {
        fn new(bytes: &[u8]) -> Self {
            unsafe {
                let data = CFDataCreateMutable(ptr::null(), bytes.len() as isize);
                CFDataAppendBytes(data, bytes.as_ptr(), bytes.len() as isize);
                Self(CFData::wrap_under_create_rule(data))
            }
        }
    }

    impl Drop for SecretData {
        fn drop(&mut self) {
            if !self.0.is_empty() {
                unsafe {
                    std::slice::from_raw_parts_mut(
                        CFDataGetMutableBytePtr(self.0.as_concrete_TypeRef() as CFMutableDataRef),
                        self.0.len() as usize,
                    )
                }
                .zeroize();
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::EnclaveError;
    use zeroize::Zeroizing;

    pub fn available() -> bool {
        false
    }

    pub fn seal(_data: &[u8], _account: &str) -> Result<Vec<u8>, EnclaveError> {
        Err(EnclaveError::MacOnly)
    }

    pub fn open(
        _data: &[u8],
        _account: &str,
        _reason: &str,
    ) -> Result<Zeroizing<Vec<u8>>, EnclaveError> {
        Err(EnclaveError::MacOnly)
    }

    pub fn confirm_user(_reason: &str) -> Result<(), EnclaveError> {
        Err(EnclaveError::MacOnly)
    }
}

#[cfg(test)]
#[path = "tests/enclave.rs"]
mod tests;
