//! The choice offered to the user: the base and the extensions, each with
//! the files it takes.

use super::pieces::*;
use vantly_i18n::Text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// The copy's own folder: the Python archive brings `python/`.
    Root,
    /// Python's packages.
    Site,
    /// `collections/ansible_collections/<namespace>/<name>`.
    Collection(&'static str, &'static str),
}

/// One file to download.
#[derive(Debug, PartialEq, Eq)]
pub struct Piece {
    pub name: &'static str,
    pub(super) url: &'static str,
    /// Bytes to download, exactly.
    pub size: u64,
    pub(super) sha256: &'static str,
    pub(super) place: Place,
}

#[derive(Debug)]
pub struct Extension {
    /// The collection's name, as playbooks write it.
    pub id: &'static str,
    pub about: Text,
    pieces: &'static [&'static Piece],
}

pub static EXTENSIONS: [Extension; 8] = [
    Extension {
        id: "community.docker",
        about: Text::ExtensionDocker,
        pieces: &[&DOCKER, &INVENTORY_FILTERING],
    },
    Extension {
        id: "community.general",
        about: Text::ExtensionGeneral,
        pieces: &[&GENERAL, &INVENTORY_FILTERING],
    },
    Extension {
        id: "community.crypto",
        about: Text::ExtensionCrypto,
        pieces: &[&CRYPTO],
    },
    Extension {
        id: "community.postgresql",
        about: Text::ExtensionPostgres,
        pieces: &[&POSTGRESQL],
    },
    Extension {
        id: "ansible.mysql",
        about: Text::ExtensionMysql,
        pieces: &[&MYSQL],
    },
    Extension {
        id: "community.mongodb",
        about: Text::ExtensionMongo,
        pieces: &[&MONGODB, &GENERAL, &INVENTORY_FILTERING],
    },
    Extension {
        id: "community.rabbitmq",
        about: Text::ExtensionRabbit,
        pieces: &[&RABBITMQ],
    },
    Extension {
        id: "containers.podman",
        about: Text::ExtensionPodman,
        pieces: &[&PODMAN],
    },
];

/// The collections the chosen extensions take, each once. Names this
/// version does not know are skipped.
pub fn extension_pieces(chosen: &[String]) -> Vec<&'static Piece> {
    let mut pieces: Vec<&'static Piece> = Vec::new();
    for extension in EXTENSIONS
        .iter()
        .filter(|e| chosen.iter().any(|c| c == e.id))
    {
        for piece in extension.pieces {
            if !pieces.contains(piece) {
                pieces.push(piece);
            }
        }
    }
    pieces
}

pub fn base_size() -> u64 {
    BASE.iter().map(|piece| piece.size).sum()
}

impl Extension {
    pub fn size(&self) -> u64 {
        self.pieces.iter().map(|piece| piece.size).sum()
    }

    /// The other collections it brings along.
    pub fn brings(&self) -> Vec<&'static str> {
        self.pieces[1..].iter().map(|piece| piece.name).collect()
    }
}
