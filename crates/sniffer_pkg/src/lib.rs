//! # `sniffer_pkg` — Hybrid Package & Component Layer Framework
//!
//! This crate provides the **Rust-native package framework** that sits between the
//! immutable core engine (`sniffer_core` / `sniffer_render`) and the scripted
//! plugin layer (`sniffer_plugin`).
//!
//! ## Architecture
//!
//! ```text
//! ┌──────────────────────────────────────┐
//! │  Plugin Layer  (JS / QuickJS)        │
//! ├──────────────────────────────────────┤
//! │  Bridge  (sniffer_plugin::bridge)    │
//! ├──────────────────────────────────────┤
//! │  Package Layer  ◄── THIS CRATE       │
//! │   LauncherPackage  (services)        │
//! │   WidgetPackage    (native GPU UI)   │
//! │   PackageRegistry  (lifecycle)       │
//! │   PackageDiscovery (manifest search) │
//! │   PackageLoader    (dyn loader)      │
//! ├──────────────────────────────────────┤
//! │  Core Engine  (sniffer_core/render)  │
//! └──────────────────────────────────────┘
//! ```
//!
//! ## Loading Modes
//!
//! | Mode    | Mechanism                                          | Feature flag        |
//! |---------|----------------------------------------------------|---------------------|
//! | Static  | `registry.register_service(pkg)`                   | (direct crate dep)  |
//! | Dynamic | `PackageDiscovery` → `load_manifest_into_registry` | `dynamic`           |
//!
//! Dynamic packages export the ADR 001 C ABI v1 descriptor through
//! `sniffer_package_v1_create`. Under ABI v1 only **services** can be loaded
//! dynamically; widgets are statically linked (ADR 002). See [`loader`] for the
//! contract and safety requirements.

pub mod discovery;
pub mod error;
pub mod loader;
pub mod manifest;
pub mod package;
pub mod registry;

// ---------------------------------------------------------------------------
// Top-level re-exports
// ---------------------------------------------------------------------------

pub use discovery::PackageDiscovery;
pub use error::PackageError;
pub use manifest::{ManifestPackageKind, PackageManifest};
pub use package::{LauncherPackage, MemoryTrimLevel, PackageKind, PackageMeta, WidgetPackage};
pub use registry::PackageRegistry;
