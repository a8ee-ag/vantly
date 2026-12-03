//! What Vantly installs: exact files from their official sites, each with its
//! size and SHA-256. Generated from PyPI, Ansible Galaxy and the
//! python-build-standalone release; changed only together with `BASE_VERSION`.

use super::catalog::{Piece, Place};

/// Changes whenever a file below does: an older copy is then out of date.
pub(super) const BASE_VERSION: &str = "2026-12-03";

/// Python, Ansible, what it imports, and the one collection runs need.
pub(super) static BASE: [&Piece; 11] = [
    &PYTHON,
    &CORE,
    &JINJA,
    &MARKUPSAFE,
    &PYYAML,
    &CRYPTOGRAPHY,
    &CFFI,
    &PYCPARSER,
    &PACKAGING,
    &RESOLVELIB,
    &POSIX,
];

pub(super) static PYTHON: Piece = Piece {
    name: "Python 3.14.10",
    url: "https://github.com/astral-sh/python-build-standalone/releases/download/20261201/cpython-3.14.10%2B20261201-aarch64-apple-darwin-install_only_stripped.tar.gz",
    size: 26931442,
    sha256: "3106ec6408d5b9ebbb759ca09a1206e5191223d571af57de5fb34fe8c30fa703",
    place: Place::Root,
};
pub(super) static CORE: Piece = Piece {
    name: "ansible-core 2.22.1",
    url: "https://files.pythonhosted.org/packages/75/51/ec2ef298431b275eb26f206f71a2b8cb1bb43e83649cdbc1f6ef7ad3f459/ansible_core-2.22.1-py3-none-any.whl",
    size: 2478965,
    sha256: "12faa3d9d61e4334bc8b38be6bb896196feafd240778c119f31e901329a79b59",
    place: Place::Site,
};
pub(super) static JINJA: Piece = Piece {
    name: "Jinja2 3.1.6",
    url: "https://files.pythonhosted.org/packages/62/a1/3d680cbfd5f4b8f15abc1d571870c5fc3e594bb582bc3b64ea099db13e56/jinja2-3.1.6-py3-none-any.whl",
    size: 134899,
    sha256: "85ece4451f492d0c13c5dd7c13a64681a86afae63a5f347908daf103ce6d2f67",
    place: Place::Site,
};
pub(super) static MARKUPSAFE: Piece = Piece {
    name: "MarkupSafe 3.0.4",
    url: "https://files.pythonhosted.org/packages/ad/40/e2d117b048d47282ade906fbfd92814cbee5647afc13fda88a3406039372/markupsafe-3.0.4-cp314-cp314-macosx_11_0_arm64.whl",
    size: 12061,
    sha256: "52704c5d36eb6dda8866493decd61111fff86244c9b1ad225ca01b9e91e5970f",
    place: Place::Site,
};
pub(super) static PYYAML: Piece = Piece {
    name: "PyYAML 6.0.4",
    url: "https://files.pythonhosted.org/packages/71/40/de4380acb2bcc733f502a7c8562b08f741890741dcaa8a7f018c87acc060/pyyaml-6.0.4-cp314-cp314-macosx_11_0_arm64.whl",
    size: 181969,
    sha256: "7335809813ec838d9cd334b1744cda33deb141c9ef23a9c0df371c37980d3851",
    place: Place::Site,
};
pub(super) static CRYPTOGRAPHY: Piece = Piece {
    name: "cryptography 51.0.0",
    url: "https://files.pythonhosted.org/packages/ce/0f/7008d4e600f157e5c5e46f22f5e28d73d4fe4464921dbd20b447512c685d/cryptography-51.0.0-cp311-abi3-macosx_11_0_arm64.whl",
    size: 4030862,
    sha256: "625b3525aa9d5d6533d3a4c6d16cbfc2fb399f6eebce03cce4bda4aa23ac6b13",
    place: Place::Site,
};
pub(super) static CFFI: Piece = Piece {
    name: "cffi 2.1.1",
    url: "https://files.pythonhosted.org/packages/b3/a9/9db617d05d7367c1ad0ab00b3aa6e6f9281edd689b4ee9ea0e5a84e89c97/cffi-2.1.1-cp314-cp314-macosx_11_0_arm64.whl",
    size: 184962,
    sha256: "661c298b4821edebead0c91edd2b00374d67ad7c5a1f7a91d4442633b79d6a72",
    place: Place::Site,
};
pub(super) static PYCPARSER: Piece = Piece {
    name: "pycparser 3.12",
    url: "https://files.pythonhosted.org/packages/b6/ae/315bbeee126a769cbde43cf4908acb4b40408d8bf8bbf334dd7368d8dadf/pycparser-3.12-py3-none-any.whl",
    size: 62600,
    sha256: "a076f3f489b39b43ed13563a1dafe42447445bec2e294154ec5c57fcdda4c85e",
    place: Place::Site,
};
pub(super) static PACKAGING: Piece = Piece {
    name: "packaging 26.4",
    url: "https://files.pythonhosted.org/packages/ba/7b/5504f91c9c2733f693d7759e50ede5d27119d4da7e5836c46d3b5ff81d56/packaging-26.4-py3-none-any.whl",
    size: 140049,
    sha256: "81383611a09c1bc0b08b76e0fd5829d7c6824c65b27a6aee339da133f4233ea2",
    place: Place::Site,
};
pub(super) static RESOLVELIB: Piece = Piece {
    name: "resolvelib 1.2.1",
    url: "https://files.pythonhosted.org/packages/e2/23/c941a0d0353681ca138489983c4309e0f5095dfd902e1357004f2357ddf2/resolvelib-1.2.1-py3-none-any.whl",
    size: 18737,
    sha256: "fb06b66c8da04172d9e72a21d7d06186d8919e32ae5ab5cdf5b9d920be805ac2",
    place: Place::Site,
};
pub(super) static POSIX: Piece = Piece {
    name: "ansible.posix 2.2.2",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/ansible-posix-2.2.2.tar.gz",
    size: 166545,
    sha256: "00a58c5d804c9adc99c3c3dc1b9f2246f4bb5f7337941440e0956f0e31c3b82b",
    place: Place::Collection("ansible", "posix"),
};
pub(super) static DOCKER: Piece = Piece {
    name: "community.docker 5.4.1",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/community-docker-5.4.1.tar.gz",
    size: 600951,
    sha256: "3e12510403160aaac50b3b11c99aca73c99b28bc4d34995fedcdb2494cde0a5f",
    place: Place::Collection("community", "docker"),
};
pub(super) static GENERAL: Piece = Piece {
    name: "community.general 14.1.0",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/community-general-14.1.0.tar.gz",
    size: 2759976,
    sha256: "66ff821506a82ba6eb658245fa66be3fa38f38b033980df9d545e435344a6f75",
    place: Place::Collection("community", "general"),
};
pub(super) static CRYPTO: Piece = Piece {
    name: "community.crypto 3.6.0",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/community-crypto-3.6.0.tar.gz",
    size: 604715,
    sha256: "102467a580caf84e22fbe833a786aa092a336224f56406d0185f08e8cc300673",
    place: Place::Collection("community", "crypto"),
};
pub(super) static POSTGRESQL: Piece = Piece {
    name: "community.postgresql 5.1.3",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/community-postgresql-5.1.3.tar.gz",
    size: 354039,
    sha256: "45fa09085c745cde5498dade992d877c1a46067b0751e0195a00f6480d9afe9f",
    place: Place::Collection("community", "postgresql"),
};
pub(super) static MYSQL: Piece = Piece {
    name: "ansible.mysql 5.2.1",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/ansible-mysql-5.2.1.tar.gz",
    size: 144635,
    sha256: "7dd1ea263ff4d7caf16092d204253fe3da0db13f7ca613ba2efa06f2e5716daf",
    place: Place::Collection("ansible", "mysql"),
};
pub(super) static MONGODB: Piece = Piece {
    name: "community.mongodb 1.8.1",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/community-mongodb-1.8.1.tar.gz",
    size: 144249,
    sha256: "ab109d521b8065bd0ee50a75b214c99b617e95b39f42af022ce3b2d03c1c2528",
    place: Place::Collection("community", "mongodb"),
};
pub(super) static RABBITMQ: Piece = Piece {
    name: "community.rabbitmq 1.7.0",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/community-rabbitmq-1.7.0.tar.gz",
    size: 121831,
    sha256: "5ace7fef32729e7f839285bef171f0c532c0b68a0af0ee0ee0a925cecf5cdf17",
    place: Place::Collection("community", "rabbitmq"),
};
pub(super) static PODMAN: Piece = Piece {
    name: "containers.podman 1.21.2",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/containers-podman-1.21.2.tar.gz",
    size: 8329831,
    sha256: "86fefb89cc86b213e7d3906068b525311ea91881369a3866616b5c109cd8d431",
    place: Place::Collection("containers", "podman"),
};
pub(super) static INVENTORY_FILTERING: Piece = Piece {
    name: "community.library_inventory_filtering_v1 1.1.5",
    url: "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/artifacts/community-library_inventory_filtering_v1-1.1.5.tar.gz",
    size: 36002,
    sha256: "cbb9e86c5b1720df21e940cedcd2f3e1226c38262623e090a883712610733851",
    place: Place::Collection("community", "library_inventory_filtering_v1"),
};
