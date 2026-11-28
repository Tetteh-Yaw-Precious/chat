//! Chat's additions to the code editor: things an app draws in and around the
//! text without the editor knowing what they mean.
//!
//! - Gutter slots left of the line numbers and between them and the text,
//!   each an element the app builds per visible line.
//! - Blocks: rows drawn above a line that aren't text (a diff's removed lines,
//!   say). They take room like soft-wrapped rows do, so the cursor, selection
//!   and scrolling all account for them, but can't be typed into.
//! - An element after the end of one line (blame, say).
//! - Backgrounds over whole lines, and text styles over byte ranges.
//! - A hook that sees the pointer over the text before the editor does.
//!
//! Elements are laid out and painted inside the editor's own frame, so they
//! scroll with the text and are clickable.
use std::{collections::BTreeMap, ops::Range, rc::Rc};

use gpui::{AnyElement, App, HighlightStyle, Hsla, Modifiers, MouseButton, Pixels, Point, Window};

/// Builds a gutter element for a line (0-based), or nothing.
pub type GutterBuilder = Rc<dyn Fn(GutterRow, &mut Window, &mut App) -> Option<AnyElement>>;
/// Builds the block above a line, or what follows its end.
pub type BlockBuilder = Rc<dyn Fn(BlockRow, &mut Window, &mut App) -> AnyElement>;

/// What a block builder is told.
#[derive(Clone, Copy, Debug)]
pub struct BlockRow {
    /// The line, 0-based.
    pub row: usize,
    /// How far right of the element's left edge the text column begins, so a
    /// block can line its own text up with the editor's.
    pub text_left: Pixels,
    pub line_height: Pixels,
}
/// Sees the pointer over the text first; returning true keeps it from the editor.
pub type TextMouseHook = Rc<dyn Fn(&TextMouse, &mut Window, &mut App) -> bool>;

/// What a gutter builder is told about the line it builds for.
#[derive(Clone, Copy, Debug)]
pub struct GutterRow {
    /// The line, 0-based.
    pub row: usize,
    /// The line the cursor is on.
    pub current: bool,
}

/// The pointer over the text.
#[derive(Clone, Debug)]
pub struct TextMouse {
    pub kind: TextMouseKind,
    /// The byte offset in the text under the pointer.
    pub offset: usize,
    pub position: Point<Pixels>,
    pub modifiers: Modifiers,
    pub click_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMouseKind {
    Down(MouseButton),
    Move,
}

/// Everything an app adds to an editor. Set it whenever it changes (every
/// frame is fine: it's all behind `Rc`s).
#[derive(Clone, Default)]
pub struct Decorations {
    /// The slot left of the line numbers, and its element per line.
    pub left_width: Pixels,
    pub left: Option<GutterBuilder>,
    /// The slot between the line numbers and the text, and its element per line.
    pub right_width: Pixels,
    pub right: Option<GutterBuilder>,
    /// Rows drawn above lines, by line, and what draws them. The element spans
    /// the editor's width, gutter included, and the rows' height.
    pub blocks: Rc<BTreeMap<usize, usize>>,
    pub block: Option<BlockBuilder>,
    /// An element after the end of a line's text.
    pub line_end: Option<(usize, BlockBuilder)>,
    /// Backgrounds over whole lines, by line range, gutter to edge.
    pub line_backgrounds: Rc<Vec<(Range<usize>, Hsla)>>,
    /// Text styles over byte ranges, over the syntax colours.
    pub highlights: Rc<Vec<(Range<usize>, HighlightStyle)>>,
    pub on_mouse: Option<TextMouseHook>,
}

impl Decorations {
    /// The rows of blocks above `row`.
    pub fn block_rows(&self, row: usize) -> usize {
        self.blocks.get(&row).copied().unwrap_or(0)
    }

    pub(crate) fn total_block_rows(&self) -> usize {
        self.blocks.values().sum()
    }

    pub(crate) fn gutter_width(&self) -> Pixels {
        self.left_width + self.right_width
    }
}
