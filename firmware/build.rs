//! Sends the ESP-IDF build settings (linker arguments, cfg flags) from esp-idf-sys to cargo.
//! Sends to the app descriptor: the `git describe` output as `FILMOSKOP_GIT_VERSION`, and the build
//! time in UTC as `FILMOSKOP_BUILD_DATE` and `FILMOSKOP_BUILD_TIME`.

use core::fmt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, SystemTimeError, UNIX_EPOCH};

/// The app descriptor keeps 31 characters of the version and a NUL terminator.
const MAX_VERSION_LEN: usize = 31;

const SECS_PER_DAY: u64 = 86_400;

/// Month abbreviations of the C `__DATE__` macro.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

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
    /// The system clock is before 1970-01-01.
    ClockBeforeEpoch(SystemTimeError),
    /// The date conversion gave a month outside 1..=12. This is a bug in `civil_from_days`.
    BadMonth(u64),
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
            Self::ClockBeforeEpoch(e) => {
                write!(f, "system clock is before 1970-01-01 ({e}). Set the clock.")
            }
            Self::BadMonth(m) => write!(f, "civil_from_days gave month {m}. Fix build.rs."),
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

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(BuildError::ClockBeforeEpoch)?
        .as_secs();
    let (date, time) = utc_date_time(secs)?;
    println!("cargo::rustc-env=FILMOSKOP_BUILD_DATE={date}");
    println!("cargo::rustc-env=FILMOSKOP_BUILD_TIME={time}");
    Ok(())
}

/// Formats `secs` after 1970-01-01 UTC like the C macros `__DATE__` (`Dec  3 2026`) and
/// `__TIME__` (`00:12:34`).
fn utc_date_time(secs: u64) -> Result<(String, String), BuildError> {
    let (year, month, day) = civil_from_days(secs / SECS_PER_DAY);
    let rest = secs % SECS_PER_DAY;
    let time = format!(
        "{:02}:{:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    );
    let month_name = month
        .checked_sub(1)
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| MONTHS.get(i))
        .ok_or(BuildError::BadMonth(month))?;
    Ok((format!("{month_name} {day:2} {year}"), time))
}

/// Converts days after 1970-01-01 to (year, month 1..=12, day 1..=31).
/// Algorithm `civil_from_days` from <https://howardhinnant.github.io/date_algorithms.html>.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day)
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
