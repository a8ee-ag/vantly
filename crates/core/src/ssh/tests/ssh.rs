use crate::ssh::{HostCheck, check_host};

#[test]
fn host_keys_are_pinned() {
    let seen = "ssh-ed25519 SHA256:a";
    assert_eq!(check_host(None, seen), HostCheck::Unknown);
    assert_eq!(check_host(Some(seen), seen), HostCheck::Trusted);
    assert_eq!(
        check_host(Some("ssh-ed25519 SHA256:a"), "ssh-ed25519 SHA256:b"),
        HostCheck::Changed
    );
    // Pins saved before the algorithm was kept still match by fingerprint.
    assert_eq!(check_host(Some("SHA256:a"), seen), HostCheck::Trusted);
    assert_eq!(check_host(Some("SHA256:b"), seen), HostCheck::Changed);
    // A pinned algorithm must match as well; an empty pin trusts nothing.
    assert_eq!(
        check_host(Some("ecdsa-sha2-nistp256 SHA256:a"), seen),
        HostCheck::Changed
    );
    assert_eq!(check_host(Some(""), "SHA256:"), HostCheck::Changed);
}

/// SHA-1 `ssh-rsa` is never offered; the pinned algorithm goes first.
#[test]
fn host_key_algorithms_put_the_pin_first_and_skip_sha1() {
    use crate::ssh::host::host_key_algorithms;
    use russh::keys::{Algorithm, HashAlg};
    let sha1 = Algorithm::Rsa { hash: None };
    for pin in [
        None,
        Some("SHA256:legacy"),
        Some("ssh-rsa SHA256:x"),
        Some("ecdsa-sha2-nistp384 SHA256:x"),
        Some("bogus SHA256:x"),
    ] {
        let list = host_key_algorithms(pin);
        assert!(!list.contains(&sha1), "{pin:?}");
        assert_eq!(list.len(), 6, "{pin:?}");
    }
    assert_eq!(host_key_algorithms(None)[0], Algorithm::Ed25519);
    assert_eq!(
        host_key_algorithms(Some("ssh-rsa SHA256:x"))[..2],
        [
            Algorithm::Rsa {
                hash: Some(HashAlg::Sha512)
            },
            Algorithm::Rsa {
                hash: Some(HashAlg::Sha256)
            }
        ]
    );
    assert_eq!(
        host_key_algorithms(Some("ecdsa-sha2-nistp384 SHA256:x"))[0],
        Algorithm::Ecdsa {
            curve: russh::keys::EcdsaCurve::NistP384
        }
    );
}

/// RSA user keys sign with SHA-2 even when the server lists nothing.
#[test]
fn user_rsa_hash_is_never_sha1() {
    use crate::ssh::connection::user_rsa_hash;
    use russh::keys::HashAlg;
    assert_eq!(user_rsa_hash(None), HashAlg::Sha256);
    assert_eq!(user_rsa_hash(Some(None)), HashAlg::Sha256);
    assert_eq!(user_rsa_hash(Some(Some(HashAlg::Sha256))), HashAlg::Sha256);
    assert_eq!(user_rsa_hash(Some(Some(HashAlg::Sha512))), HashAlg::Sha512);
}

mod local_server {
    use crate::{
        metrics::{self, Monitor, Update},
        servers::Server,
        ssh::{self, SshError},
    };

    const PROC_OUTPUT: &str = include_str!("../../metrics/tests/proc_output.txt");
    const DOCKER_OUTPUT: &str = include_str!("../../docker/tests/ps_output.txt");
    use russh::{
        ChannelId,
        keys::{HashAlg, PrivateKey, PublicKey, ssh_key::private::Ed25519Keypair},
        server::{self, Auth, ChannelOpenHandle, Msg, PublicKeyOffer, Session, VerifiedPublicKey},
    };
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };

    /// Channels running the never-ending `hang` command that the client closed.
    static HUNG_CLOSED: AtomicUsize = AtomicUsize::new(0);
    /// `flood` in a test shell prints this many 1 KB chunks.
    const FLOOD_CHUNKS: usize = 2000;
    /// Channels the client accepted for a port it never asked to forward.
    static UNASKED_ACCEPTED: AtomicUsize = AtomicUsize::new(0);

    use vantly_secrets::{KeySigner, Keyring, MemorySecrets, SessionKey, generate_key, parse_key};

    /// Throwaway RSA key from the secrets fixtures.
    const RSA: &str = include_str!("../../../../secrets/src/tests/fixtures/rsa");

    /// The test server's own host key.
    fn host_key() -> PrivateKey {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).unwrap();
        PrivateKey::from(Ed25519Keypair::from_seed(&seed))
    }

    /// A client key the real way: generated, sealed into a store, signing via `vantly-secrets`.
    fn client_key() -> KeySigner {
        signer_for(generate_key("test"))
    }

    fn signer_for(material: vantly_secrets::Material) -> KeySigner {
        let secrets = MemorySecrets::default();
        let session = SessionKey::generate();
        let keyring = Keyring::new(&secrets);
        keyring.store(&session, "client", material).unwrap();
        keyring.signer(&session, "client").unwrap()
    }

    /// Accepts one client key and answers every exec with "ran:<command>".
    #[derive(Clone)]
    struct TestServer {
        allowed: PublicKey,
        /// Where a remote-forward round trip reports what came back.
        remote: Option<std::sync::mpsc::Sender<Vec<u8>>>,
        /// Only shell channels echo through `data`; forwarded ones use streams.
        shells: Arc<std::sync::Mutex<std::collections::HashSet<ChannelId>>>,
        /// Channels running `hang`: they never answer.
        hung: Arc<std::sync::Mutex<std::collections::HashSet<ChannelId>>>,
        /// Public key sign-in attempts, offered or signed, on this server.
        auth_calls: Arc<AtomicUsize>,
    }

    impl server::Handler for TestServer {
        type Error = russh::Error;

        async fn auth_publickey_offered(
            &mut self,
            _user: &str,
            _offer: PublicKeyOffer<'_>,
        ) -> Result<Auth, Self::Error> {
            self.auth_calls.fetch_add(1, Ordering::SeqCst);
            Ok(Auth::Accept)
        }

        async fn auth_publickey(
            &mut self,
            _user: &str,
            key: VerifiedPublicKey<'_>,
        ) -> Result<Auth, Self::Error> {
            self.auth_calls.fetch_add(1, Ordering::SeqCst);
            Ok(if key.public_key.key_data() == self.allowed.key_data() {
                Auth::Accept
            } else {
                Auth::reject()
            })
        }

        async fn channel_open_session(
            &mut self,
            _channel: russh::Channel<Msg>,
            reply: ChannelOpenHandle,
            _session: &mut Session,
        ) -> Result<(), Self::Error> {
            reply.accept().await;
            Ok(())
        }

        async fn exec_request(
            &mut self,
            channel: ChannelId,
            data: &[u8],
            session: &mut Session,
        ) -> Result<(), Self::Error> {
            session.channel_success(channel)?;
            let command = String::from_utf8_lossy(data);
            // `docker start` stands for an action slower than the client waits.
            if command == "hang" || command.starts_with("docker start ") {
                self.hung.lock().unwrap().insert(channel);
                return Ok(());
            }
            let (reply, status) = if command == metrics::COMMAND {
                (PROC_OUTPUT.to_owned(), 0)
            } else if command == crate::docker::list_command() {
                (DOCKER_OUTPUT.to_owned(), 0)
            } else if command == crate::listener::SOCKETS_COMMAND {
                // sshd without GatewayPorts: the forward landed on loopback.
                (
                    "LISTEN 0 128 127.0.0.1:9000 0.0.0.0:*\nLISTEN 0 128 [::1]:9000 [::]:*\n"
                        .to_owned(),
                    0,
                )
            } else if command.starts_with("docker stop") {
                (
                    "Error response from daemon: No such container\n".to_owned(),
                    1,
                )
            } else {
                (format!("ran:{command}"), 0)
            };
            session.data(channel, reply.into_bytes())?;
            session.exit_status_request(channel, status)?;
            session.eof(channel)?;
            session.close(channel)?;
            Ok(())
        }

        /// Shell: a banner and a prompt; then echoes input, reports resizes,
        /// and ends on "exit".
        async fn shell_request(
            &mut self,
            channel: ChannelId,
            session: &mut Session,
        ) -> Result<(), Self::Error> {
            session.channel_success(channel)?;
            self.shells.lock().unwrap().insert(channel);
            session.data(channel, "Welcome, баннер\r\n$ ".as_bytes().to_vec())?;
            Ok(())
        }

        async fn data(
            &mut self,
            channel: ChannelId,
            data: &[u8],
            session: &mut Session,
        ) -> Result<(), Self::Error> {
            if !self.shells.lock().unwrap().contains(&channel) {
                return Ok(());
            }
            if data == b"flood\r" {
                // Far more than the client may hold: 2 MB in 1 KB pieces.
                for _ in 0..FLOOD_CHUNKS {
                    session.data(channel, vec![b'x'; 1024])?;
                }
            } else if data == b"exit\r" {
                session.exit_status_request(channel, 0)?;
                session.eof(channel)?;
                session.close(channel)?;
            } else {
                let mut reply = b"echo:".to_vec();
                reply.extend_from_slice(data);
                session.data(channel, reply)?;
            }
            Ok(())
        }

        /// Direct channels say where they lead, then echo.
        async fn channel_open_direct_tcpip(
            &mut self,
            channel: russh::Channel<Msg>,
            host_to_connect: &str,
            port_to_connect: u32,
            _originator_address: &str,
            _originator_port: u32,
            reply: ChannelOpenHandle,
            _session: &mut Session,
        ) -> Result<(), Self::Error> {
            use tokio::io::AsyncWriteExt;
            reply.accept().await;
            let header = format!("{host_to_connect}:{port_to_connect}|");
            tokio::spawn(async move {
                let (mut reader, mut writer) = tokio::io::split(channel.into_stream());
                let _ = writer.write_all(header.as_bytes()).await;
                let _ = tokio::io::copy(&mut reader, &mut writer).await;
            });
            Ok(())
        }

        /// Opens one forwarded connection back, sends "hello", reports the answer.
        async fn tcpip_forward(
            &mut self,
            _address: &str,
            port: &mut u32,
            session: &mut Session,
        ) -> Result<bool, Self::Error> {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let handle = session.handle();
            let port = *port;
            let remote = self.remote.clone();
            // A server (or any user on it) opening a channel for a port the
            // client never asked for: the client must refuse it.
            let probe = handle.clone();
            tokio::spawn(async move {
                let unasked =
                    probe.channel_open_forwarded_tcpip("127.0.0.1", port + 1, "10.0.0.1", 4001);
                if let Ok(Ok(_)) = tokio::time::timeout(Duration::from_secs(2), unasked).await {
                    UNASKED_ACCEPTED.fetch_add(1, Ordering::SeqCst);
                }
            });
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let Ok(channel) = handle
                    .channel_open_forwarded_tcpip("127.0.0.1", port, "10.0.0.1", 4000)
                    .await
                else {
                    return;
                };
                let mut stream = channel.into_stream();
                let _ = stream.write_all(b"hello").await;
                let mut answer = vec![0u8; 5];
                if stream.read_exact(&mut answer).await.is_ok()
                    && let Some(remote) = remote
                {
                    let _ = remote.send(answer);
                }
            });
            Ok(true)
        }

        async fn channel_close(
            &mut self,
            channel: ChannelId,
            _session: &mut Session,
        ) -> Result<(), Self::Error> {
            if self.hung.lock().unwrap().remove(&channel) {
                HUNG_CLOSED.fetch_add(1, Ordering::SeqCst);
            }
            Ok(())
        }

        async fn window_change_request(
            &mut self,
            channel: ChannelId,
            cols: u32,
            rows: u32,
            _pix_width: u32,
            _pix_height: u32,
            session: &mut Session,
        ) -> Result<(), Self::Error> {
            session.data(channel, format!("size:{cols}x{rows}").into_bytes())?;
            Ok(())
        }
    }

    async fn start(host: PrivateKey, allowed: PublicKey) -> u16 {
        start_with(host, allowed, None).await
    }

    async fn start_with(
        host: PrivateKey,
        allowed: PublicKey,
        remote: Option<std::sync::mpsc::Sender<Vec<u8>>>,
    ) -> u16 {
        start_full(vec![host], allowed, remote, Arc::default()).await
    }

    /// A server with several host keys that counts sign-in attempts.
    async fn start_counting(hosts: Vec<PrivateKey>, allowed: PublicKey) -> (u16, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        (start_full(hosts, allowed, None, calls.clone()).await, calls)
    }

    async fn start_full(
        hosts: Vec<PrivateKey>,
        allowed: PublicKey,
        remote: Option<std::sync::mpsc::Sender<Vec<u8>>>,
        auth_calls: Arc<AtomicUsize>,
    ) -> u16 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let config = Arc::new(server::Config {
            keys: hosts,
            auth_rejection_time: Duration::ZERO,
            auth_rejection_time_initial: Some(Duration::ZERO),
            ..Default::default()
        });
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                let config = config.clone();
                let handler = TestServer {
                    allowed: allowed.clone(),
                    remote: remote.clone(),
                    shells: Arc::default(),
                    hung: Arc::default(),
                    auth_calls: auth_calls.clone(),
                };
                tokio::spawn(async move {
                    if let Ok(session) = server::run_stream(config, socket, handler).await {
                        let _ = session.await;
                    }
                });
            }
        });
        port
    }

    fn server(port: u16, host_key: Option<String>) -> Server {
        Server {
            id: "s".into(),
            name: "local".into(),
            host: "127.0.0.1".into(),
            port,
            user: "tester".into(),
            production: false,
            key_id: Some("k".into()),
            host_key,
            groups: Vec::new(),
        }
    }

    #[test]
    fn pinning_auth_and_commands_against_a_local_server() {
        ssh::block_on(async {
            let host = host_key();
            let host_fingerprint = host.public_key().fingerprint(HashAlg::Sha256).to_string();
            let pin = ssh::host_pin(host.public_key());
            let client = client_key();
            let port = start(host, client.public_key().clone()).await;

            // Unknown host: aborted before signing in, the pin is reported.
            assert_eq!(
                ssh::probe(&server(port, None), client.clone()).await.err(),
                Some(SshError::HostUnknown {
                    fingerprint: pin.clone()
                })
            );
            assert_eq!(pin, format!("ssh-ed25519 {host_fingerprint}"));

            // The reported pin, once saved, is trusted.
            assert!(
                ssh::probe(&server(port, Some(pin.clone())), client.clone())
                    .await
                    .is_ok()
            );

            // Pinned host and accepted key: commands run.
            let report = ssh::probe(
                &server(port, Some(host_fingerprint.clone())),
                client.clone(),
            )
            .await
            .unwrap();
            assert_eq!(report.system, "ran:uname -srm");
            assert_eq!(report.uptime, "ran:uptime");

            // A key the server does not know is rejected.
            assert_eq!(
                ssh::probe(&server(port, Some(host_fingerprint.clone())), client_key())
                    .await
                    .err(),
                Some(SshError::AuthRejected)
            );

            // A different pinned key means the host changed: blocked.
            assert_eq!(
                ssh::probe(&server(port, Some("SHA256:other".into())), client)
                    .await
                    .err(),
                Some(SshError::HostChanged {
                    expected: "SHA256:other".into(),
                    actual: pin
                })
            );
        });
    }

    /// An unknown or changed host never gets a sign-in attempt, let alone a
    /// signature: the server sees no public key request at all.
    #[test]
    fn no_sign_in_attempt_reaches_an_unconfirmed_host() {
        ssh::block_on(async {
            let host = host_key();
            let pin = ssh::host_pin(host.public_key());
            let client = client_key();
            let (port, calls) = start_counting(vec![host], client.public_key().clone()).await;

            let unknown = ssh::probe(&server(port, None), client.clone()).await;
            assert!(matches!(unknown, Err(SshError::HostUnknown { .. })));
            let changed = ssh::probe(
                &server(port, Some("ssh-ed25519 SHA256:other".into())),
                client.clone(),
            )
            .await;
            assert!(matches!(changed, Err(SshError::HostChanged { .. })));
            assert_eq!(calls.load(Ordering::SeqCst), 0);

            // The counter works: a pinned host does get the sign-in.
            ssh::probe(&server(port, Some(pin)), client).await.unwrap();
            assert!(calls.load(Ordering::SeqCst) > 0);
        });
    }

    /// A server with ed25519 and RSA host keys: whichever was pinned is the
    /// one asked for, RSA host keys and RSA user keys work over SHA-2 only.
    #[test]
    fn the_pinned_host_key_algorithm_is_asked_for_first() {
        ssh::block_on(async {
            let ed25519 = host_key();
            let rsa = PrivateKey::from_openssh(RSA).unwrap();
            let ed25519_pin = ssh::host_pin(ed25519.public_key());
            let rsa_pin = ssh::host_pin(rsa.public_key());
            assert!(rsa_pin.starts_with("ssh-rsa SHA256:"));
            let rsa_fingerprint = rsa.public_key().fingerprint(HashAlg::Sha256).to_string();
            // An RSA user key too: it must sign with SHA-2 (the signer refuses SHA-1).
            let client = signer_for(parse_key(RSA, None).unwrap());
            let (port, _) = start_counting(vec![ed25519, rsa], client.public_key().clone()).await;

            for pin in [&ed25519_pin, &rsa_pin] {
                let report = ssh::probe(&server(port, Some(pin.clone())), client.clone()).await;
                assert!(report.is_ok(), "{pin}: {:?}", report.err());
            }
            // Unpinned, the best algorithm is shown.
            assert_eq!(
                ssh::probe(&server(port, None), client.clone()).await.err(),
                Some(SshError::HostUnknown {
                    fingerprint: ed25519_pin.clone()
                })
            );
            // An old bare pin can't name its algorithm: the server shows
            // ed25519, so an RSA pin from before reads as changed (safe side).
            assert_eq!(
                ssh::probe(&server(port, Some(rsa_fingerprint.clone())), client)
                    .await
                    .err(),
                Some(SshError::HostChanged {
                    expected: rsa_fingerprint,
                    actual: ed25519_pin
                })
            );
        });
    }

    /// A command that never ends must not leave its channel open on the
    /// server: otherwise every retry holds one more of its session slots.
    #[test]
    fn a_timed_out_command_closes_its_channel() {
        ssh::block_on(async {
            let host = host_key();
            let pinned = host.public_key().fingerprint(HashAlg::Sha256).to_string();
            let client = client_key();
            let port = start(host, client.public_key().clone()).await;
            let connection = ssh::Connection::open(&server(port, Some(pinned)), client)
                .await
                .unwrap();

            let before = HUNG_CLOSED.load(Ordering::SeqCst);
            assert_eq!(
                connection
                    .run_within("hang", Duration::from_millis(200))
                    .await
                    .err(),
                Some(SshError::Timeout(0))
            );
            // The close reaches the server shortly after.
            for _ in 0..50 {
                if HUNG_CLOSED.load(Ordering::SeqCst) > before {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert_eq!(HUNG_CLOSED.load(Ordering::SeqCst), before + 1);

            // The connection itself is still fine.
            assert_eq!(connection.run("uptime").await.unwrap().text(), "ran:uptime");
            connection.close().await;
        });
    }

    #[test]
    fn closed_port_is_unreachable() {
        ssh::block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            drop(listener);
            let error = ssh::probe(&server(port, None), client_key()).await.err();
            assert!(
                matches!(error, Some(SshError::Unreachable(..))),
                "{error:?}"
            );
        });
    }

    /// The monitor runs on its own thread: connects, reports the system and
    /// streams parsed samples until it is dropped.
    #[test]
    fn monitor_streams_samples_until_dropped() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let host = host_key();
        let fingerprint = host.public_key().fingerprint(HashAlg::Sha256).to_string();
        let client = client_key();
        let port = runtime.block_on(start(host, client.public_key().clone()));

        let (sender, receiver) = std::sync::mpsc::channel();
        let watch = |pinned: Option<String>| {
            let sender = sender.clone();
            let client = client.clone();
            Monitor::start(
                server(port, pinned),
                Box::new(move || Ok(client.clone())),
                crate::metrics::DEFAULT_INTERVAL,
                Box::new(move |update| {
                    let _ = sender.send(update);
                }),
            )
        };
        let next = || receiver.recv_timeout(Duration::from_secs(10)).unwrap();

        let monitor = watch(Some(fingerprint.clone()));
        assert_eq!(next(), Update::Connecting);
        assert_eq!(
            next(),
            Update::Online {
                system: "ran:uname -srm".into()
            }
        );
        let Update::Sample(sample) = next() else {
            panic!("expected a sample");
        };
        assert_eq!(sample.cpus, 4);
        assert_eq!(sample.cpu_percent, None);
        // Docker rides on the same connection right after the first sample.
        assert_eq!(
            next(),
            Update::Docker(vec![crate::docker::Problem::Replicas {
                service: "webapp".into(),
                running: 2,
                desired: 4,
            }])
        );
        drop(monitor);

        // An unconfirmed host stops the monitor instead of retrying.
        let monitor = watch(None);
        assert_eq!(next(), Update::Connecting);
        assert_eq!(
            next(),
            Update::HostKey(SshError::HostUnknown {
                fingerprint: format!("ssh-ed25519 {fingerprint}")
            })
        );
        assert!(receiver.recv_timeout(Duration::from_millis(300)).is_err());
        drop(monitor);

        // A key the server rejects stops the monitor too: every retry would
        // be one more failed sign-in for fail2ban to count.
        let stranger = client_key();
        let sender_for_stranger = sender.clone();
        let monitor = Monitor::start(
            server(port, Some(fingerprint)),
            Box::new(move || Ok(stranger.clone())),
            crate::metrics::DEFAULT_INTERVAL,
            Box::new(move |update| {
                let _ = sender_for_stranger.send(update);
            }),
        );
        assert_eq!(next(), Update::Connecting);
        assert_eq!(
            next(),
            Update::Halted(vantly_i18n::Message::from(SshError::AuthRejected))
        );
        assert!(receiver.recv_timeout(Duration::from_millis(300)).is_err());
        drop(monitor);
    }

    /// Docker over the same pinned connection: the list is parsed, an action
    /// runs its exact command, and a failing command reports Docker's text.
    #[test]
    fn docker_list_and_actions_against_a_local_server() {
        use crate::docker::{self as remote, Action, DockerError, Request};
        ssh::block_on(async {
            let host = host_key();
            let pinned = host.public_key().fingerprint(HashAlg::Sha256).to_string();
            let client = client_key();
            let port = start(host, client.public_key().clone()).await;
            let target = server(port, Some(pinned));

            let snapshot = remote::fetch(&target, client.clone()).await.unwrap();
            assert_eq!(snapshot.groups.len(), 3);
            assert_eq!(snapshot.single.len(), 2);

            let container = snapshot.groups[2].containers[0].clone();
            let restart = Request::container(Action::Restart, &container);
            assert_eq!(
                remote::apply(&target, client.clone(), &restart).await,
                Ok(())
            );

            let stop = Request::container(Action::Stop, &container);
            assert_eq!(
                remote::apply(&target, client.clone(), &stop).await,
                Err(DockerError::Command(Some(
                    "Error response from daemon: No such container".into()
                )))
            );

            // Longer than we wait: "still running", not a failure.
            let start = Request::container(Action::Start, &container);
            assert_eq!(
                remote::apply_within(&target, client, &start, Duration::from_millis(300)).await,
                Err(DockerError::StillRunning(0))
            );
        });
    }

    /// A Mac port taken by someone else: the rule reports it, keeps trying,
    /// and runs as soon as the port is free, without the SSH link dropping.
    #[test]
    fn a_taken_local_port_is_bound_once_it_is_free() {
        use crate::forwarding::{Kind, Rule, RuleState, Tunnel};
        let host = host_key();
        let pinned = host.public_key().fingerprint(HashAlg::Sha256).to_string();
        let client = client_key();
        let allowed = client.public_key().clone();
        let (port_tx, port_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            ssh::block_on(async move {
                port_tx.send(start(host, allowed).await).unwrap();
                std::future::pending::<()>().await;
            })
        });
        let port = port_rx.recv().unwrap();

        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let local_port = taken.local_addr().unwrap().port();
        let rule = Rule {
            id: "local".into(),
            name: "local".into(),
            server_id: "s".into(),
            kind: Kind::Local {
                local_port,
                remote_host: "db.internal".into(),
                remote_port: 5432,
            },
            autostart: false,
        };
        let (states_tx, states_rx) = std::sync::mpsc::channel();
        let states_tx = std::sync::Mutex::new(states_tx);
        let _tunnel = Tunnel::start(
            server(port, Some(pinned)),
            Box::new(move || Ok(client.clone())),
            vec![rule],
            std::sync::Arc::new(move |_: &str, state| {
                let _ = states_tx.lock().unwrap().send(state);
            }),
        );
        let next = || states_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        loop {
            match next() {
                RuleState::Failed(_) => break,
                RuleState::Connecting => {}
                other => panic!("expected the port to be busy, got {other:?}"),
            }
        }
        drop(taken);
        loop {
            match next() {
                RuleState::Running => break,
                RuleState::Failed(_) => {}
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[test]
    fn shell_settles_echoes_resizes_and_ends() {
        use crate::terminal::{Event, Input, Shell};
        let host = host_key();
        let host_fingerprint = host.public_key().fingerprint(HashAlg::Sha256).to_string();
        let client = client_key();
        let allowed = client.public_key().clone();
        let (port_tx, port_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            ssh::block_on(async move {
                port_tx.send(start(host, allowed).await).unwrap();
                std::future::pending::<()>().await;
            })
        });
        let port = port_rx.recv().unwrap();
        let (shell, inbox) = Shell::start(
            server(port, Some(host_fingerprint)),
            Box::new(move || Ok(client.clone())),
            80,
            24,
        );
        let inbox = std::cell::RefCell::new(inbox);
        let next = || next_event(&mut inbox.borrow_mut());
        assert_eq!(next(), Event::Connected);
        let mut banner = String::new();
        loop {
            match next() {
                Event::Output(text) => banner.push_str(&text),
                Event::Clear => break,
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(banner, "Welcome, баннер\r\n$ ");
        shell.send(Input::Data(b"ls".to_vec()));
        assert_eq!(next(), Event::Output("echo:ls".into()));
        shell.send(Input::Resize {
            cols: 100,
            rows: 30,
        });
        assert_eq!(next(), Event::Output("size:100x30".into()));
        // A flood waits for the screen instead of piling up: while nobody
        // reads, the queue stays at its bound...
        shell.send(Input::Data(b"flood\r".to_vec()));
        std::thread::sleep(Duration::from_millis(500));
        let queued = inbox.borrow().len();
        assert!(queued <= 32, "{queued} events queued");
        // ...and once read, everything arrives, nothing lost.
        let mut received = 0;
        while received < FLOOD_CHUNKS * 1024 {
            match next() {
                Event::Output(text) => received += text.len(),
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(received, FLOOD_CHUNKS * 1024);
        shell.send(Input::Data(b"exit\r".to_vec()));
        assert_eq!(next(), Event::Ended(None));
    }

    /// The next shell event, waiting up to 5 s.
    fn next_event(inbox: &mut crate::terminal::Events) -> crate::terminal::Event {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(event) = inbox.try_recv() {
                return event;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no shell event in 5 s"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    #[test]
    fn local_socks_and_remote_forwards_carry_data() {
        use crate::forwarding::{Kind, Rule, RuleState, Tunnel};
        use std::io::{Read, Write};

        let host = host_key();
        let host_fingerprint = host.public_key().fingerprint(HashAlg::Sha256).to_string();
        let client = client_key();
        let allowed = client.public_key().clone();
        let (remote_tx, remote_rx) = std::sync::mpsc::channel();
        let (port_tx, port_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            ssh::block_on(async move {
                port_tx
                    .send(start_with(host, allowed, Some(remote_tx)).await)
                    .unwrap();
                std::future::pending::<()>().await;
            })
        });
        let port = port_rx.recv().unwrap();

        // What a remote forward reaches on the Mac: uppercases 5 bytes.
        let target = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let target_port = target.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut socket, _)) = target.accept() {
                let mut word = [0u8; 5];
                socket.read_exact(&mut word).unwrap();
                socket.write_all(&word.to_ascii_uppercase()).unwrap();
            }
        });

        let (local_port, socks_port) = (free_port(), free_port());
        let rule = |id: &str, kind| Rule {
            id: id.into(),
            name: id.into(),
            server_id: "s".into(),
            kind,
            autostart: false,
        };
        let rules = vec![
            rule(
                "local",
                Kind::Local {
                    local_port,
                    remote_host: "db.internal".into(),
                    remote_port: 5432,
                },
            ),
            rule(
                "socks",
                Kind::Socks {
                    local_port: socks_port,
                },
            ),
            rule(
                "remote",
                Kind::Remote {
                    remote_port: 9000,
                    local_host: "127.0.0.1".into(),
                    local_port: target_port,
                },
            ),
        ];
        let (states_tx, states_rx) = std::sync::mpsc::channel();
        let states_tx = std::sync::Mutex::new(states_tx);
        let _tunnel = Tunnel::start(
            server(port, Some(host_fingerprint)),
            Box::new(move || Ok(client.clone())),
            rules,
            std::sync::Arc::new(move |id: &str, state| {
                let _ = states_tx.lock().unwrap().send((id.to_owned(), state));
            }),
        );
        let mut running = std::collections::HashSet::new();
        while running.len() < 3 {
            let (id, state) = states_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            match state {
                RuleState::Running => {
                    running.insert(id);
                }
                RuleState::Connecting => {}
                RuleState::Failed(message) => panic!("{id}: {message:?}"),
            }
        }
        let read_some = |socket: &mut std::net::TcpStream, len: usize| {
            let mut buffer = vec![0u8; len];
            socket.read_exact(&mut buffer).unwrap();
            String::from_utf8(buffer).unwrap()
        };
        let timeout = Some(Duration::from_secs(5));

        // -L: the server is asked for db.internal:5432 and echoes.
        let mut socket = std::net::TcpStream::connect(("127.0.0.1", local_port)).unwrap();
        socket.set_read_timeout(timeout).unwrap();
        socket.write_all(b"ping").unwrap();
        assert_eq!(
            read_some(&mut socket, "db.internal:5432|ping".len()),
            "db.internal:5432|ping"
        );

        // -D: a SOCKS5 client names the target; the server resolves it.
        let mut socket = std::net::TcpStream::connect(("127.0.0.1", socks_port)).unwrap();
        socket.set_read_timeout(timeout).unwrap();
        socket.write_all(&[5, 1, 0]).unwrap();
        assert_eq!(read_some(&mut socket, 2).as_bytes(), [5, 0]);
        let mut request = vec![5, 1, 0, 3, 7];
        request.extend_from_slice(b"example");
        request.extend_from_slice(&80u16.to_be_bytes());
        socket.write_all(&request).unwrap();
        let mut reply = [0u8; 10];
        socket.read_exact(&mut reply).unwrap();
        assert_eq!(reply[1], 0);
        socket.write_all(b"hi").unwrap();
        assert_eq!(
            read_some(&mut socket, "example:80|hi".len()),
            "example:80|hi"
        );

        // -R: the server's connection reaches the Mac target and comes back.
        let answer = remote_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(answer, b"HELLO");
        // The channel for a port nobody asked for was refused, not accepted.
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(UNASKED_ACCEPTED.load(Ordering::SeqCst), 0);
    }

    /// The listener on a server: sshd hands the client over as a channel;
    /// both directions travel through SSH, and the loopback fallback of an
    /// `0.0.0.0` request is noticed.
    #[test]
    fn a_listener_on_the_server_talks_through_ssh() {
        use crate::listener::{
            Command, Direction, Event, Exposure, Listener, Options, Reach, Update,
        };

        let host = host_key();
        let host_fingerprint = host.public_key().fingerprint(HashAlg::Sha256).to_string();
        let client = client_key();
        let allowed = client.public_key().clone();
        let (remote_tx, remote_rx) = std::sync::mpsc::channel();
        let (port_tx, port_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            ssh::block_on(async move {
                port_tx
                    .send(start_with(host, allowed, Some(remote_tx)).await)
                    .unwrap();
                std::future::pending::<()>().await;
            })
        });
        let port = port_rx.recv().unwrap();

        let (listener, mut updates) = Listener::remote(
            server(port, Some(host_fingerprint)),
            Box::new(move || Ok(client.clone())),
            Options {
                reach: Reach::Everywhere,
                port: 9000,
                keep: false,
            },
        );
        let mut next = || {
            ssh::block_on(async {
                tokio::time::timeout(Duration::from_secs(5), updates.recv()).await
            })
            .expect("an update in time")
            .expect("the listener is still reporting")
        };
        assert_eq!(next(), Update::Listening("0.0.0.0:9000".parse().unwrap()));
        assert_eq!(next(), Update::Exposure(Exposure::LoopbackOnly));
        match next() {
            Update::Event(_, Event::Connected(peer)) => {
                assert_eq!((peer.host.as_str(), peer.port), ("10.0.0.1", 4000));
            }
            other => panic!("expected a client, got {other:?}"),
        }
        let event = |update: Update| match update {
            Update::Event(_, event) => event,
            other => panic!("expected an event, got {other:?}"),
        };
        assert_eq!(event(next()), Event::Data(Direction::In, b"hello".to_vec()));
        listener.send(Command::Send(b"WORLD".to_vec()));
        assert_eq!(
            remote_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            b"WORLD"
        );
        assert_eq!(
            event(next()),
            Event::Data(Direction::Out, b"WORLD".to_vec())
        );
        // The server side hung up after its answer; one client ends it.
        assert_eq!(event(next()), Event::Disconnected);
        assert_eq!(next(), Update::Stopped(None));
    }

    fn run_events(mut events: crate::ansible::RunEvents) -> Vec<crate::ansible::RunEvent> {
        use crate::ansible::RunEvent;
        let mut all = Vec::new();
        loop {
            let next = ssh::block_on(async {
                tokio::time::timeout(Duration::from_secs(90), events.recv()).await
            })
            .expect("the run reports in time")
            .expect("the run ends with Finished");
            let done = matches!(next, RunEvent::Finished(_));
            all.push(next);
            if done {
                return all;
            }
        }
    }

    /// The real `ansible-playbook` against the test server: the key reaches
    /// it only through Vantly's agent, the host key only from the pin, and
    /// a secret never shows. Needs ansible installed; passes without it.
    #[test]
    fn ansible_runs_through_the_agent_and_the_pinned_host_key() {
        use crate::ansible::{Event, Job, Run, RunEvent, Status, find_ansible};
        let Some(ansible) = find_ansible() else {
            eprintln!("ansible-playbook not installed: the run was not tried");
            return;
        };
        let host = host_key();
        let pin = ssh::host_pin(host.public_key());
        let client = client_key();
        let allowed = client.public_key().clone();
        let (port_tx, port_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            ssh::block_on(async move {
                port_tx.send(start(host, allowed).await).unwrap();
                std::future::pending::<()>().await;
            })
        });
        let port = port_rx.recv().unwrap();
        let secret = "s3cret-value-xyz";
        let (_run, events) = Run::start(Job {
            ansible,
            playbook: "# vantly: secret token A token\n- hosts: all\n  gather_facts: false\n  tasks:\n    - name: hello\n      raw: echo {{ token }}\n"
                .into(),
            targets: vec![(server(port, Some(pin)), client)],
            check: false,
            secrets: vec![("token".into(), zeroize::Zeroizing::new(secret.into()))],
        });
        let all = run_events(events);
        let log = format!("{all:?}");
        assert!(!log.contains(secret), "the secret leaked: {log}");
        assert!(
            matches!(&all[0], RunEvent::HostChecked { problem: None, alias, .. } if alias == "local")
        );
        assert!(all.contains(&RunEvent::Started));
        let hello = all
            .iter()
            .find_map(|e| match e {
                RunEvent::Ansible(Event::Result { task, results, .. }) if task == "hello" => {
                    Some(results[0].clone())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no result for the task: {log}"));
        assert_eq!(hello.host, "local");
        assert_eq!(hello.status, Status::Changed, "{log}");
        // The test server answers every command with "ran:<command>"; the
        // secret went into the command and comes back masked.
        assert!(hello.message.starts_with("ran:"), "{log}");
        assert!(hello.message.contains(crate::ansible::MASK), "{log}");
        assert_eq!(all.last(), Some(&RunEvent::Finished(Ok(0))), "{log}");
    }

    /// A server whose host key is not the pinned one stops the run before
    /// Ansible starts: nothing runs anywhere.
    #[test]
    fn a_wrong_pin_stops_the_run_before_ansible() {
        use crate::ansible::{Ansible, Job, Run, RunEvent};
        let host = host_key();
        let client = client_key();
        let allowed = client.public_key().clone();
        let (port_tx, port_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            ssh::block_on(async move {
                port_tx.send(start(host, allowed).await).unwrap();
                std::future::pending::<()>().await;
            })
        });
        let port = port_rx.recv().unwrap();
        let (_run, events) = Run::start(Job {
            ansible: Ansible::System("/nonexistent/ansible-playbook".into()),
            playbook: "- hosts: all\n  tasks: []\n".into(),
            targets: vec![(server(port, Some("SHA256:other".into())), client)],
            check: false,
            secrets: Vec::new(),
        });
        let all = run_events(events);
        assert!(
            matches!(
                &all[0],
                RunEvent::HostChecked {
                    problem: Some(_),
                    ..
                }
            ),
            "{all:?}"
        );
        assert!(!all.contains(&RunEvent::Started));
        assert_eq!(
            all.last(),
            Some(&RunEvent::Finished(Err(
                vantly_i18n::Text::AnsibleHostsFailed.into()
            )))
        );
    }
}
