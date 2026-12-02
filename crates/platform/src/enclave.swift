// Seals the Vantly session key with a Secure Enclave key. Keychain receives
// only the encrypted envelope; opening it needs Touch ID or the macOS password
// (.userPresence), enforced by the enclave itself, not by a UI check.
import CryptoKit
import Foundation
import LocalAuthentication
import Security

private let domain = Data("vantly.session.v1".utf8)

private struct Envelope: Codable {
    let version: Int
    let enclaveKey: Data
    let ephemeralPublicKey: Data
    let ciphertext: Data
}

private enum StorageError: LocalizedError {
    case invalidEnvelope
    case unavailable

    var errorDescription: String? {
        switch self {
        case .invalidEnvelope: return "Повреждён сохранённый ключ сессии"
        case .unavailable: return "Secure Enclave недоступен на этом Mac"
        }
    }
}

// What happens to copies of the session key here (it passes through `open`
// as plaintext and `seal` as input):
// - The input is read in place from the CFData Rust owns and wipes
//   (`bytes(of:)`); no Swift `Data` copy is made of it.
// - The result is copied byte by byte into a CFMutableData that Rust wipes,
//   and the Swift `Data` is wiped right after. `data as CFData` is avoided: it
//   can bridge through an NSData copy that nothing can wipe.
// - Not wipeable from here: buffers inside CryptoKit (AES-GCM's plaintext
//   output before it is returned, the shared secret and the derived key) are
//   CryptoKit's own; the derived `SymmetricKey` zeroes its storage on release.
private func result(
    _ errorOut: UnsafeMutablePointer<Unmanaged<CFError>?>,
    _ operation: () throws -> Data
) -> Unmanaged<CFMutableData>? {
    do {
        var data = try operation()
        defer { data.resetBytes(in: 0..<data.count) }
        let owned = CFDataCreateMutable(nil, data.count)!
        data.withUnsafeBytes { raw in
            if let base = raw.bindMemory(to: UInt8.self).baseAddress {
                CFDataAppendBytes(owned, base, raw.count)
            }
        }
        return Unmanaged.passRetained(owned)
    } catch {
        let error = reportable(error)
        errorOut.pointee = Unmanaged.passRetained(CFErrorCreate(
            nil, error.domain as CFString, error.code, error.userInfo as CFDictionary
        )!)
        return nil
    }
}

// CryptoKit may wrap the LocalAuthentication reason (cancel, lockout) in a
// CryptoTokenKit error; the innermost LocalAuthentication error is the one
// Rust can tell apart, so it wins when present.
private func reportable(_ error: Error) -> NSError {
    var current: NSError? = error as NSError
    while let candidate = current {
        if candidate.domain == LAErrorDomain { return candidate }
        current = candidate.userInfo[NSUnderlyingErrorKey] as? NSError
    }
    return error as NSError
}

// The bytes of a CFData, without copying them into a Swift `Data`.
private func bytes(of data: CFData) -> UnsafeRawBufferPointer {
    UnsafeRawBufferPointer(start: CFDataGetBytePtr(data), count: CFDataGetLength(data))
}

@_cdecl("vantly_enclave_available")
func enclaveAvailable() -> Bool {
    SecureEnclave.isAvailable
}

@_cdecl("vantly_enclave_seal")
func seal(
    _ input: CFData,
    _ account: CFData,
    _ errorOut: UnsafeMutablePointer<Unmanaged<CFError>?>
) -> Unmanaged<CFMutableData>? {
    result(errorOut) {
        guard SecureEnclave.isAvailable else { throw StorageError.unavailable }
        var error: Unmanaged<CFError>?
        // userPresence: Touch ID, or the account password when it fails or
        // fingers change. Keys are never lost to a fingerprint re-enrolment.
        guard let access = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
            [.privateKeyUsage, .userPresence], &error
        ) else {
            throw error!.takeRetainedValue()
        }
        let enclave = try SecureEnclave.P256.KeyAgreement.PrivateKey(accessControl: access)
        let ephemeral = P256.KeyAgreement.PrivateKey()
        // Sealing uses only the enclave PUBLIC key; no prompt is needed here.
        let secret = try ephemeral.sharedSecretFromKeyAgreement(with: enclave.publicKey)
        let key = secret.hkdfDerivedSymmetricKey(
            using: SHA256.self, salt: domain, sharedInfo: account as Data, outputByteCount: 32
        )
        // Sealed straight from Rust's buffer (see `result`).
        let box = try AES.GCM.seal(bytes(of: input), using: key, authenticating: account as Data)
        guard let ciphertext = box.combined else { throw StorageError.invalidEnvelope }
        return try JSONEncoder().encode(Envelope(
            version: 1, enclaveKey: enclave.dataRepresentation,
            ephemeralPublicKey: ephemeral.publicKey.x963Representation, ciphertext: ciphertext
        ))
    }
}

@_cdecl("vantly_enclave_open")
func open(
    _ input: CFData,
    _ account: CFData,
    _ contextPointer: UnsafeRawPointer,
    _ errorOut: UnsafeMutablePointer<Unmanaged<CFError>?>
) -> Unmanaged<CFMutableData>? {
    result(errorOut) {
        guard CFDataGetLength(input) <= 65536 else { throw StorageError.invalidEnvelope }
        let envelope = try JSONDecoder().decode(Envelope.self, from: input as Data)
        guard envelope.version == 1 else { throw StorageError.invalidEnvelope }
        let context = Unmanaged<LAContext>.fromOpaque(contextPointer).takeUnretainedValue()
        defer { context.invalidate() }
        let enclave = try SecureEnclave.P256.KeyAgreement.PrivateKey(
            dataRepresentation: envelope.enclaveKey, authenticationContext: context
        )
        let ephemeral = try P256.KeyAgreement.PublicKey(x963Representation: envelope.ephemeralPublicKey)
        // The enclave asks for Touch ID / password here. A copied envelope opens
        // only on this Mac's Secure Enclave, and only after the user confirms;
        // the enclave key is bound to the device, not to this app, so another
        // app of the same user on this Mac could ask too (the prompt names it).
        let secret = try enclave.sharedSecretFromKeyAgreement(with: ephemeral)
        let key = secret.hkdfDerivedSymmetricKey(
            using: SHA256.self, salt: domain, sharedInfo: account as Data, outputByteCount: 32
        )
        return try AES.GCM.open(
            AES.GCM.SealedBox(combined: envelope.ciphertext),
            using: key, authenticating: account as Data
        )
    }
}
