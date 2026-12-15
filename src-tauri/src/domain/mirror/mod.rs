//! Mirror bounded context — mirror validation and rustup mirror settings.

// `domain::mirror::mirror` 同名嵌套是有意为之（A4 按限界上下文移动，保持原文件名）。
#[allow(clippy::module_inception)]
pub mod mirror;
pub mod rustup_mirror;
