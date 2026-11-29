pub mod ast;
pub mod document;
pub mod drawing;
pub mod layout;
pub mod mom_xml;
pub mod plotter;
pub mod shortcuts;
pub mod symbolic;

pub use ast::{BigOpKind, ExprNode};
pub use document::{DocumentItem, EntryMode, EquationItem, NoteDocument};
pub use drawing::{
    parse_drawing_box_commands, DrawingBoxItem, DrawingBoxShape, DrawingBoxShapeKind, DrawingItem,
    DrawingKind, StrokeDash,
};
pub use layout::{layout_expr, DrawPrimitive, LayoutBox, MockFixedTextMeasure, Size, TextMeasure};
pub use mom_xml::{read_mom_xml, write_mom_xml, MomError};
pub use plotter::{
    auto_y_bounds, eval_expr, extract_plottable_rhs, format_axis_tick, sample_plotter,
    AnalysisPoint, PlotFunctionSlot, PlotSampleResult, PlotterItem,
};
pub use shortcuts::{apply_typing_shortcuts, parse_math_source, ShortcutResult};
pub use symbolic::{propose_symbolic_actions, SymbolicProposal};
