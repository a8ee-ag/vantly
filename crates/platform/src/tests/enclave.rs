use super::{EnclaveError, classify};

fn system() -> String {
    "system text".into()
}

#[test]
fn local_authentication_cancel_and_lockout_are_recognised() {
    for code in [-1, -2, -4, -9] {
        assert_eq!(
            classify("com.apple.LocalAuthentication", code, system),
            EnclaveError::Cancelled
        );
    }
    assert_eq!(
        classify("com.apple.LocalAuthentication", -8, system),
        EnclaveError::Lockout
    );
}

#[test]
fn crypto_token_kit_cancel_is_recognised() {
    // CryptoKit reports a refused Secure Enclave key in this domain.
    for code in [-4, -5] {
        assert_eq!(
            classify("CryptoTokenKit", code, system),
            EnclaveError::Cancelled
        );
    }
}

#[test]
fn unknown_errors_keep_the_system_text() {
    assert_eq!(
        classify("CryptoTokenKit", -3, system),
        EnclaveError::System("system text".into())
    );
    assert_eq!(
        classify("NSOSStatusErrorDomain", -2, system),
        EnclaveError::System("system text".into())
    );
}
