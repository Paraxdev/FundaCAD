//! `fundacad-app --thumbnail <document> <out.png> [size]`, the file manager thumbnailer: writes the picture Home
//! keeps for the document, scaled to fit `size`, and exits without opening a window. It fails when Home has no
//! current picture of it, so the file manager falls back to the document icon.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub const FLAG: &str = "--thumbnail";
const DEFAULT_SIZE: u32 = 256;

#[derive(Debug, PartialEq)]
pub struct Request {
    pub input: PathBuf,
    pub output: PathBuf,
    pub size: u32,
}

/// The request in `args` (without the program name), None when the first is not the flag.
pub fn parse(args: &[OsString]) -> Option<Result<Request, String>> {
    let (first, rest) = args.split_first()?;
    if first != FLAG {
        return None;
    }
    Some(match rest {
        [input, output] => Ok(Request { input: input.into(), output: output.into(), size: DEFAULT_SIZE }),
        [input, output, size] => size
            .to_str()
            .and_then(|s| s.parse().ok())
            .filter(|s| *s > 0)
            .map(|size| Request { input: input.into(), output: output.into(), size })
            .ok_or_else(|| format!("not a size: {}", size.to_string_lossy())),
        _ => Err(format!("usage: fundacad-app {FLAG} <document> <out.png> [size]")),
    })
}

/// Writes the picture of the document at `input`, as Home's cache in `dir` holds it, to `output` as a PNG no larger
/// than `size` on either side.
pub fn write(dir: &Path, req: &Request) -> Result<(), String> {
    let jpeg = crate::home::thumbs::get(dir, &req.input).ok_or("no current picture of this document")?;
    let img = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg).map_err(|e| e.to_string())?;
    let img = if img.width() > req.size || img.height() > req.size { img.thumbnail(req.size, req.size) } else { img };
    img.save_with_format(&req.output, image::ImageFormat::Png).map_err(|e| e.to_string())
}

pub fn dispatch() -> Option<ExitCode> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let req = match parse(&args)? {
        Ok(req) => req,
        Err(e) => {
            eprintln!("{e}");
            return Some(ExitCode::from(2));
        }
    };
    let done = crate::home::thumbs::dir().ok_or_else(|| "no config folder".to_string()).and_then(|d| write(&d, &req));
    Some(match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    })
}
