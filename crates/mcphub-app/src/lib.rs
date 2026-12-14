//! mcphub-app：应用服务层（状态、目录、分发计划、矩阵、体检、快照）。

pub mod commands;
pub mod distribution;
pub mod health;
pub mod runtime;
pub mod service;
pub mod state;
pub mod views;

pub use commands::dispatch;
pub use service::AppService;
