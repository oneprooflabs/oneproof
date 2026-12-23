//! The chain's two files, which the backend keeps between rounds.
//!
//! `chain` holds every stamp. `link` holds the proof that connects them, which
//! is large and only needed to spend older notes. The link may fall behind the
//! chain, because linking picks up where it ends. It must never get ahead: a
//! link to stamps that the chain does not have is of no use to anyone.

use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use crate::tachyon::{Chain, Error};

pub struct Store {
    chain: PathBuf,
    link: PathBuf,
}

impl Store {
    pub fn new(folder: &Path) -> Self {
        Self {
            chain: folder.join("chain"),
            link: folder.join("link"),
        }
    }

    /// The saved chain, or a new one if there is none yet.
    pub fn load(&self) -> Result<Chain, Error> {
        read(&self.chain)?.map_or_else(|| Ok(Chain::new()), |bytes| Chain::from_bytes(&bytes))
    }

    /// Give a loaded chain the link saved for it, if there is one.
    pub fn load_link(&self, chain: &mut Chain) -> Result<(), Error> {
        read(&self.link)?.map_or(Ok(()), |bytes| chain.restore_span(&bytes))
    }

    /// Save a settled chain, and then its link if this round extended it. A
    /// crash between the two leaves the link behind, which is harmless.
    pub fn save(&self, chain: &Chain, linked: bool) -> Result<(), Error> {
        replace(&self.chain, &chain.to_bytes())?;
        if linked {
            replace(&self.link, &chain.span_to_bytes()?)?;
        }
        Ok(())
    }
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Write a file so that a crash leaves either the old one or the new one.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let partial = path.with_extension("partial");
    let mut file = File::create(&partial)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(fs::rename(partial, path)?)
}
