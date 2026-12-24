//! Platform-independent renderer computations. Native adapters own
//! presentation resources; this crate has no Qt or window-system dependency.
pub mod damage;
pub mod coverage;
pub mod sampling;
pub mod ribbon;
pub mod plan;
pub mod geometry;

pub mod textured;

pub mod tiles;

pub mod cache;

pub mod lod;

pub mod schedule;

pub mod composition;

pub mod bounds;
