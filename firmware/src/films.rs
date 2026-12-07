//! Films on the SD card: `/sd/films/<name>/0001.jpg`, `0002.jpg`, ... Make them with
//! `scripts/prepare_frames.sh`.

use core::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Mount point of the SD card in the VFS.
pub(crate) const MOUNT: &str = "/sd";
/// Folder with one subfolder for each film.
const FILMS_DIR: &str = "/sd/films";

/// One film: its frames in display order.
#[derive(Debug)]
pub(crate) struct Film {
    pub(crate) name: String,
    pub(crate) frames: Vec<PathBuf>,
}

/// Failures of [`list`].
pub(crate) enum FilmsError {
    /// A folder could not be read.
    Io { path: PathBuf, err: io::Error },
    /// A film folder has no `.jpg` file.
    NoFrames { path: PathBuf },
    /// `/sd/films` has no film folder.
    NoFilms,
    /// A film folder name is not valid UTF-8.
    BadName { path: PathBuf },
}

impl fmt::Debug for FilmsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, err } => write!(f, "cannot read {}: {err}", path.display()),
            Self::NoFrames { path } => write!(f, "{} has no .jpg frames", path.display()),
            Self::NoFilms => write!(f, "{FILMS_DIR} has no film folders"),
            Self::BadName { path } => write!(f, "{}: name is not UTF-8", path.display()),
        }
    }
}

/// Lists the films in name order, each with its frames in name order. Names that start with a dot
/// (macOS metadata) are not films or frames.
pub(crate) fn list() -> Result<Vec<Film>, FilmsError> {
    let mut films = Vec::new();
    for dir in sorted_entries(Path::new(FILMS_DIR))? {
        if !dir.is_dir() {
            continue;
        }
        let frames: Vec<PathBuf> = sorted_entries(&dir)?
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg")))
            .collect();
        if frames.is_empty() {
            return Err(FilmsError::NoFrames { path: dir });
        }
        let name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_owned)
            .ok_or_else(|| FilmsError::BadName { path: dir.clone() })?;
        films.push(Film { name, frames });
    }
    if films.is_empty() {
        return Err(FilmsError::NoFilms);
    }
    Ok(films)
}

/// Folder with the videos: MJPEG streams, `*.mjp` (`docs/notes/content.md`).
const VIDEO_DIR: &str = "/sd/video";

/// Lists the videos in name order. The video folder is optional: without it the list is empty and
/// the log says so.
pub(crate) fn list_videos() -> Result<Vec<PathBuf>, FilmsError> {
    let dir = Path::new(VIDEO_DIR);
    if !dir.is_dir() {
        log::warn!("{VIDEO_DIR} not found: no videos");
        return Ok(Vec::new());
    }
    Ok(sorted_entries(dir)?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mjp")))
        .collect())
}

/// The entries of `dir` in name order, without names that start with a dot.
fn sorted_entries(dir: &Path) -> Result<Vec<PathBuf>, FilmsError> {
    let io_err = |err| FilmsError::Io {
        path: dir.to_path_buf(),
        err,
    };
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(io_err)? {
        let path = entry.map_err(io_err)?.path();
        let hidden = path
            .file_name()
            .is_some_and(|n| n.as_encoded_bytes().starts_with(b"."));
        if !hidden {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}
