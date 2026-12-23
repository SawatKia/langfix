//! The keys typed since the caret last moved.
//!
//! Physical keys are kept, not characters. Converting is then only a matter of showing the same
//! keys in the other layout, and flipping back is always exact.

use lf_layout::{KeyPos, LayoutId};

/// Older keys are forgotten beyond this many.
const MAX: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    Key {
        pos: KeyPos,
        shift: bool,
        caps: bool,
        layout: LayoutId,
    },
    /// A character no layout can type. Only comes from selected text.
    Literal(char),
}

impl Stroke {
    pub fn text(self) -> char {
        match self {
            Stroke::Key { pos, shift, caps, layout } => layout.render(pos, shift, caps),
            Stroke::Literal(c) => c,
        }
    }

    fn is_space(self) -> bool {
        matches!(self, Stroke::Key { pos: KeyPos::Space, .. } | Stroke::Literal(' '))
    }

    fn layout(self) -> Option<LayoutId> {
        match self {
            Stroke::Key { layout, .. } if !self.is_space() => Some(layout),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The last word, with any spaces after it.
    LastWord,
    /// Everything back to the last caret move or change of input language.
    Line,
}

/// Replace `replaced`, which stands right before the caret, with `insert`, which reads as typed
/// on `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub replaced: String,
    pub insert: String,
    pub to: LayoutId,
}

impl Edit {
    /// How many characters to remove, given what really stands before the caret.
    ///
    /// Windows text boxes ignore a Thai character that can't follow the one before it. English
    /// typed on the Thai keyboard is full of those: `hello` gives `้ำสสน`, and only `สสน` arrives.
    /// So this counts the characters that did arrive, from the caret backwards, and never goes
    /// past them.
    pub fn count_before(&self, before: &str) -> usize {
        let mut actual = before.chars().rev().peekable();
        self.replaced.chars().rev().filter(|c| actual.next_if_eq(c).is_some()).count()
    }
}

#[derive(Debug, Default)]
pub struct Buffer {
    strokes: Vec<Stroke>,
    /// Length of the tail that was just converted, so the hotkey flips exactly that again.
    flipped: Option<usize>,
}

impl Buffer {
    pub fn clear(&mut self) {
        self.strokes.clear();
        self.flipped = None;
    }

    pub fn push(&mut self, stroke: Stroke) {
        if self.strokes.len() >= MAX {
            self.strokes.drain(..MAX / 2);
        }
        self.strokes.push(stroke);
        self.flipped = None;
    }

    /// One Backspace.
    pub fn pop(&mut self) {
        self.strokes.pop();
        self.flipped = None;
    }

    pub fn last(&self) -> Option<Stroke> {
        self.strokes.last().copied()
    }

    /// The typed text, as it stands in the document.
    pub fn text(&self) -> String {
        self.strokes.iter().map(|s| s.text()).collect()
    }

    fn span(&self, scope: Scope) -> Option<(usize, LayoutId)> {
        let layout = self.strokes.iter().rev().find_map(|s| s.layout())?;
        if let Some(n) = self.flipped {
            return Some((n, layout));
        }
        let spaces = self.strokes.iter().rev().take_while(|s| s.is_space()).count();
        let body = self.strokes.iter().rev().skip(spaces).take_while(|s| {
            s.layout().is_none_or(|l| l == layout) && (scope == Scope::Line || !s.is_space())
        });
        Some((spaces + body.count(), layout))
    }

    pub fn can_convert(&self) -> bool {
        self.span(Scope::LastWord).is_some()
    }

    /// Converts the tail and returns the edit that brings the document in line.
    pub fn convert(&mut self, scope: Scope) -> Option<Edit> {
        let (n, from) = self.span(scope)?;
        let to = from.other();
        let start = self.strokes.len() - n;
        let text = |strokes: &[Stroke]| strokes.iter().map(|s| s.text()).collect();
        let replaced = text(&self.strokes[start..]);
        for stroke in &mut self.strokes[start..] {
            if let Stroke::Key { layout, .. } = stroke {
                *layout = to;
            }
        }
        self.flipped = Some(n);
        Some(Edit { replaced, insert: text(&self.strokes[start..]), to })
    }

    /// Takes over a selection that was just replaced by `text`, so that it can be flipped back.
    /// Does nothing when Backspace might not remove `text` one character at a time.
    pub fn adopt(&mut self, text: &str, layout: LayoutId) {
        self.clear();
        let simple = |c: char| !c.is_control() && (c as u32) < 0x1_0000;
        if text.chars().count() > MAX || !text.chars().all(simple) {
            return;
        }
        self.strokes = text
            .chars()
            .map(|c| match layout.key_of(c) {
                Some((pos, shift)) => Stroke::Key { pos, shift, caps: false, layout },
                None => Stroke::Literal(c),
            })
            .collect();
        self.flipped = Some(self.strokes.len());
    }
}
