//! The FundaCAD engine wire protocol (docs/PROTOCOL.md) and the stdio framing of the engine worker (docs/ENGINE.md 2.1).
//! Output is byte-identical to the Python encoder for the same input, the golden tests hold it to that.

pub mod body;
pub mod build_phase;
pub mod envelope;
pub mod frame;
pub mod import_stage;
pub mod pyjson;
pub mod stdio;
pub mod stream;

pub use body::{Edge, FullBody, JobResult, MeshResult, WireBody};
pub use frame::{Limits, TooLarge, CHUNK_TARGET_BYTES, MAX_FRAME};
pub use stdio::{message_id, read_message, write_message, Message};
pub use stream::{send_reply, CancelToken, Reply, ReplyOptions};

/// `OWNER_ENV=OWNER_STDIN` makes a `--ws` engine end when its stdin closes. Whoever sets it pipes that stdin and holds
/// it, so the engine goes with its owner however the owner ends, a hard kill included.
pub const OWNER_ENV: &str = "FUNDACAD_ENGINE_OWNER";
pub const OWNER_STDIN: &str = "stdin";
