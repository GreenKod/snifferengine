// Taffy node/style construction is an internal layout invariant: an invalid
// style or missing node is a programming error, and the layout pass cannot
// produce geometry without aborting. Keep those panics local and documented.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::text::{DEFAULT_FONT, TextMeasurer};
use crate::types::Element;
use crate::{Point, Rect, Size};
use taffy::prelude::*;

pub type LayoutChildren = Vec<LayoutNode>;

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutNode {
    pub node_id: usize,
    pub widget_id: Option<u64>,
    pub rect: Rect,
    pub children: LayoutChildren,
}

impl LayoutNode {
    #[must_use]
    pub const fn new(node_id: usize, widget_id: Option<u64>, rect: Rect) -> Self {
        Self {
            node_id,
            widget_id,
            rect,
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn hit_test(&self, point: Point) -> Option<usize> {
        for (i, child) in self.children.iter().enumerate() {
            if child.rect.contains(point) {
                return Some(i);
            }
        }
        None
    }

    /// Finds the layout rect of a widget by its FNV-1a widget ID.
    #[must_use]
    pub fn find_rect_by_widget_id(&self, target_widget_id: u64) -> Option<Rect> {
        if self.widget_id == Some(target_widget_id) {
            return Some(self.rect);
        }
        for child in &self.children {
            if let Some(r) = child.find_rect_by_widget_id(target_widget_id) {
                return Some(r);
            }
        }
        None
    }

    /// Finds a reference to a child node by its FNV-1a widget ID.
    #[must_use]
    pub fn find_node_by_widget_id(&self, target_widget_id: u64) -> Option<&Self> {
        if self.widget_id == Some(target_widget_id) {
            return Some(self);
        }
        for child in &self.children {
            if let Some(node) = child.find_node_by_widget_id(target_widget_id) {
                return Some(node);
            }
        }
        None
    }

    /// Deep hit-test returning the deepest matching node's widget ID and rect.
    #[must_use]
    pub fn hit_test_deep(&self, point: Point) -> Option<(u64, Rect)> {
        if !self.rect.contains(point) {
            return None;
        }
        for child in self.children.iter().rev() {
            if let Some(hit) = child.hit_test_deep(point) {
                return Some(hit);
            }
        }
        self.widget_id.map(|wid| (wid, self.rect))
    }

    /// Returns the total number of nodes in this subtree including self.
    #[must_use]
    pub fn count_nodes(&self) -> usize {
        1 + self.children.iter().map(Self::count_nodes).sum::<usize>()
    }

    /// Returns the maximum depth of the layout subtree.
    #[must_use]
    pub fn max_depth(&self) -> usize {
        1 + self.children.iter().map(Self::max_depth).max().unwrap_or(0)
    }
}

/// Recursively collects layout bounds for all named elements into a map.
#[allow(clippy::implicit_hasher)]
pub fn collect_layout_rects<'a, S: std::hash::BuildHasher>(
    element: &'a Element,
    node: &'a LayoutNode,
    map: &mut std::collections::HashMap<&'a str, Rect, S>,
) {
    if let Some(id) = element.id() {
        map.insert(id, node.rect);
    }
    if let Element::Container { children, .. }
    | Element::ScrollView { children, .. }
    | Element::SharedView { children, .. } = element
    {
        for (child_el, child_node) in children.iter().zip(&node.children) {
            collect_layout_rects(child_el, child_node, map);
        }
    }
}

#[allow(clippy::too_many_lines)]
fn build_taffy_tree(
    taffy: &mut TaffyTree,
    element: &Element,
    measurer: &TextMeasurer,
    vmin_px: f32,
) -> NodeId {
    let mut style: Style = Style::default();
    let el_style = element.style();

    style.display = el_style.display.into();
    style.position = el_style.position.into();
    style.inset = taffy::geometry::Rect {
        left: el_style.left.into(),
        right: el_style.right.into(),
        top: el_style.top.into(),
        bottom: el_style.bottom.into(),
    };

    style.flex_direction = el_style.flex_direction.into();
    style.flex_wrap = el_style.flex_wrap.into();
    style.justify_content = el_style.justify_content.into();
    style.align_items = el_style.align_items.into();
    style.align_content = el_style.align_content.into();

    style.flex_grow = el_style.flex_grow;
    style.flex_shrink = el_style.flex_shrink;
    style.flex_basis = el_style.flex_basis.into();

    style.size = taffy::geometry::Size {
        width: el_style.width.into(),
        height: el_style.height.into(),
    };

    style.min_size = taffy::geometry::Size {
        width: el_style.min_width.into(),
        height: el_style.min_height.into(),
    };

    style.max_size = taffy::geometry::Size {
        width: el_style.max_width.into(),
        height: el_style.max_height.into(),
    };
    style.padding = el_style.padding.into();
    style.margin = el_style.margin.into();
    let col_gap = if el_style.column_gap > 0.0 {
        el_style.column_gap
    } else {
        el_style.gap
    };
    let row_gap = if el_style.row_gap > 0.0 {
        el_style.row_gap
    } else {
        el_style.gap
    };
    style.gap = taffy::geometry::Size {
        width: LengthPercentage::length(col_gap),
        height: LengthPercentage::length(row_gap),
    };

    // Disable shrinking so items in ScrollView retain their specified height
    // UNLESS the user explicitly sets flex_shrink (e.g. not 0.0)
    // Wait, the default is 0.0 anyway. Let's just rely on the mapped flex_shrink above.

    if let Element::ScrollView { .. } = element {
        // Instruct Taffy that this container is scrollable and should not constrain its content
        style.overflow = taffy::geometry::Point {
            x: taffy::style::Overflow::Scroll,
            y: taffy::style::Overflow::Scroll,
        };
    } else if el_style.overflow_hidden {
        style.overflow = taffy::geometry::Point {
            x: taffy::style::Overflow::Hidden,
            y: taffy::style::Overflow::Hidden,
        };
    }

    match element {
        Element::Container { children, .. }
        | Element::ScrollView { children, .. }
        | Element::SharedView { children, .. } => {
            let mut child_nodes = Vec::with_capacity(children.len());
            for c in children {
                child_nodes.push(build_taffy_tree(taffy, c, measurer, vmin_px));
            }
            taffy.new_with_children(style, &child_nodes).unwrap()
        }
        Element::Label { text, .. } => {
            let (w, h) = measurer.measure(text, el_style.text_size);
            if el_style.width == crate::style::Dimension::Auto {
                style.size.width =
                    Dimension::length(w + el_style.padding.left + el_style.padding.right);
            }
            if el_style.height == crate::style::Dimension::Auto {
                style.size.height =
                    Dimension::length(h + el_style.padding.top + el_style.padding.bottom);
            }
            taffy.new_leaf(style).unwrap()
        }
        Element::TextInput {
            value,
            focused,
            placeholder,
            ..
        } => {
            let display_text = if *focused {
                format!("{value}_")
            } else if value.is_empty() {
                placeholder.as_deref().unwrap_or("").to_string()
            } else {
                value.clone()
            };
            let (w, h) = measurer.measure(&display_text, el_style.text_size);
            if el_style.width == crate::style::Dimension::Auto {
                style.size.width =
                    Dimension::length(w + el_style.padding.left + el_style.padding.right);
            }
            if el_style.height == crate::style::Dimension::Auto {
                let h_clamped = h.max(el_style.text_size * 1.5);
                style.size.height =
                    Dimension::length(h_clamped + el_style.padding.top + el_style.padding.bottom);
            }
            // TextInput must never collapse its height, but allow flex_grow/flex_shrink for width
            if style.min_size.height == taffy::LengthPercentageAuto::auto() {
                // Mirror the effective height as the minimum so flex siblings
                // cannot squeeze the input below it. Taffy 0.16 keeps min_size
                // in LengthPercentageAuto (not Dimension), so mirror from the
                // engine's own declaration instead of reading taffy back.
                style.min_size.height = match el_style.height {
                    crate::style::Dimension::Pixels(px) => taffy::LengthPercentageAuto::length(px),
                    crate::style::Dimension::Percent(pct) => {
                        taffy::LengthPercentageAuto::percent(pct)
                    }
                    crate::style::Dimension::Auto => {
                        // Measured content height (clamped) plus vertical padding,
                        // identical to the size.height derived above.
                        let floor = h.max(el_style.text_size * 1.5)
                            + el_style.padding.top
                            + el_style.padding.bottom;
                        taffy::LengthPercentageAuto::length(floor)
                    }
                };
            }
            // Use Visible overflow so Taffy does not try to constrain content size.
            // draw.rs pushes its own clip rect, so GPU clipping is handled there.
            style.overflow = taffy::geometry::Point {
                x: taffy::style::Overflow::Visible,
                y: taffy::style::Overflow::Visible,
            };
            taffy.new_leaf(style).unwrap()
        }
        Element::Image { .. } => {
            if el_style.width == crate::style::Dimension::Auto {
                style.size.width = Dimension::length(100.0);
            }
            if el_style.height == crate::style::Dimension::Auto {
                style.size.height = Dimension::length(100.0);
            }
            taffy.new_leaf(style).unwrap()
        }
        Element::Checkbox { .. } => {
            if el_style.width == crate::style::Dimension::Auto {
                style.size.width = Dimension::length(24.0);
            }
            if el_style.height == crate::style::Dimension::Auto {
                style.size.height = Dimension::length(24.0);
            }
            taffy.new_leaf(style).unwrap()
        }
        Element::Slider { .. } | Element::ProgressBar { .. } => {
            if el_style.width == crate::style::Dimension::Auto {
                style.size.width = Dimension::length(100.0);
            }
            if el_style.height == crate::style::Dimension::Auto {
                style.size.height = Dimension::length(24.0);
            }
            taffy.new_leaf(style).unwrap()
        }
        Element::PageIndicator {
            page_count,
            orientation,
            ..
        } => {
            if page_count.is_some_and(|count| count > 0) {
                // Intrinsic size for the auto-sized cross axis: the largest
                // interpolated dot pill (3.6 vmin), mirroring the footprint
                // the legacy placeholder-dot children used to give a container.
                let cross_extent = 3.6 * vmin_px;
                match orientation {
                    crate::types::PageIndicatorOrientation::Vertical
                        if el_style.width == crate::style::Dimension::Auto =>
                    {
                        style.size.width = Dimension::length(cross_extent);
                    }
                    crate::types::PageIndicatorOrientation::Horizontal
                        if el_style.height == crate::style::Dimension::Auto =>
                    {
                        style.size.height = Dimension::length(cross_extent);
                    }
                    _ => {}
                }
            }
            taffy.new_leaf(style).unwrap()
        }
    }
}

fn resolve_layout(
    taffy: &TaffyTree,
    node: NodeId,
    element: &Element,
    parent_x: f32,
    parent_y: f32,
) -> LayoutNode {
    let layout = taffy.layout(node).unwrap();

    let abs_x = parent_x + layout.location.x;
    let abs_y = parent_y + layout.location.y;
    let rect = Rect::new(abs_x, abs_y, layout.size.width, layout.size.height);

    let children = match element {
        Element::Container {
            children: el_children,
            ..
        }
        | Element::ScrollView {
            children: el_children,
            ..
        }
        | Element::SharedView {
            children: el_children,
            ..
        } => {
            let mut children = Vec::with_capacity(el_children.len());
            for (i, child_el) in el_children.iter().enumerate() {
                if let Ok(child_node) = taffy.child_at_index(node, i) {
                    children.push(resolve_layout(taffy, child_node, child_el, abs_x, abs_y));
                }
            }
            children
        }
        _ => Vec::new(),
    };

    let widget_id = element
        .id()
        .map(|id_str| crate::ui::widget::fnv1a(id_str.as_bytes()));

    LayoutNode {
        node_id: usize::from(node),
        widget_id,
        rect,
        children,
    }
}

use std::cell::RefCell;
use std::sync::LazyLock;

pub static GLOBAL_TEXT_MEASURER: LazyLock<TextMeasurer<'static>> = LazyLock::new(|| {
    TextMeasurer::new(DEFAULT_FONT).expect("Failed to load default font for measuring")
});

thread_local! {
    static THREAD_TAFFY: RefCell<TaffyTree> = RefCell::new(TaffyTree::new());
}

/// Calculates the layout for the entire UI tree using a caller-provided reusable `TaffyTree` buffer.
///
/// Pre-clears the tree to guarantee a clean state and clears it upon completion to retain allocated capacity
/// without leaking styles or nodes across calls.
#[must_use]
pub fn calculate_layout_with_taffy(
    taffy: &mut TaffyTree,
    element: &Element,
    parent_size: Size,
    x_offset: f32,
    y_offset: f32,
) -> LayoutNode {
    taffy.clear();
    // Screen-relative vmin used for declarative component intrinsic sizing.
    let vmin_px = parent_size.width.min(parent_size.height) / 100.0;
    let root = build_taffy_tree(taffy, element, &GLOBAL_TEXT_MEASURER, vmin_px);

    // Create an invisible root style to enforce parent size
    let root_style = Style {
        size: taffy::geometry::Size {
            width: Dimension::length(parent_size.width),
            height: Dimension::length(parent_size.height),
        },
        ..Default::default()
    };
    let wrapper = taffy.new_with_children(root_style, &[root]).unwrap();

    taffy
        .compute_layout(
            wrapper,
            taffy::geometry::Size {
                width: AvailableSpace::Definite(parent_size.width),
                height: AvailableSpace::Definite(parent_size.height),
            },
        )
        .unwrap();

    // Skip the wrapper node and just resolve the root
    let result = resolve_layout(taffy, root, element, x_offset, y_offset);
    taffy.clear();
    result
}

/// Calculates the layout for the entire UI tree using a persistent thread-local `TaffyTree` buffer.
///
/// # Panics
///
/// Panics if the default font cannot be loaded for measuring text.
#[must_use]
pub fn calculate_layout(
    element: &Element,
    parent_size: Size,
    x_offset: f32,
    y_offset: f32,
) -> LayoutNode {
    THREAD_TAFFY.with_borrow_mut(|taffy| {
        calculate_layout_with_taffy(taffy, element, parent_size, x_offset, y_offset)
    })
}
