//! The shared base of every speed.exe app.
//!
//! It reads what is on the drives into one list in memory, so that opening a folder, sorting it, knowing its
//! size and finding a name never have to wait for a disk. It only ever reads: nothing here can create, change,
//! move or delete a file.

pub mod find;
pub mod index;
pub mod kept;
pub mod lock;
pub mod lost;
pub mod names;
mod office;
pub mod order;
pub mod packs;
pub mod pdf;
pub mod recent;
pub mod scan;
pub mod shelf;
mod seven;
#[path = "shell/windows.rs"]
pub mod shell;
pub mod windows;
pub mod words;
pub mod zip;
