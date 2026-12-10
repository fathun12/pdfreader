mod error;
mod info;
mod merge;
mod pages;

pub use error::Error;
pub use info::page_count;
pub use merge::{merge, Part};
pub use pages::{rearrange, Page};
