mod compress;
mod error;
mod font;
mod frame;
mod glyphless;
mod info;
mod merge;
mod pages;
mod split;
#[cfg(test)]
mod testing;
mod text_layer;

pub use compress::{compress, Sizes};
pub use error::Error;
pub use info::page_count;
pub use merge::{merge, Part};
pub use pages::{rearrange, Page};
pub use split::{by_count, by_starts, extract, split};
pub use text_layer::{add_text, PageLines, TextLine};
