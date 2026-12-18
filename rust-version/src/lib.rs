//! 赛程编排小工具：输入已确定的分组，输出 Excel 赛程表。

pub mod cli;
pub mod error;
pub mod export;
pub mod input;
pub mod model;
pub mod referee;
pub mod schedule;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
