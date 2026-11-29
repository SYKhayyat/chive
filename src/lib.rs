//! chive — the `home.nix` you never wrote.
//!
//! chive scans a machine and records, for every file, which of three backup
//! states it is in: something knows how to rebuild it, it needs backing up and
//! nothing knows how, or the owner said not to bother. On a new or damaged
//! machine it rebuilds what is missing from that record. It never touches a
//! file that is already there unless the owner's policy says to.
//!
//! - [`model`] — the three states, who decided, and a catalog entry.
//! - [`mark`] — the owner's marks: the ordered record of what they said.
//! - [`catalog`] — the catalog file and the path-containment boundary.
//! - [`library`] — recipes and package managers as data, and how a recipe call
//!   becomes commands on the machine that restores.
//! - [`probe`] — how a scan proposes a recipe without being told.
//! - [`rules`] — the owner's policy, as sandboxed Rhai scripts.
//! - [`scan`] — deciding the state of every file.
//! - [`restore`] — planning and applying a rebuild.
//! - [`clean`] — removing what is not needed.
//! - [`runner`] — the one seam through which external programs run.
//! - [`config`], [`store`], [`app`], [`cli`], [`error`].

pub mod app;
pub mod catalog;
pub mod clean;
pub mod cli;
pub mod config;
pub mod error;
pub mod library;
pub mod mark;
pub mod model;
pub mod probe;
pub mod restore;
pub mod rules;
pub mod runner;
pub mod scan;
pub mod store;
