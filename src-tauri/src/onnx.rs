//! Shared, packaged ONNX Runtime for local OCR and turn detection.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::OnceLock,
};

// A reviewed build gets its pin from the builder. A manifest in the workspace
// or even the application resources cannot change the expected digest.
const PIN: Option<&str> = option_env!("DESKTOP_ORT_SHA256");
const LIMIT: u64 = 512 * 1024 * 1024;
static RESOURCES: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn set_resource_dir(dir: PathBuf) {
    let _ = RESOURCES.set(dir);
}

fn library_name() -> String {
    format!(
        "{}onnxruntime{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

fn packaged_library(dir: Option<&Path>) -> Result<PathBuf, String> {
    let root = dir
        .filter(|p| p.is_absolute())
        .ok_or("Cannot locate the application resources.")?;
    Ok(root.join("resources").join("onnx").join(library_name()))
}

pub(crate) fn runtime_path() -> Result<PathBuf, String> {
    let path = if PIN.is_some() {
        packaged_library(RESOURCES.get().map(PathBuf::as_path))?
    } else {
        // Preserve the explicit side-by-side setup for manual feature builds.
        std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name(library_name())
    };
    let meta = fs::symlink_metadata(&path).map_err(|_| {
        if PIN.is_some() {
            "The packaged ONNX Runtime is missing. Reinstall this application."
        } else {
            "This build needs the ONNX Runtime library beside the application."
        }
    })?;
    if !meta.is_file() || !(1..=LIMIT).contains(&meta.len()) {
        return Err("The ONNX Runtime must be a regular library file.".into());
    }
    Ok(path)
}

fn verify_library(path: &Path, pin: &str) -> Result<(), String> {
    let mut source = File::open(path)
        .map_err(|_| "Cannot open the ONNX Runtime library.")?
        .take(LIMIT + 1);
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let count = source
            .read(&mut buffer)
            .map_err(|_| "Cannot read the ONNX Runtime library.")?;
        if count == 0 {
            break;
        }
        total += count as u64;
        hash.update(&buffer[..count]);
    }
    if !(1..=LIMIT).contains(&total) || hex::encode(hash.finalize()) != pin {
        return Err(
            "The ONNX Runtime does not match this build. Reinstall the application.".into(),
        );
    }
    Ok(())
}

pub(crate) fn initialize() -> Result<(), String> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    STARTED
        .get_or_init(|| {
            let path = runtime_path()?;
            if let Some(pin) = PIN {
                verify_library(&path, pin)?;
            }
            let library = path
                .to_str()
                .ok_or("The runtime path is not valid Unicode.")?;
            let loaded =
                std::panic::catch_unwind(|| ort::init_from(library).with_telemetry(false).commit())
                    .map_err(|_| "Unable to load the packaged ONNX Runtime.")?
                    .map_err(|e| e.to_string())?;
            if !loaded {
                return Err("Cannot confirm local runtime settings.".into());
            }
            Ok(())
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_build_requires_an_absolute_resource_directory() {
        assert!(packaged_library(None).is_err());
        assert!(packaged_library(Some(Path::new("."))).is_err());
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            packaged_library(Some(dir.path())).unwrap(),
            dir.path().join("resources/onnx").join(library_name())
        );
    }

    #[test]
    fn changed_or_empty_runtime_cannot_load() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(library_name());
        let bytes = vec![42u8; 70_000];
        let pin = hex::encode(Sha256::digest(&bytes));
        assert!(verify_library(&file, &pin).is_err());
        fs::write(&file, bytes).unwrap();
        verify_library(&file, &pin).unwrap();
        fs::write(&file, vec![43u8; 70_000]).unwrap();
        assert!(verify_library(&file, &pin).is_err());
        fs::write(&file, b"").unwrap();
        assert!(verify_library(&file, &hex::encode(Sha256::digest(b""))).is_err());
    }
}
