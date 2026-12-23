//! From raw key presses to conversion requests.
//!
//! [`Engine`] is plain logic that runs and is tested on any OS: it tracks modifiers, remembers
//! which keys were typed since the caret last moved, and recognises hotkeys. The `win` module
//! feeds it from Windows low-level hooks.
//!
//! What was typed stays in memory only. Nothing in this crate logs or stores it.

mod buffer;
mod engine;
mod event;
mod recorder;
#[cfg(windows)]
pub mod win;

pub use buffer::{Buffer, Edit, Scope, Stroke};
pub use engine::{Action, Engine, Env, GraveKey, MouseEvent, Outcome, Reemit};
pub use event::{KeyEvent, Pressed};
pub use recorder::{Recorded, Recorder};
