//! The agent against its protocol, and against the real OpenSSH tools of
//! the system: `ssh-add -L` lists the keys, `ssh-keygen -Y sign` signs
//! through the agent and `ssh-keygen -Y check-novalidate` verifies.

use crate::{
    Agent, KeySigner, Keyring, MemorySecrets, SessionKey,
    agent::{Keys, answer},
    generate_key, parse_key,
};
use russh::keys::ssh_encoding::Encode;
use std::{path::Path, process::Command, sync::atomic::AtomicUsize};

const RSA: &str = include_str!("fixtures/rsa");

fn signer(material: crate::Material) -> KeySigner {
    let secrets = MemorySecrets::default();
    let session = SessionKey::generate();
    let keyring = Keyring::new(&secrets);
    keyring.store(&session, "k", material).unwrap();
    keyring.signer(&session, "k").unwrap()
}

fn ed25519() -> KeySigner {
    signer(generate_key("agent test"))
}

fn rsa() -> KeySigner {
    signer(parse_key(RSA, None).unwrap())
}

fn string(bytes: &[u8]) -> Vec<u8> {
    let mut out = (bytes.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(bytes);
    out
}

fn sign_request(signer: &KeySigner, data: &[u8], flags: u32) -> Vec<u8> {
    let blob = signer.public_key().key_data().encode_vec().unwrap();
    [
        vec![13],
        string(&blob),
        string(data),
        flags.to_be_bytes().to_vec(),
    ]
    .concat()
}

#[test]
fn only_listing_and_signing_are_answered() {
    let (key, rsa) = (ed25519(), rsa());
    let keys = Keys::new(vec![key.clone(), rsa.clone(), key.clone()]);
    let count = AtomicUsize::new(0);

    // Two keys, the duplicate listed once, each with the neutral comment.
    let listed = answer(&[11], &keys, &count);
    assert_eq!(listed[0], 12);
    assert_eq!(&listed[1..5], &2u32.to_be_bytes());
    assert!(listed.windows(6).any(|w| w == b"vantly"));

    let signed = answer(&sign_request(&key, b"data", 0), &keys, &count);
    assert_eq!(signed[0], 14);
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);

    // RSA without a SHA-2 flag would be SHA-1: refused.
    assert_eq!(answer(&sign_request(&rsa, b"data", 0), &keys, &count), [5]);
    assert_eq!(
        answer(&sign_request(&rsa, b"data", 4), &keys, &count)[0],
        14
    );

    // A key it does not hold, a cut request, trailing bytes, other requests.
    assert_eq!(
        answer(&sign_request(&ed25519(), b"x", 0), &keys, &count),
        [5]
    );
    let request = sign_request(&key, b"data", 0);
    assert_eq!(answer(&request[..request.len() - 2], &keys, &count), [5]);
    assert_eq!(
        answer(&[request.clone(), vec![0]].concat(), &keys, &count),
        [5]
    );
    for refused in [&[17u8][..], &[18], &[19], &[22], &[27], &[11, 0], &[]] {
        assert_eq!(answer(refused, &keys, &count), [5], "{refused:?}");
    }
}

fn tool(program: &str, socket: &Path, args: &[&str], dir: &Path) -> std::process::Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("SSH_AUTH_SOCK", socket)
        .output()
        .unwrap()
}

#[test]
fn openssh_lists_signs_and_verifies_through_the_agent() {
    let (key, rsa) = (ed25519(), rsa());
    let agent = Agent::start(vec![key.clone(), rsa.clone()]).unwrap();
    let dir = tempfile::tempdir().unwrap();

    let listed = tool("ssh-add", agent.socket(), &["-L"], dir.path());
    assert!(listed.status.success(), "{listed:?}");
    let listed = String::from_utf8(listed.stdout).unwrap();
    for signer in [&key, &rsa] {
        // Type and key; the agent lists every key with its own comment.
        let public = signer.public_key().to_openssh().unwrap();
        let bare: Vec<&str> = public.split_whitespace().take(2).collect();
        let line = format!("{} {} vantly", bare[0], bare[1]);
        assert!(listed.lines().any(|l| l == line), "{listed}");
    }

    std::fs::write(dir.path().join("message"), b"signed by vantly").unwrap();
    for (name, signer) in [("ed25519", &key), ("rsa", &rsa)] {
        let public = signer.public_key().to_openssh().unwrap();
        std::fs::write(dir.path().join(format!("{name}.pub")), &public).unwrap();
        // Given only the public half, ssh-keygen asks the agent to sign.
        let signed = tool(
            "ssh-keygen",
            agent.socket(),
            &[
                "-Y",
                "sign",
                "-f",
                &format!("{name}.pub"),
                "-n",
                "test",
                "message",
            ],
            dir.path(),
        );
        assert!(signed.status.success(), "{name}: {signed:?}");
        let check = Command::new("sh")
            .arg("-c")
            .arg("ssh-keygen -Y check-novalidate -n test -s message.sig < message")
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(check.status.success(), "{name}: {check:?}");
        std::fs::remove_file(dir.path().join("message.sig")).unwrap();
    }
    assert_eq!(agent.signatures(), 2);
}

#[test]
fn the_socket_is_private_and_gone_with_the_agent() {
    use std::os::unix::fs::PermissionsExt;
    let agent = Agent::start(vec![ed25519()]).unwrap();
    let socket = agent.socket().to_path_buf();
    let folder = socket.parent().unwrap().to_path_buf();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&socket), 0o600);

    // A connection that is being served signs nothing once the agent is
    // dropped: the first answer proves it is served, the second is refused.
    use std::io::{Read, Write};
    let mut open = std::os::unix::net::UnixStream::connect(&socket).unwrap();
    let ask = |open: &mut std::os::unix::net::UnixStream| {
        open.write_all(&[0, 0, 0, 1, 11]).unwrap();
        let mut length = [0u8; 4];
        open.read_exact(&mut length).unwrap();
        let mut reply = vec![0u8; u32::from_be_bytes(length) as usize];
        open.read_exact(&mut reply).unwrap();
        reply[0]
    };
    assert_eq!(ask(&mut open), 12);
    drop(agent);
    assert!(!socket.exists());
    assert!(!folder.exists());
    assert_eq!(ask(&mut open), 5);
}
