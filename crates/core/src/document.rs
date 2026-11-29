use serde::{Deserialize, Serialize};

use crate::drawing::{
    DrawingBoxItem, DrawingBoxShape, DrawingBoxShapeKind, DrawingItem, DrawingKind, StrokeDash,
};
use crate::plotter::{PlotFunctionSlot, PlotterItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryMode {
    Math,
    Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EquationItem {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub source: String,
    pub mode: EntryMode,
    pub font_size: f32,
    pub box_border: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DocumentItem {
    Equation(EquationItem),
    Drawing(DrawingItem),
    Plotter(PlotterItem),
    DrawingBox(DrawingBoxItem),
}

impl DocumentItem {
    pub fn id(&self) -> u64 {
        match self {
            Self::Equation(e) => e.id,
            Self::Drawing(d) => d.id,
            Self::Plotter(p) => p.id,
            Self::DrawingBox(b) => b.id,
        }
    }

    pub fn position(&self) -> (f32, f32) {
        match self {
            Self::Equation(e) => (e.x, e.y),
            Self::Drawing(d) => (d.x, d.y),
            Self::Plotter(p) => (p.x, p.y),
            Self::DrawingBox(b) => (b.x, b.y),
        }
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        match self {
            Self::Equation(e) => {
                e.x = (e.x + dx).max(0.0);
                e.y = (e.y + dy).max(0.0);
            }
            Self::Drawing(d) => {
                d.x = (d.x + dx).max(0.0);
                d.y = (d.y + dy).max(0.0);
            }
            Self::Plotter(p) => {
                p.x = (p.x + dx).max(0.0);
                p.y = (p.y + dy).max(0.0);
            }
            Self::DrawingBox(b) => {
                b.x = (b.x + dx).max(0.0);
                b.y = (b.y + dy).max(0.0);
            }
        }
    }

    pub fn set_position(&mut self, x: f32, y: f32) {
        match self {
            Self::Equation(e) => {
                e.x = x.max(0.0);
                e.y = y.max(0.0);
            }
            Self::Drawing(d) => {
                d.x = x.max(0.0);
                d.y = y.max(0.0);
            }
            Self::Plotter(p) => {
                p.x = x.max(0.0);
                p.y = y.max(0.0);
            }
            Self::DrawingBox(b) => {
                b.x = x.max(0.0);
                b.y = y.max(0.0);
            }
        }
    }

    pub fn with_new_id(&self, new_id: u64) -> Self {
        let mut cloned = self.clone();
        match &mut cloned {
            Self::Equation(e) => e.id = new_id,
            Self::Drawing(d) => d.id = new_id,
            Self::Plotter(p) => p.id = new_id,
            Self::DrawingBox(b) => b.id = new_id,
        }
        cloned
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteDocument {
    pub title: String,
    pub page_width: f32,
    pub page_height: f32,
    pub items: Vec<DocumentItem>,
    next_id: u64,
}

impl Default for NoteDocument {
    fn default() -> Self {
        Self {
            title: String::from("Untitled"),
            page_width: 960.0,
            page_height: 1200.0,
            items: Vec::new(),
            next_id: 1,
        }
    }
}

impl NoteDocument {
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_equation(
        &mut self,
        x: f32,
        y: f32,
        source: String,
        mode: EntryMode,
        font_size: f32,
    ) -> u64 {
        let id = self.alloc_id();
        self.items.push(DocumentItem::Equation(EquationItem {
            id,
            x,
            y,
            source,
            mode,
            font_size,
            box_border: false,
        }));
        id
    }

    pub fn add_drawing(&mut self, mut drawing: DrawingItem) -> u64 {
        let id = self.alloc_id();
        drawing.id = id;
        self.items.push(DocumentItem::Drawing(drawing));
        id
    }

    pub fn add_plotter(&mut self, mut plotter: PlotterItem) -> u64 {
        let id = self.alloc_id();
        plotter.id = id;
        self.items.push(DocumentItem::Plotter(plotter));
        id
    }

    pub fn add_drawing_box(&mut self, mut box_item: DrawingBoxItem) -> u64 {
        let id = self.alloc_id();
        box_item.id = id;
        self.items.push(DocumentItem::DrawingBox(box_item));
        id
    }

    pub fn welcome_demo() -> Self {
        let mut doc = Self::default();
        doc.add_equation(
            56.0,
            38.0,
            String::from("Mathematical Scratchpad — Click anywhere to write equations, draw, or plot."),
            EntryMode::Text,
            17.0,
        );
        doc.add_equation(
            76.0,
            98.0,
            String::from("\\sum_{i=1}^{n} i = \\frac{n\\cdot(n+1)}{2} = \\frac{n^2+n}{2}"),
            EntryMode::Math,
            23.0,
        );
        doc.add_equation(
            56.0,
            210.0,
            String::from("Right-click any equation for symbolic simplify, derivative, or solve:"),
            EntryMode::Text,
            16.0,
        );
        doc.add_equation(
            76.0,
            246.0,
            String::from("x^2 - 5x + 6 = 0"),
            EntryMode::Math,
            22.0,
        );

        let plotter = PlotterItem {
            id: 0,
            x: 72.0,
            y: 310.0,
            width: 390.0,
            height: 250.0,
            functions: [
                PlotFunctionSlot {
                    expr: String::from("x^2"),
                    color: [17, 24, 39],
                    visible: true,
                },
                PlotFunctionSlot {
                    expr: String::new(),
                    color: [22, 163, 74],
                    visible: true,
                },
                PlotFunctionSlot {
                    expr: String::new(),
                    color: [220, 38, 38],
                    visible: true,
                },
            ],
            x_min: -50.0,
            x_max: 50.0,
            y_min: -500.0,
            y_max: 2100.0,
            x_log: false,
            y_log: false,
            show_analysis: true,
        };
        doc.add_plotter(plotter);

        doc.add_drawing(DrawingItem {
            id: 0,
            kind: DrawingKind::Arrow,
            x: 390.0,
            y: 145.0,
            width: 170.0,
            height: 180.0,
            points: vec![(170.0, 180.0), (0.0, 0.0)],
            color: [17, 24, 39],
            stroke_width: 1.8,
            dash: StrokeDash::Solid,
        });

        let eq_note_id = doc.add_equation(
            568.0,
            326.0,
            String::from("Arithmetic progression sum\nformula for 1 + 2 + ... + n"),
            EntryMode::Text,
            16.0,
        );
        if let Some(DocumentItem::Equation(eq)) = doc.items.iter_mut().find(|i| i.id() == eq_note_id) {
            eq.box_border = true;
        }

        doc.add_drawing_box(DrawingBoxItem {
            id: 0,
            x: 568.0,
            y: 420.0,
            width: 280.0,
            height: 170.0,
            origin_x: 120.0,
            origin_y: 100.0,
            unit_scale: 18.0,
            command_text: String::from("vline 4, 35; blue; medium; rect 0,0,3,2; red"),
            shapes: vec![
                DrawingBoxShape {
                    kind: DrawingBoxShapeKind::Arrow,
                    x1: 0.0,
                    y1: 0.0,
                    x2: 3.27,
                    y2: 2.29,
                    color: [37, 99, 235],
                    stroke_width: 2.2,
                    dash: StrokeDash::Solid,
                },
                DrawingBoxShape {
                    kind: DrawingBoxShapeKind::Rect,
                    x1: 0.0,
                    y1: 0.0,
                    x2: 3.0,
                    y2: 2.0,
                    color: [220, 38, 38],
                    stroke_width: 1.5,
                    dash: StrokeDash::Solid,
                },
            ],
        });

        doc
    }
}
