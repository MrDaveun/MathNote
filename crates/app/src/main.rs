mod drawing_renderer;
mod plotter_widget;
mod renderer;
mod text_measure;

use eframe::egui;
use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};
use mathnote_core::{
    apply_typing_shortcuts, extract_plottable_rhs, layout_expr, parse_math_source,
    propose_symbolic_actions, read_mom_xml, write_mom_xml, DocumentItem, DrawingBoxItem,
    DrawingBoxShape, DrawingBoxShapeKind, DrawingItem, DrawingKind, EntryMode, EquationItem,
    NoteDocument, PlotterItem, StrokeDash,
};
use rfd::FileDialog;

use drawing_renderer::{paint_drawing_item, show_drawing_box_widget};
use plotter_widget::show_plotter_widget;
use renderer::paint_layout_box;
use text_measure::EguiTextMeasure;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MathNote")
            .with_inner_size([1180.0, 780.0]),
        ..Default::default()
    };

    eframe::run_native(
        "MathNote",
        options,
        Box::new(|_cc| Ok(Box::new(MathNoteApp::new()))),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTool {
    Pointer,
    Line,
    Freehand,
    Arrow,
    Ellipse,
    Rect,
    Eraser,
}

struct ActiveEditor {
    item_id: Option<u64>,
    x: f32,
    y: f32,
    source: String,
    mode: EntryMode,
    font_size: f32,
    box_border: bool,
}

struct DraftDrawing {
    kind: DrawingKind,
    start: Pos2,
    points: Vec<Pos2>,
}

enum DeferredAction {
    Select(u64),
    Delete(u64),
    EditEquation(EquationItem),
    Carry(DocumentItem),
    CarrySource(String),
    InsertBelow { x: f32, y: f32, source: String, font_size: f32 },
    ToggleBorder(u64),
    SendToPlotter(String, f32, f32),
    DropCarriedToPlotter { plotter_id: u64, slot_idx: usize },
    DragMove(u64, Vec2),
}

struct MathNoteApp {
    doc: NoteDocument,
    undo_stack: Vec<NoteDocument>,
    tool: ActiveTool,
    mode: EntryMode,
    show_grid: bool,
    snap_to_grid: bool,
    symbolic_enabled: bool,
    presentation_mode: bool,
    zoom: f32,
    draw_color: [u8; 3],
    stroke_width: f32,
    selected_id: Option<u64>,
    clipboard: Option<DocumentItem>,
    carried: Option<DocumentItem>,
    editor: Option<ActiveEditor>,
    draft_drawing: Option<DraftDrawing>,
    editing_plot_slot: Option<(u64, usize)>,
    open_drawbox_cmd: Option<u64>,
    show_help: bool,
    status_message: String,
}

impl MathNoteApp {
    fn new() -> Self {
        Self {
            doc: NoteDocument::welcome_demo(),
            undo_stack: Vec::new(),
            tool: ActiveTool::Pointer,
            mode: EntryMode::Math,
            show_grid: true,
            snap_to_grid: false,
            symbolic_enabled: true,
            presentation_mode: false,
            zoom: 1.0,
            draw_color: [17, 24, 39],
            stroke_width: 1.8,
            selected_id: None,
            clipboard: None,
            carried: None,
            editor: None,
            draft_drawing: None,
            editing_plot_slot: None,
            open_drawbox_cmd: None,
            show_help: false,
            status_message: String::from("Ready"),
        }
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 40 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.doc.clone());
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.doc = prev;
            self.selected_id = None;
            self.editor = None;
        }
    }

    fn snap_val(&self, v: f32) -> f32 {
        if self.snap_to_grid {
            (v / 16.0).round() * 16.0
        } else {
            v.round()
        }
    }

    fn insert_template(&mut self, snippet: &str) {
        if let Some(ref mut ed) = self.editor {
            ed.source.push_str(snippet);
            ed.mode = EntryMode::Math;
        } else {
            self.mode = EntryMode::Math;
            self.tool = ActiveTool::Pointer;
            self.editor = Some(ActiveEditor {
                item_id: None,
                x: 90.0,
                y: 260.0,
                source: snippet.to_string(),
                mode: EntryMode::Math,
                font_size: 22.0,
                box_border: false,
            });
        }
    }

    fn commit_editor(&mut self) {
        let Some(ed) = self.editor.take() else {
            return;
        };
        let trimmed = ed.source.trim();
        if trimmed.is_empty() {
            if let Some(id) = ed.item_id {
                self.push_undo();
                self.doc.items.retain(|it| it.id() != id);
            }
            return;
        }

        self.push_undo();
        if let Some(id) = ed.item_id {
            if let Some(DocumentItem::Equation(existing)) =
                self.doc.items.iter_mut().find(|it| it.id() == id)
            {
                existing.source = ed.source;
                existing.mode = ed.mode;
                existing.font_size = ed.font_size;
                existing.box_border = ed.box_border;
                self.selected_id = Some(id);
            }
        } else {
            let id = self
                .doc
                .add_equation(ed.x, ed.y, ed.source, ed.mode, ed.font_size);
            self.selected_id = Some(id);
        }
    }

    fn open_mom_dialog(&mut self) {
        if let Some(path) = FileDialog::new()
            .add_filter("MathNote XML", &["mom", "xml"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(xml) => match read_mom_xml(&xml) {
                    Ok(loaded) => {
                        self.push_undo();
                        self.doc = loaded;
                        self.selected_id = None;
                        self.editor = None;
                        self.status_message = format!("Opened {}", path.display());
                    }
                    Err(err) => {
                        self.status_message = format!("Parse error: {err}");
                    }
                },
                Err(err) => {
                    self.status_message = format!("Read error: {err}");
                }
            }
        }
    }

    fn save_mom_dialog(&mut self) {
        if let Some(path) = FileDialog::new()
            .add_filter("MathNote XML", &["mom"])
            .set_file_name("note.mom")
            .save_file()
        {
            match write_mom_xml(&self.doc) {
                Ok(xml) => match std::fs::write(&path, xml) {
                    Ok(()) => {
                        self.status_message = format!("Saved {}", path.display());
                    }
                    Err(err) => {
                        self.status_message = format!("Write error: {err}");
                    }
                },
                Err(err) => {
                    self.status_message = format!("Serialize error: {err}");
                }
            }
        }
    }

    fn insert_new_plotter(&mut self) {
        self.push_undo();
        let p = PlotterItem::new_default(0, 120.0, 260.0);
        let id = self.doc.add_plotter(p);
        self.selected_id = Some(id);
        self.tool = ActiveTool::Pointer;
    }

    fn insert_new_drawing_box(&mut self) {
        self.push_undo();
        let db = DrawingBoxItem {
            id: 0,
            x: 160.0,
            y: 280.0,
            width: 300.0,
            height: 200.0,
            origin_x: 150.0,
            origin_y: 100.0,
            unit_scale: 20.0,
            command_text: String::from("vline 4, 30; blue; medium"),
            shapes: vec![DrawingBoxShape {
                kind: DrawingBoxShapeKind::Arrow,
                x1: 0.0,
                y1: 0.0,
                x2: 3.46,
                y2: 2.0,
                color: [37, 99, 235],
                stroke_width: 2.2,
                dash: StrokeDash::Solid,
            }],
        };
        let id = self.doc.add_drawing_box(db);
        self.selected_id = Some(id);
        self.tool = ActiveTool::Pointer;
    }

    fn apply_deferred(&mut self, actions: Vec<DeferredAction>) {
        for action in actions {
            match action {
                DeferredAction::Select(id) => {
                    self.selected_id = Some(id);
                }
                DeferredAction::Delete(id) => {
                    self.push_undo();
                    self.doc.items.retain(|it| it.id() != id);
                    if self.selected_id == Some(id) {
                        self.selected_id = None;
                    }
                }
                DeferredAction::EditEquation(eq) => {
                    self.mode = eq.mode;
                    self.editor = Some(ActiveEditor {
                        item_id: Some(eq.id),
                        x: eq.x,
                        y: eq.y,
                        source: eq.source,
                        mode: eq.mode,
                        font_size: eq.font_size,
                        box_border: eq.box_border,
                    });
                }
                DeferredAction::Carry(item) => {
                    self.carried = Some(item);
                }
                DeferredAction::CarrySource(source) => {
                    self.carried = Some(DocumentItem::Equation(EquationItem {
                        id: 0,
                        x: 0.0,
                        y: 0.0,
                        source,
                        mode: EntryMode::Math,
                        font_size: 21.0,
                        box_border: false,
                    }));
                }
                DeferredAction::InsertBelow {
                    x,
                    y,
                    source,
                    font_size,
                } => {
                    self.push_undo();
                    let id = self.doc.add_equation(x, y, source, EntryMode::Math, font_size);
                    self.selected_id = Some(id);
                }
                DeferredAction::ToggleBorder(id) => {
                    self.push_undo();
                    if let Some(DocumentItem::Equation(eq)) =
                        self.doc.items.iter_mut().find(|it| it.id() == id)
                    {
                        eq.box_border = !eq.box_border;
                    }
                }
                DeferredAction::SendToPlotter(source, x, y) => {
                    let expr = extract_plottable_rhs(&source);
                    self.push_undo();
                    if let Some(DocumentItem::Plotter(p)) = self
                        .doc
                        .items
                        .iter_mut()
                        .find(|it| matches!(it, DocumentItem::Plotter(_)))
                    {
                        let slot = p
                            .functions
                            .iter()
                            .position(|f| f.expr.trim().is_empty())
                            .unwrap_or(0);
                        p.functions[slot].expr = expr;
                        p.functions[slot].visible = true;
                    } else {
                        let mut p = PlotterItem::new_default(0, x, y + 60.0);
                        p.functions[0].expr = expr;
                        let id = self.doc.add_plotter(p);
                        self.selected_id = Some(id);
                    }
                }
                DeferredAction::DropCarriedToPlotter {
                    plotter_id,
                    slot_idx,
                } => {
                    if let Some(DocumentItem::Equation(eq)) = self.carried.take() {
                        let expr = extract_plottable_rhs(&eq.source);
                        self.push_undo();
                        if let Some(DocumentItem::Plotter(p)) =
                            self.doc.items.iter_mut().find(|it| it.id() == plotter_id)
                        {
                            if slot_idx < 3 {
                                p.functions[slot_idx].expr = expr;
                                p.functions[slot_idx].visible = true;
                            }
                        }
                    }
                }
                DeferredAction::DragMove(id, delta) => {
                    if let Some(it) = self.doc.items.iter_mut().find(|i| i.id() == id) {
                        it.translate(delta.x, delta.y);
                    }
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                if self.carried.is_some() {
                    self.carried = None;
                } else if self.tool != ActiveTool::Pointer {
                    self.tool = ActiveTool::Pointer;
                } else if self.presentation_mode {
                    self.presentation_mode = false;
                }
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Z) {
                self.undo();
            }
            if i.modifiers.command && i.key_pressed(egui::Key::C) {
                if let Some(id) = self.selected_id {
                    self.clipboard = self.doc.items.iter().find(|it| it.id() == id).cloned();
                }
            }
            if i.modifiers.command && i.key_pressed(egui::Key::X) {
                if let Some(id) = self.selected_id {
                    self.clipboard = self.doc.items.iter().find(|it| it.id() == id).cloned();
                    self.push_undo();
                    self.doc.items.retain(|it| it.id() != id);
                    self.selected_id = None;
                }
            }
            if i.modifiers.command && i.key_pressed(egui::Key::V) {
                if let Some(clip) = self.clipboard.clone() {
                    self.push_undo();
                    let new_id = self.doc.alloc_id();
                    let mut pasted = clip.with_new_id(new_id);
                    pasted.translate(24.0, 24.0);
                    self.doc.items.push(pasted);
                    self.selected_id = Some(new_id);
                }
            }
            if (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
                && self.editor.is_none()
            {
                if let Some(id) = self.selected_id.take() {
                    self.push_undo();
                    self.doc.items.retain(|it| it.id() != id);
                }
            }
        });
    }
}

impl eframe::App for MathNoteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_shortcuts(ctx);

        if !self.presentation_mode {
            egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        if ui.button("New Blank Sheet").clicked() {
                            self.push_undo();
                            self.doc = NoteDocument::default();
                            self.selected_id = None;
                            ui.close_menu();
                        }
                        if ui.button("Load Welcome Demo").clicked() {
                            self.push_undo();
                            self.doc = NoteDocument::welcome_demo();
                            self.selected_id = None;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Open (.mom)...").clicked() {
                            ui.close_menu();
                            self.open_mom_dialog();
                        }
                        if ui.button("Save (.mom)...").clicked() {
                            ui.close_menu();
                            self.save_mom_dialog();
                        }
                    });

                    ui.menu_button("Edit", |ui| {
                        if ui
                            .add_enabled(!self.undo_stack.is_empty(), egui::Button::new("Undo"))
                            .clicked()
                        {
                            self.undo();
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(self.selected_id.is_some(), egui::Button::new("Copy"))
                            .clicked()
                        {
                            if let Some(id) = self.selected_id {
                                self.clipboard =
                                    self.doc.items.iter().find(|it| it.id() == id).cloned();
                            }
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(self.clipboard.is_some(), egui::Button::new("Paste"))
                            .clicked()
                        {
                            if let Some(clip) = self.clipboard.clone() {
                                self.push_undo();
                                let new_id = self.doc.alloc_id();
                                let mut pasted = clip.with_new_id(new_id);
                                pasted.translate(24.0, 24.0);
                                self.doc.items.push(pasted);
                                self.selected_id = Some(new_id);
                            }
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("View", |ui| {
                        if ui.button("Zoom 100%").clicked() {
                            self.zoom = 1.0;
                            ui.close_menu();
                        }
                        if ui.button("Zoom 120%").clicked() {
                            self.zoom = 1.2;
                            ui.close_menu();
                        }
                        ui.checkbox(&mut self.show_grid, "Show Green Grid");
                        ui.checkbox(&mut self.presentation_mode, "Presentation Mode");
                    });

                    ui.menu_button("Options", |ui| {
                        ui.checkbox(&mut self.symbolic_enabled, "Symbolic Computation");
                        ui.checkbox(&mut self.snap_to_grid, "Snap to Grid");
                    });

                    ui.menu_button("Help", |ui| {
                        if ui.button("Shortcuts & About").clicked() {
                            self.show_help = true;
                            ui.close_menu();
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small(&self.status_message);
                    });
                });
            });

            egui::TopBottomPanel::top("top_toolbar").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Open").clicked() {
                        self.open_mom_dialog();
                    }
                    if ui.button("Save").clicked() {
                        self.save_mom_dialog();
                    }
                    if ui
                        .add_enabled(!self.undo_stack.is_empty(), egui::Button::new("Undo"))
                        .clicked()
                    {
                        self.undo();
                    }
                    ui.separator();
                    ui.selectable_value(&mut self.tool, ActiveTool::Pointer, "Pointer");
                    ui.selectable_value(&mut self.tool, ActiveTool::Line, "Line");
                    ui.selectable_value(&mut self.tool, ActiveTool::Freehand, "Free");
                    ui.selectable_value(&mut self.tool, ActiveTool::Arrow, "Arrow");
                    ui.selectable_value(&mut self.tool, ActiveTool::Ellipse, "Ellip.");
                    ui.selectable_value(&mut self.tool, ActiveTool::Rect, "Rect");
                    ui.selectable_value(&mut self.tool, ActiveTool::Eraser, "Eraser");
                    ui.separator();
                    if ui.button("+ Plotter").clicked() {
                        self.insert_new_plotter();
                    }
                    if ui.button("+ DrawBox").clicked() {
                        self.insert_new_drawing_box();
                    }
                    ui.separator();
                    if ui.button("1:1").clicked() {
                        self.zoom = 1.0;
                    }
                    ui.checkbox(&mut self.show_grid, "Grid");
                    if ui.button("Present.").clicked() {
                        self.presentation_mode = true;
                    }
                });
            });

            egui::SidePanel::left("symbol_toolbox")
                .exact_width(88.0)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.mode, EntryMode::Text, "U");
                        ui.selectable_value(&mut self.mode, EntryMode::Math, "M");
                    });
                    ui.separator();
                    let buttons = [
                        ("+", " + "),
                        ("=", " = "),
                        ("±", " ± "),
                        ("·", " · "),
                        ("√", "\\sqrt{}"),
                        ("a/b", "\\frac{}{}"),
                        ("( )", "()"),
                        ("[ ]", "[]"),
                        ("∑", "\\sum_{i=1}^{n} "),
                        ("∫", "\\int_{a}^{b} "),
                        ("α", "α"),
                        ("π", "π"),
                        ("θ", "θ"),
                        ("∞", "∞"),
                        ("xⁿ", "^{}"),
                        ("xₙ", "_{}"),
                    ];
                    egui::Grid::new("toolbox_grid")
                        .num_columns(2)
                        .spacing([4.0, 4.0])
                        .show(ui, |ui| {
                            for (idx, (label, snippet)) in buttons.iter().enumerate() {
                                if ui.add_sized([36.0, 28.0], egui::Button::new(*label)).clicked() {
                                    self.insert_template(snippet);
                                }
                                if idx % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });

                    ui.separator();
                    ui.small("Ink");
                    ui.horizontal(|ui| {
                        let colors = [
                            ("K", [17, 24, 39]),
                            ("R", [220, 38, 38]),
                            ("G", [22, 163, 74]),
                            ("B", [37, 99, 235]),
                        ];
                        for (lbl, rgb) in colors {
                            let active = self.draw_color == rgb;
                            let txt = egui::RichText::new(lbl)
                                .color(Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                            if ui.selectable_label(active, txt).clicked() {
                                self.draw_color = rgb;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        for w in [1.0_f32, 1.8, 3.0] {
                            let active = (self.stroke_width - w).abs() < 0.2;
                            if ui.selectable_label(active, format!("{w:.0}")).clicked() {
                                self.stroke_width = w;
                            }
                        }
                    });
                });
        } else {
            egui::TopBottomPanel::top("presentation_bar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Exit Presentation (Esc)").clicked() {
                        self.presentation_mode = false;
                    }
                });
            });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(212, 212, 216)))
            .show(ctx, |ui| {
                egui::ScrollArea::both().show(ui, |ui| {
                    let sheet_size = Vec2::new(
                        self.doc.page_width * self.zoom,
                        self.doc.page_height * self.zoom,
                    );
                    let sense = if self.tool == ActiveTool::Pointer {
                        Sense::click()
                    } else {
                        Sense::click_and_drag()
                    };
                    let (sheet_rect, sheet_resp) = ui.allocate_exact_size(sheet_size, sense);
                    let painter = ui.painter_at(sheet_rect);

                    painter.rect_filled(sheet_rect, egui::CornerRadius::ZERO, Color32::WHITE);
                    painter.rect_stroke(
                        sheet_rect,
                        egui::CornerRadius::ZERO,
                        Stroke::new(1.0, Color32::from_rgb(156, 163, 175)),
                        egui::StrokeKind::Outside,
                    );

                    if self.show_grid {
                        let step = 16.0 * self.zoom;
                        let dot_color = Color32::from_rgb(74, 222, 128);
                        let mut gx = sheet_rect.min.x + step;
                        while gx < sheet_rect.max.x {
                            let mut gy = sheet_rect.min.y + step;
                            while gy < sheet_rect.max.y {
                                painter.circle_filled(Pos2::new(gx, gy), 0.9, dot_color);
                                gy += step;
                            }
                            gx += step;
                        }
                    }

                    let mut deferred = Vec::new();
                    let is_carrying_eq =
                        matches!(self.carried, Some(DocumentItem::Equation(_)));
                    for item in &mut self.doc.items {
                        let item_id = item.id();
                        let is_selected = self.selected_id == Some(item_id);

                        match item {
                            DocumentItem::Drawing(dw) => {
                                let dw_rect = Rect::from_min_size(
                                    Pos2::new(
                                        sheet_rect.min.x + dw.x * self.zoom,
                                        sheet_rect.min.y + dw.y * self.zoom,
                                    ),
                                    Vec2::new(
                                        dw.width.max(12.0) * self.zoom,
                                        dw.height.max(12.0) * self.zoom,
                                    ),
                                )
                                .expand(6.0);
                                let resp = ui.interact(
                                    dw_rect,
                                    egui::Id::new(("dw_item", item_id)),
                                    Sense::click_and_drag(),
                                );
                                paint_drawing_item(
                                    &painter,
                                    dw,
                                    sheet_rect.min,
                                    self.zoom,
                                    is_selected,
                                    resp.hovered(),
                                );
                                if resp.clicked() {
                                    if self.tool == ActiveTool::Eraser {
                                        deferred.push(DeferredAction::Delete(item_id));
                                    } else {
                                        deferred.push(DeferredAction::Select(item_id));
                                    }
                                }
                                if resp.dragged() && self.tool == ActiveTool::Pointer {
                                    deferred.push(DeferredAction::DragMove(
                                        item_id,
                                        resp.drag_delta() / self.zoom,
                                    ));
                                }
                                let dw_clone = DocumentItem::Drawing(dw.clone());
                                resp.context_menu(|ui| {
                                    if ui.button("Pick up copy (Carry)").clicked() {
                                        deferred.push(DeferredAction::Carry(dw_clone.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Delete").clicked() {
                                        deferred.push(DeferredAction::Delete(item_id));
                                        ui.close_menu();
                                    }
                                });
                            }
                            DocumentItem::Equation(eq) => {
                                if self
                                    .editor
                                    .as_ref()
                                    .is_some_and(|e| e.item_id == Some(item_id))
                                {
                                    continue;
                                }
                                let ast = parse_math_source(&eq.source, eq.mode == EntryMode::Math);
                                let measure = EguiTextMeasure { painter: &painter };
                                let layout = layout_expr(&ast, eq.font_size, &measure);
                                let pos = Pos2::new(
                                    sheet_rect.min.x + eq.x * self.zoom,
                                    sheet_rect.min.y + eq.y * self.zoom,
                                );
                                let eq_rect = Rect::from_min_size(
                                    pos,
                                    Vec2::new(
                                        layout.width.max(24.0) * self.zoom,
                                        layout.height().max(20.0) * self.zoom,
                                    ),
                                )
                                .expand(5.0);

                                if eq.box_border {
                                    painter.rect_stroke(
                                        eq_rect,
                                        egui::CornerRadius::ZERO,
                                        Stroke::new(1.2, Color32::from_rgb(17, 24, 39)),
                                        egui::StrokeKind::Outside,
                                    );
                                }

                                let resp = ui.interact(
                                    eq_rect,
                                    egui::Id::new(("eq_item", item_id)),
                                    Sense::click_and_drag(),
                                );
                                let ink = if resp.hovered() || is_selected {
                                    Color32::from_rgb(29, 78, 216)
                                } else {
                                    Color32::from_rgb(17, 24, 39)
                                };

                                if is_selected {
                                    painter.rect_stroke(
                                        eq_rect,
                                        egui::CornerRadius::same(2),
                                        Stroke::new(1.2, Color32::from_rgb(59, 130, 246)),
                                        egui::StrokeKind::Outside,
                                    );
                                } else if resp.hovered() {
                                    painter.rect_stroke(
                                        eq_rect,
                                        egui::CornerRadius::same(2),
                                        Stroke::new(1.0, Color32::from_rgb(147, 197, 253)),
                                        egui::StrokeKind::Outside,
                                    );
                                }

                                paint_layout_box(&painter, pos, &layout, self.zoom, ink);

                                if resp.double_clicked() {
                                    deferred.push(DeferredAction::EditEquation(eq.clone()));
                                } else if resp.clicked() {
                                    if self.tool == ActiveTool::Eraser {
                                        deferred.push(DeferredAction::Delete(item_id));
                                    } else {
                                        deferred.push(DeferredAction::Select(item_id));
                                    }
                                }
                                if resp.dragged() && self.tool == ActiveTool::Pointer {
                                    deferred.push(DeferredAction::DragMove(
                                        item_id,
                                        resp.drag_delta() / self.zoom,
                                    ));
                                }

                                let eq_snap = eq.clone();
                                let proposals = if self.symbolic_enabled && eq.mode == EntryMode::Math
                                {
                                    propose_symbolic_actions(&eq.source)
                                } else {
                                    Vec::new()
                                };
                                resp.context_menu(|ui| {
                                    if ui.button("Edit").clicked() {
                                        deferred.push(DeferredAction::EditEquation(eq_snap.clone()));
                                        ui.close_menu();
                                    }
                                    if eq_snap.mode == EntryMode::Math
                                        && ui.button("Plot Expression").clicked()
                                    {
                                        deferred.push(DeferredAction::SendToPlotter(
                                            eq_snap.source.clone(),
                                            eq_snap.x,
                                            eq_snap.y,
                                        ));
                                        ui.close_menu();
                                    }
                                    if ui
                                        .button(if eq_snap.box_border {
                                            "Remove Border"
                                        } else {
                                            "Add Border"
                                        })
                                        .clicked()
                                    {
                                        deferred.push(DeferredAction::ToggleBorder(item_id));
                                        ui.close_menu();
                                    }
                                    if ui.button("Pick up copy (Carry)").clicked() {
                                        deferred.push(DeferredAction::Carry(
                                            DocumentItem::Equation(eq_snap.clone()),
                                        ));
                                        ui.close_menu();
                                    }
                                    if ui.button("Delete").clicked() {
                                        deferred.push(DeferredAction::Delete(item_id));
                                        ui.close_menu();
                                    }

                                    if !proposals.is_empty() {
                                        ui.separator();
                                        ui.small("Symbolic Computation");
                                        for prop in &proposals {
                                            ui.horizontal(|ui| {
                                                ui.label(&prop.result_source);
                                                if ui
                                                    .small_button("▼")
                                                    .on_hover_text("Insert below")
                                                    .clicked()
                                                {
                                                    deferred.push(DeferredAction::InsertBelow {
                                                        x: eq_snap.x,
                                                        y: eq_snap.y + 44.0,
                                                        source: prop.result_source.clone(),
                                                        font_size: eq_snap.font_size,
                                                    });
                                                    ui.close_menu();
                                                }
                                                if ui
                                                    .small_button("■")
                                                    .on_hover_text("Pick up & carry")
                                                    .clicked()
                                                {
                                                    deferred.push(DeferredAction::CarrySource(
                                                        prop.result_source.clone(),
                                                    ));
                                                    ui.close_menu();
                                                }
                                            });
                                        }
                                    }
                                });
                            }
                            DocumentItem::Plotter(plotter) => {
                                let pos = Pos2::new(
                                    sheet_rect.min.x + plotter.x * self.zoom,
                                    sheet_rect.min.y + plotter.y * self.zoom,
                                );
                                let act = show_plotter_widget(
                                    ui,
                                    plotter,
                                    pos,
                                    self.zoom,
                                    is_selected,
                                    is_carrying_eq,
                                    &mut self.editing_plot_slot,
                                );
                                if let Some(delta) = act.drag_delta {
                                    deferred.push(DeferredAction::DragMove(item_id, delta));
                                }
                                if let Some(slot_idx) = act.dropped_into_slot {
                                    deferred.push(DeferredAction::DropCarriedToPlotter {
                                        plotter_id: item_id,
                                        slot_idx,
                                    });
                                }
                                if act.delete_requested {
                                    deferred.push(DeferredAction::Delete(item_id));
                                }
                            }
                            DocumentItem::DrawingBox(db) => {
                                let pos = Pos2::new(
                                    sheet_rect.min.x + db.x * self.zoom,
                                    sheet_rect.min.y + db.y * self.zoom,
                                );
                                if let Some(delta) = show_drawing_box_widget(
                                    ui,
                                    db,
                                    pos,
                                    self.zoom,
                                    is_selected,
                                    &mut self.open_drawbox_cmd,
                                ) {
                                    deferred.push(DeferredAction::DragMove(item_id, delta));
                                }
                            }
                        }
                    }

                    self.apply_deferred(deferred);

                    // Handle interactive drawing tools on sheet
                    let drawing_kind = match self.tool {
                        ActiveTool::Line => Some(DrawingKind::Line),
                        ActiveTool::Freehand => Some(DrawingKind::Freehand),
                        ActiveTool::Arrow => Some(DrawingKind::Arrow),
                        ActiveTool::Ellipse => Some(DrawingKind::Ellipse),
                        ActiveTool::Rect => Some(DrawingKind::Rect),
                        ActiveTool::Pointer | ActiveTool::Eraser => None,
                    };

                    if let Some(kind) = drawing_kind {
                        if sheet_resp.drag_started() {
                            if let Some(p) = sheet_resp.interact_pointer_pos() {
                                let sx = self.snap_val((p.x - sheet_rect.min.x) / self.zoom);
                                let sy = self.snap_val((p.y - sheet_rect.min.y) / self.zoom);
                                let pt = Pos2::new(sx, sy);
                                self.draft_drawing = Some(DraftDrawing {
                                    kind,
                                    start: pt,
                                    points: vec![pt],
                                });
                            }
                        } else if sheet_resp.dragged() {
                            if let Some(p) = sheet_resp.interact_pointer_pos() {
                                let sx = self.snap_val((p.x - sheet_rect.min.x) / self.zoom);
                                let sy = self.snap_val((p.y - sheet_rect.min.y) / self.zoom);
                                if let Some(ref mut draft) = self.draft_drawing {
                                    let mut pt = Pos2::new(sx, sy);

                                    if ui.input(|i| i.modifiers.shift)
                                        && draft.kind != DrawingKind::Freehand
                                    {
                                        let dx = pt.x - draft.start.x;
                                        let dy = pt.y - draft.start.y;
                                        match draft.kind {
                                            DrawingKind::Line | DrawingKind::Arrow => {
                                                if dx.abs() > dy.abs() {
                                                    pt.y = draft.start.y;
                                                } else {
                                                    pt.x = draft.start.x;
                                                }
                                            }
                                            DrawingKind::Rect | DrawingKind::Ellipse => {
                                                let side = dx.abs().max(dy.abs());
                                                pt.x = draft.start.x + dx.signum() * side;
                                                pt.y = draft.start.y + dy.signum() * side;
                                            }
                                            DrawingKind::Freehand => {}
                                        }
                                    }

                                    if draft.kind == DrawingKind::Freehand {
                                        draft.points.push(pt);
                                    } else {
                                        draft.points = vec![draft.start, pt];
                                    }
                                }
                            }
                        } else if sheet_resp.drag_stopped() {
                            if let Some(draft) = self.draft_drawing.take() {
                                if draft.points.len() >= 2 {
                                    let min_x = draft
                                        .points
                                        .iter()
                                        .map(|p| p.x)
                                        .fold(f32::INFINITY, f32::min);
                                    let min_y = draft
                                        .points
                                        .iter()
                                        .map(|p| p.y)
                                        .fold(f32::INFINITY, f32::min);
                                    let max_x = draft
                                        .points
                                        .iter()
                                        .map(|p| p.x)
                                        .fold(f32::NEG_INFINITY, f32::max);
                                    let max_y = draft
                                        .points
                                        .iter()
                                        .map(|p| p.y)
                                        .fold(f32::NEG_INFINITY, f32::max);
                                    let w = (max_x - min_x).max(4.0);
                                    let h = (max_y - min_y).max(4.0);
                                    let rel_pts = draft
                                        .points
                                        .into_iter()
                                        .map(|p| (p.x - min_x, p.y - min_y))
                                        .collect();
                                    self.push_undo();
                                    let id = self.doc.add_drawing(DrawingItem {
                                        id: 0,
                                        kind: draft.kind,
                                        x: min_x,
                                        y: min_y,
                                        width: w,
                                        height: h,
                                        points: rel_pts,
                                        color: self.draw_color,
                                        stroke_width: self.stroke_width,
                                        dash: StrokeDash::Solid,
                                    });
                                    self.selected_id = Some(id);
                                }
                            }
                        }

                        // Paint active draft preview
                        if let Some(ref draft) = self.draft_drawing {
                            if draft.points.len() >= 2 {
                                let mx = draft
                                    .points
                                    .iter()
                                    .map(|p| p.x)
                                    .fold(f32::INFINITY, f32::min);
                                let my = draft
                                    .points
                                    .iter()
                                    .map(|p| p.y)
                                    .fold(f32::INFINITY, f32::min);
                                let max_x = draft
                                    .points
                                    .iter()
                                    .map(|p| p.x)
                                    .fold(f32::NEG_INFINITY, f32::max);
                                let max_y = draft
                                    .points
                                    .iter()
                                    .map(|p| p.y)
                                    .fold(f32::NEG_INFINITY, f32::max);
                                let rel_pts = draft
                                    .points
                                    .iter()
                                    .map(|p| (p.x - mx, p.y - my))
                                    .collect();
                                let preview = DrawingItem {
                                    id: 0,
                                    kind: draft.kind,
                                    x: mx,
                                    y: my,
                                    width: (max_x - mx).max(2.0),
                                    height: (max_y - my).max(2.0),
                                    points: rel_pts,
                                    color: self.draw_color,
                                    stroke_width: self.stroke_width,
                                    dash: StrokeDash::Solid,
                                };
                                paint_drawing_item(
                                    &painter,
                                    &preview,
                                    sheet_rect.min,
                                    self.zoom,
                                    false,
                                    false,
                                );
                            }
                        }
                    }

                    // Click empty sheet: place carried item or start typing
                    if sheet_resp.clicked() && self.tool == ActiveTool::Pointer {
                        if let Some(pointer) = sheet_resp.interact_pointer_pos() {
                            let sx = self.snap_val((pointer.x - sheet_rect.min.x) / self.zoom);
                            let sy = self.snap_val((pointer.y - sheet_rect.min.y) / self.zoom);

                            if let Some(mut carried) = self.carried.take() {
                                self.push_undo();
                                let new_id = self.doc.alloc_id();
                                carried = carried.with_new_id(new_id);
                                carried.set_position(sx, sy);
                                self.doc.items.push(carried);
                                self.selected_id = Some(new_id);
                            } else if self.editor.is_some() {
                                self.commit_editor();
                            } else {
                                self.selected_id = None;
                                self.editor = Some(ActiveEditor {
                                    item_id: None,
                                    x: sx,
                                    y: sy,
                                    source: String::new(),
                                    mode: self.mode,
                                    font_size: if self.mode == EntryMode::Math {
                                        22.0
                                    } else {
                                        17.0
                                    },
                                    box_border: false,
                                });
                            }
                        }
                    }

                    // Right-click empty sheet cancels carry
                    if sheet_resp.secondary_clicked() && self.carried.is_some() {
                        self.carried = None;
                    }

                    // Inline equation editor overlay
                    let mut should_commit = false;
                    let mut should_cancel = false;
                    if let Some(ref mut ed) = self.editor {
                        let ed_pos = Pos2::new(
                            sheet_rect.min.x + ed.x * self.zoom,
                            sheet_rect.min.y + ed.y * self.zoom,
                        );
                        egui::Area::new(egui::Id::new("inline_eq_editor"))
                            .fixed_pos(ed_pos)
                            .show(ctx, |ui| {
                                egui::Frame::popup(ui.style())
                                    .fill(Color32::WHITE)
                                    .stroke(Stroke::new(1.5, Color32::from_rgb(37, 99, 235)))
                                    .show(ui, |ui| {
                                        ui.set_min_width(280.0);
                                        let preview_ast = parse_math_source(
                                            &ed.source,
                                            ed.mode == EntryMode::Math,
                                        );
                                        let preview_measure = EguiTextMeasure {
                                            painter: ui.painter(),
                                        };
                                        let preview_layout = layout_expr(
                                            &preview_ast,
                                            ed.font_size,
                                            &preview_measure,
                                        );
                                        let (prev_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(
                                                preview_layout.width.max(140.0),
                                                preview_layout.height().max(26.0),
                                            ),
                                            Sense::hover(),
                                        );
                                        paint_layout_box(
                                            ui.painter(),
                                            prev_rect.min,
                                            &preview_layout,
                                            1.0,
                                            Color32::from_rgb(17, 24, 39),
                                        );

                                        let resp = ui.text_edit_singleline(&mut ed.source);
                                        resp.request_focus();
                                        if resp.changed() {
                                            let res = apply_typing_shortcuts(
                                                &ed.source,
                                                ed.source.len(),
                                                ed.mode == EntryMode::Math,
                                            );
                                            ed.source = res.text;
                                            if res.toggled_mode {
                                                ed.mode = match ed.mode {
                                                    EntryMode::Math => EntryMode::Text,
                                                    EntryMode::Text => EntryMode::Math,
                                                };
                                            }
                                        }

                                        ui.horizontal(|ui| {
                                            ui.selectable_value(&mut ed.mode, EntryMode::Math, "Math");
                                            ui.selectable_value(&mut ed.mode, EntryMode::Text, "Text");
                                            if ui.button("Done (Enter)").clicked()
                                                || ui.input(|i| i.key_pressed(egui::Key::Enter))
                                            {
                                                should_commit = true;
                                            }
                                            if ui.button("Cancel (Esc)").clicked()
                                                || ui.input(|i| i.key_pressed(egui::Key::Escape))
                                            {
                                                should_cancel = true;
                                            }
                                        });
                                    });
                            });
                    }

                    if should_commit {
                        self.commit_editor();
                    } else if should_cancel {
                        self.editor = None;
                    }

                    // Carried item ghost preview near cursor
                    if let Some(ref carried) = self.carried {
                        if let Some(pos) = ctx.pointer_hover_pos() {
                            egui::Area::new(egui::Id::new("carried_ghost"))
                                .interactable(false)
                                .fixed_pos(pos + Vec2::new(12.0, 10.0))
                                .show(ctx, |ui| {
                                    egui::Frame::popup(ui.style())
                                        .fill(Color32::from_rgb(219, 234, 254))
                                        .stroke(Stroke::new(1.0, Color32::from_rgb(37, 99, 235)))
                                        .show(ui, |ui| match carried {
                                            DocumentItem::Equation(eq) => {
                                                ui.label(format!("Carrying: {}", eq.source));
                                            }
                                            _ => {
                                                ui.label("Carrying item (Click to place, Esc to drop)");
                                            }
                                        });
                                });
                        }
                    }
                });
            });

        if self.show_help {
            egui::Window::new("Shortcuts & Reference")
                .open(&mut self.show_help)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("• Click anywhere on the sheet to write math or text.");
                    ui.label("• Shortcuts: aa -> α, # -> fraction, ^ -> exponent, _ -> index, // -> toggle Math/Text.");
                    ui.label("• Right-click an equation for Symbolic Computation (simplify, derivative, linear/quadratic solve).");
                    ui.label("• Use ▼ to insert below or ■ to carry and place anywhere (or drop into a Plotter slot).");
                    ui.label("• Drawing Box (>): commands like 'vline 4, 30; blue; rect 0,0,3,2; red'.");
                });
        }
    }
}
