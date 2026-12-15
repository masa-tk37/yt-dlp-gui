//! yt-dlp process management, job queue, and settings, independent of any UI toolkit.

mod download_manager;
mod error;
mod job_runner;
mod service;
mod settings;
pub mod types;
mod validation;
pub mod ytdlp;
mod ytdlp_executor;
mod ytdlp_failure;
mod ytdlp_parser;

pub use error::AppError;
pub use service::DownloadService;
pub use settings::{MAX_CONCURRENT_RANGE, MAX_PLAYLIST_ITEMS_RANGE};
