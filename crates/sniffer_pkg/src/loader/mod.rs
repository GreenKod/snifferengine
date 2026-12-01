//! Dynamic library loading for the package layer.

pub mod android;
pub mod dylib;

#[cfg(test)]
mod tests;

pub use android::prepare_android_dylib;
#[cfg(feature = "dynamic")]
pub use dylib::{DynamicHandle, SNIFFER_PKG_V1_CREATE_SYMBOL, load_c_abi_package};
