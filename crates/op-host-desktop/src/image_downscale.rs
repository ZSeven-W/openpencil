//! Re-export shim: the pure-Rust image down-scale pass moved to
//! `op_image_enrich::net::downscale` (shared with the mobile image-search
//! session); existing paths stay valid.

pub(crate) use op_image_enrich::net::downscale::*;
