use sha2::{Digest, Sha256};
use std::io::{self, Read};

/// Append a file to an existing digest without buffering the whole file.
pub(crate) fn update(mut input: impl Read, digest: &mut Sha256) -> io::Result<()> {
    let mut buffer = [0u8; 32 * 1024];
    loop {
        match input.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) => digest.update(&buffer[..n]),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
}
