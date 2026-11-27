//! Marklet core block-based writing/editing engine.

pub mod inline;
pub mod shortcuts;
pub mod state;
pub mod document;
pub mod selection;
pub mod history;
pub mod json;
pub mod markdown;
pub mod table;
pub mod str_util;
pub mod io;
pub mod code_highlight;
pub mod footnote;
pub mod html;
pub mod image;
pub mod link;


#[allow(unused_imports)]
pub use inline::{InlineFragment, InlineSpan, InlineStyle, InlineTextTree};
#[allow(unused_imports)]
pub use shortcuts::detect_markdown_shortcut;
#[allow(unused_imports)]
pub use state::{
    is_rendered_block_suppressed, parse_markdown_to_blocks, serialize_blocks_to_markdown,
    BlockId, BlockKind, BlockRecord, DocumentKind,
};
#[allow(unused_imports)]
pub use history::{HistoryEngine, HistorySnapshot};
#[allow(unused_imports)]
pub use markdown::highlight_markdown_source_runs;
#[allow(unused_imports)]
pub use table::{TableAlign, TableData};
#[allow(unused_imports)]
pub use str_util::{ceil_char_boundary, floor_char_boundary, safe_slice};

