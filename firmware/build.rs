//! Sends the ESP-IDF build settings (linker arguments, cfg flags) from esp-idf-sys to cargo.
//! Sends the `git describe` output as `FILMOSKOP_GIT_VERSION` for the app descriptor.

use core::fmt;
use std::path::PathBuf;
use std::process::Command;

/// The app descriptor keeps 31 characters of the version and a NUL terminator.
const MAX_VERSION_LEN: usize = 31;

/// Failures of the build script.
enum BuildError {
    /// git did not start. Install git, or build from a git checkout.
    GitNotStarted(std::io::Error),
    /// A git command failed. The field has its stderr.
    GitFailed(String),
    /// git printed text that is not UTF-8.
    GitOutputNotUtf8,
    /// The `git describe` output does not fit in the app descriptor.
    VersionTooLong(String),
}

/// Cargo prints the `Debug` form when `main` returns an error, so it has the full message.
impl fmt::Debug for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GitNotStarted(e) => {
                write!(
                    f,
                    "git did not start ({e}). Install git, or build from a git checkout."
                )
            }
            Self::GitFailed(stderr) => write!(f, "git failed: {stderr}"),
            Self::GitOutputNotUtf8 => write!(f, "git printed text that is not UTF-8"),
            Self::VersionTooLong(v) => write!(
                f,
                "git describe output {v:?} is longer than {MAX_VERSION_LEN} characters. \
                 Use a shorter tag name."
            ),
        }
    }
}

fn main() -> Result<(), BuildError> {
    embuild::espidf::sysenv::output();

    let git_dir = PathBuf::from(git(&["rev-parse", "--absolute-git-dir"])?);
    // Run again after a commit, a checkout or a change to the index. An edit that is not in the
    // index updates the "-dirty" mark only at the next run of this script.
    for path in ["HEAD", "index", "refs"] {
        println!("cargo::rerun-if-changed={}", git_dir.join(path).display());
    }
    println!("cargo::rerun-if-changed=src");
    println!("cargo::rerun-if-changed=../crates");

    let version = git(&["describe", "--always", "--tags", "--dirty"])?;
    if version.len() > MAX_VERSION_LEN {
        return Err(BuildError::VersionTooLong(version));
    }
    println!("cargo::rustc-env=FILMOSKOP_GIT_VERSION={version}");
    Ok(())
}

/// Runs git with `args` and returns its trimmed stdout.
fn git(args: &[&str]) -> Result<String, BuildError> {
    let output = Command::new("git")
        .args(args)
        .output()
        .map_err(BuildError::GitNotStarted)?;
    if !output.status.success() {
        return Err(BuildError::GitFailed(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    let stdout = String::from_utf8(output.stdout).map_err(|_| BuildError::GitOutputNotUtf8)?;
    Ok(stdout.trim().to_owned())
}
