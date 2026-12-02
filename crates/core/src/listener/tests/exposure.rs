use super::{Exposure, exposure};

#[test]
fn loopback_only_sockets_are_told_apart_from_open_ones() {
    // `ss -ltnH` on a server whose sshd ignored the 0.0.0.0 request.
    let loopback = "\
LISTEN 0      128        127.0.0.1:9000       0.0.0.0:*
LISTEN 0      128            [::1]:9000          [::]:*
LISTEN 0      4096         0.0.0.0:22         0.0.0.0:*
";
    assert_eq!(exposure(loopback, 9000), Exposure::LoopbackOnly);
    // Another port on all addresses says nothing about ours.
    assert_eq!(exposure(loopback, 22), Exposure::Everywhere);

    for open in [
        "LISTEN 0 128 0.0.0.0:9000 0.0.0.0:*",
        "LISTEN 0 128 *:9000 *:*",
        "LISTEN 0 128 [::]:9000 [::]:*",
        "LISTEN 0 128 10.0.0.7:9000 0.0.0.0:*",
        // Loopback and wildcard together: reachable.
        "LISTEN 0 128 127.0.0.1:9000 0.0.0.0:*\nLISTEN 0 128 0.0.0.0:9000 0.0.0.0:*",
    ] {
        assert_eq!(exposure(open, 9000), Exposure::Everywhere, "{open}");
    }
    for closed in [
        "LISTEN 0 128 127.0.0.1%lo:9000 0.0.0.0:*",
        "LISTEN 0 128 [::ffff:127.0.0.1]:9000 [::]:*",
        // busybox netstat
        "tcp        0      0 127.0.0.1:9000          0.0.0.0:*               LISTEN",
    ] {
        assert_eq!(exposure(closed, 9000), Exposure::LoopbackOnly, "{closed}");
    }
}

#[test]
fn a_port_that_is_not_listed_is_unknown() {
    let other = "LISTEN 0 128 0.0.0.0:19000 0.0.0.0:*\nLISTEN 0 128 0.0.0.0:90001 0.0.0.0:*";
    assert_eq!(exposure(other, 9000), Exposure::Unknown);
    assert_eq!(exposure("", 9000), Exposure::Unknown);
    assert_eq!(exposure("ran:ss", 9000), Exposure::Unknown);
}
