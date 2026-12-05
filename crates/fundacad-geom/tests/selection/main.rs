//! Face and edge selection regressions, each run in a fresh process.

#[path = "../support/isolated.rs"]
mod isolated;

mod faces_parity;
mod gone_edges;
mod select_nearest_edge;
mod select_of_face;
mod select_parity;
mod select_survival;
