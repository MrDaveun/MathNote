use std::io::Cursor;

use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;
use thiserror::Error;

use crate::ast::{BigOpKind, ExprNode};
use crate::document::{DocumentItem, EntryMode, EquationItem, NoteDocument};
use crate::drawing::{
    parse_drawing_box_commands, DrawingBoxItem, DrawingItem, DrawingKind, StrokeDash,
};
use crate::plotter::PlotterItem;
use crate::shortcuts::parse_math_source;

#[derive(Debug, Error)]
pub enum MomError {
    #[error("XML parse error: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("UTF-8 decode error: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn read_mom_xml(xml: &str) -> Result<NoteDocument, MomError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut doc = NoteDocument::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) if e.name().as_ref() == b"o" => {
                if let Some(item) = parse_object_tag(&mut reader, &e, &mut doc)? {
                    doc.items.push(item);
                }
            }
            Event::Empty(e) if e.name().as_ref() == b"o" => {
                if let Some(w) = attr_f32(&e, b"page_w") {
                    doc.page_width = w.max(400.0);
                }
                if let Some(h) = attr_f32(&e, b"page_h") {
                    doc.page_height = h.max(400.0);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    Ok(doc)
}

fn parse_object_tag(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
    doc: &mut NoteDocument,
) -> Result<Option<DocumentItem>, MomError> {
    let x = attr_f32(start, b"X").unwrap_or(40.0);
    let y = attr_f32(start, b"Y").unwrap_or(40.0);
    if let Some(w) = attr_f32(start, b"page_w") {
        doc.page_width = w.max(400.0);
    }
    if let Some(h) = attr_f32(start, b"page_h") {
        doc.page_height = h.max(400.0);
    }
    let box_border = attr_str(start, b"border").as_deref() == Some("1");

    let mut buf = Vec::new();
    let mut result: Option<DocumentItem> = None;

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                b"ex" => {
                    let fh = attr_f32(&e, b"fh").unwrap_or(200.0);
                    let font_size = (fh / 10.0).clamp(11.0, 48.0);
                    let is_text = attr_str(&e, b"stxt").as_deref() == Some("1");
                    let source = parse_ex_content(reader, is_text)?;
                    if !source.trim().is_empty() && result.is_none() {
                        let id = doc.alloc_id();
                        result = Some(DocumentItem::Equation(EquationItem {
                            id,
                            x,
                            y,
                            source,
                            mode: if is_text { EntryMode::Text } else { EntryMode::Math },
                            font_size,
                            box_border,
                        }));
                    }
                }
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Event::Empty(e) => match e.name().as_ref() {
                b"plot" => {
                    let id = doc.alloc_id();
                    result = Some(DocumentItem::Plotter(parse_plot_tag(&e, id, x, y)));
                }
                b"drawbox" => {
                    let id = doc.alloc_id();
                    result = Some(DocumentItem::DrawingBox(parse_drawbox_tag(&e, id, x, y)));
                }
                b"dw" => {
                    if let Some(drawing) = parse_dw_tag(&e, doc.alloc_id(), x, y) {
                        result = Some(DocumentItem::Drawing(drawing));
                    }
                }
                _ => {}
            },
            Event::End(e) if e.name().as_ref() == b"o" => break,
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    Ok(result)
}

fn parse_ex_content(reader: &mut Reader<&[u8]>, is_text: bool) -> Result<String, MomError> {
    let mut tokens: Vec<String> = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Empty(e) => match e.name().as_ref() {
                b"var" => {
                    if let Some(t) = attr_str(&e, b"t") {
                        tokens.push(t);
                    }
                }
                b"opr" => {
                    if let Some(s) = attr_str(&e, b"s") {
                        tokens.push(s);
                    }
                }
                _ => {}
            },
            Event::Start(e) => match e.name().as_ref() {
                b"fra" => {
                    let (num, den) = parse_two_ex_children(reader, b"fra")?;
                    tokens.push(format!("\\frac{{{num}}}{{{den}}}"));
                }
                b"pwr" => {
                    let (base, exp) = parse_two_ex_children(reader, b"pwr")?;
                    tokens.push(format!("{base}^{{{exp}}}"));
                }
                b"idx" => {
                    let (base, sub) = parse_two_ex_children(reader, b"idx")?;
                    tokens.push(format!("{base}_{{{sub}}}"));
                }
                b"elm" => {
                    let tp = attr_str(&e, b"tp").unwrap_or_default();
                    let inner = parse_single_ex_child(reader, b"elm")?;
                    match tp.as_str() {
                        "8" => tokens.push(format!("\\sqrt{{{inner}}}")),
                        "1" => tokens.push(format!("({inner})")),
                        "2" => tokens.push(format!("[{inner}]")),
                        "10" => tokens.push(format!("\\sum {inner}")),
                        "11" => tokens.push(format!("\\int {inner}")),
                        _ => tokens.push(inner),
                    }
                }
                b"ex" => {
                    let nested = parse_ex_content(reader, is_text)?;
                    if !nested.is_empty() {
                        tokens.push(nested);
                    }
                }
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Event::Text(t) => {
                let txt = t.unescape()?.into_owned();
                if !txt.trim().is_empty() {
                    tokens.push(txt);
                }
            }
            Event::End(e) if e.name().as_ref() == b"ex" => break,
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    if is_text {
        Ok(tokens.join(" "))
    } else {
        Ok(tokens.join(""))
    }
}

fn parse_single_ex_child(reader: &mut Reader<&[u8]>, end_tag: &[u8]) -> Result<String, MomError> {
    let mut inner = String::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) if e.name().as_ref() == b"ex" => {
                inner = parse_ex_content(reader, false)?;
            }
            Event::End(e) if e.name().as_ref() == end_tag => break,
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(inner)
}

fn parse_two_ex_children(
    reader: &mut Reader<&[u8]>,
    end_tag: &[u8],
) -> Result<(String, String), MomError> {
    let mut parts = Vec::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) if e.name().as_ref() == b"ex" => {
                parts.push(parse_ex_content(reader, false)?);
            }
            Event::End(e) if e.name().as_ref() == end_tag => break,
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    let first = parts.first().cloned().unwrap_or_default();
    let second = parts.get(1).cloned().unwrap_or_default();
    Ok((first, second))
}

fn skip_element(reader: &mut Reader<&[u8]>, tag: &[u8]) -> Result<(), MomError> {
    let mut depth = 1_usize;
    let mut buf = Vec::new();
    while depth > 0 {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) if e.name().as_ref() == tag => depth += 1,
            Event::End(e) if e.name().as_ref() == tag => depth -= 1,
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(())
}

fn parse_plot_tag(e: &BytesStart<'_>, id: u64, x: f32, y: f32) -> PlotterItem {
    let mut p = PlotterItem::new_default(id, x, y);
    p.width = attr_f32(e, b"w").unwrap_or(380.0);
    p.height = attr_f32(e, b"h").unwrap_or(250.0);
    p.x_min = attr_f64(e, b"x_min").unwrap_or(-10.0);
    p.x_max = attr_f64(e, b"x_max").unwrap_or(10.0);
    p.y_min = attr_f64(e, b"y_min").unwrap_or(-10.0);
    p.y_max = attr_f64(e, b"y_max").unwrap_or(10.0);
    p.x_log = attr_str(e, b"x_log").as_deref() == Some("1");
    p.y_log = attr_str(e, b"y_log").as_deref() == Some("1");
    p.show_analysis = attr_str(e, b"analysis").as_deref() != Some("0");
    p.functions[0].expr = attr_str(e, b"f1").unwrap_or_default();
    p.functions[1].expr = attr_str(e, b"f2").unwrap_or_default();
    p.functions[2].expr = attr_str(e, b"f3").unwrap_or_default();
    p
}

fn parse_drawbox_tag(e: &BytesStart<'_>, id: u64, x: f32, y: f32) -> DrawingBoxItem {
    let command_text = attr_str(e, b"cmd").unwrap_or_default();
    let shapes = parse_drawing_box_commands(&command_text);
    DrawingBoxItem {
        id,
        x,
        y,
        width: attr_f32(e, b"w").unwrap_or(300.0),
        height: attr_f32(e, b"h").unwrap_or(200.0),
        origin_x: attr_f32(e, b"ox").unwrap_or(150.0),
        origin_y: attr_f32(e, b"oy").unwrap_or(100.0),
        unit_scale: attr_f32(e, b"scale").unwrap_or(20.0),
        command_text,
        shapes,
    }
}

fn parse_dw_tag(e: &BytesStart<'_>, id: u64, x: f32, y: f32) -> Option<DrawingItem> {
    let kind = match attr_str(e, b"kind").as_deref() {
        Some("line") => DrawingKind::Line,
        Some("arrow") => DrawingKind::Arrow,
        Some("ellipse") => DrawingKind::Ellipse,
        Some("rect") => DrawingKind::Rect,
        _ => DrawingKind::Freehand,
    };
    let pts_raw = attr_str(e, b"pts")?;
    let points: Vec<(f32, f32)> = pts_raw
        .split(';')
        .filter_map(|pair| {
            let mut it = pair.split(',');
            let px = it.next()?.parse::<f32>().ok()?;
            let py = it.next()?.parse::<f32>().ok()?;
            Some((px, py))
        })
        .collect();
    if points.is_empty() {
        return None;
    }
    let dash = match attr_str(e, b"dash").as_deref() {
        Some("dashed") => StrokeDash::Dashed,
        Some("dashdot") => StrokeDash::DashDot,
        _ => StrokeDash::Solid,
    };
    Some(DrawingItem {
        id,
        kind,
        x,
        y,
        width: attr_f32(e, b"w").unwrap_or(40.0),
        height: attr_f32(e, b"h").unwrap_or(40.0),
        points,
        color: parse_rgb_attr(attr_str(e, b"clr").as_deref()),
        stroke_width: attr_f32(e, b"sw").unwrap_or(1.5),
        dash,
    })
}

pub fn write_mom_xml(doc: &NoteDocument) -> Result<String, MomError> {
    let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), b' ', 2);
    writer.write_event(Event::Start(BytesStart::new("mathomir")))?;

    let mut page_meta = BytesStart::new("o");
    page_meta.push_attribute(("t", "page"));
    page_meta.push_attribute(("page_w", doc.page_width.to_string().as_str()));
    page_meta.push_attribute(("page_h", doc.page_height.to_string().as_str()));
    writer.write_event(Event::Empty(page_meta))?;

    for item in &doc.items {
        let (x, y) = item.position();
        let mut obj = BytesStart::new("o");
        obj.push_attribute(("X", x.to_string().as_str()));
        obj.push_attribute(("Y", y.to_string().as_str()));
        if let DocumentItem::Equation(eq) = item {
            if eq.box_border {
                obj.push_attribute(("border", "1"));
            }
        }
        writer.write_event(Event::Start(obj))?;

        match item {
            DocumentItem::Equation(eq) => {
                write_equation_xml(&mut writer, eq)?;
            }
            DocumentItem::Drawing(dw) => {
                let mut tag = BytesStart::new("dw");
                let kind_str = match dw.kind {
                    DrawingKind::Freehand => "freehand",
                    DrawingKind::Line => "line",
                    DrawingKind::Arrow => "arrow",
                    DrawingKind::Ellipse => "ellipse",
                    DrawingKind::Rect => "rect",
                };
                let dash_str = match dw.dash {
                    StrokeDash::Solid => "solid",
                    StrokeDash::Dashed => "dashed",
                    StrokeDash::DashDot => "dashdot",
                };
                let pts_str = dw
                    .points
                    .iter()
                    .map(|(px, py)| format!("{px},{py}"))
                    .collect::<Vec<_>>()
                    .join(";");
                let clr = format!("{},{},{}", dw.color[0], dw.color[1], dw.color[2]);
                tag.push_attribute(("kind", kind_str));
                tag.push_attribute(("w", dw.width.to_string().as_str()));
                tag.push_attribute(("h", dw.height.to_string().as_str()));
                tag.push_attribute(("sw", dw.stroke_width.to_string().as_str()));
                tag.push_attribute(("dash", dash_str));
                tag.push_attribute(("clr", clr.as_str()));
                tag.push_attribute(("pts", pts_str.as_str()));
                writer.write_event(Event::Empty(tag))?;
            }
            DocumentItem::Plotter(p) => {
                let mut tag = BytesStart::new("plot");
                tag.push_attribute(("w", p.width.to_string().as_str()));
                tag.push_attribute(("h", p.height.to_string().as_str()));
                tag.push_attribute(("x_min", p.x_min.to_string().as_str()));
                tag.push_attribute(("x_max", p.x_max.to_string().as_str()));
                tag.push_attribute(("y_min", p.y_min.to_string().as_str()));
                tag.push_attribute(("y_max", p.y_max.to_string().as_str()));
                tag.push_attribute(("x_log", if p.x_log { "1" } else { "0" }));
                tag.push_attribute(("y_log", if p.y_log { "1" } else { "0" }));
                tag.push_attribute(("analysis", if p.show_analysis { "1" } else { "0" }));
                tag.push_attribute(("f1", p.functions[0].expr.as_str()));
                tag.push_attribute(("f2", p.functions[1].expr.as_str()));
                tag.push_attribute(("f3", p.functions[2].expr.as_str()));
                writer.write_event(Event::Empty(tag))?;
            }
            DocumentItem::DrawingBox(db) => {
                let mut tag = BytesStart::new("drawbox");
                tag.push_attribute(("w", db.width.to_string().as_str()));
                tag.push_attribute(("h", db.height.to_string().as_str()));
                tag.push_attribute(("ox", db.origin_x.to_string().as_str()));
                tag.push_attribute(("oy", db.origin_y.to_string().as_str()));
                tag.push_attribute(("scale", db.unit_scale.to_string().as_str()));
                tag.push_attribute(("cmd", db.command_text.as_str()));
                writer.write_event(Event::Empty(tag))?;
            }
        }

        writer.write_event(Event::End(BytesEnd::new("o")))?;
    }

    writer.write_event(Event::End(BytesEnd::new("mathomir")))?;
    let bytes = writer.into_inner().into_inner();
    Ok(std::str::from_utf8(&bytes)?.to_string())
}

fn write_equation_xml(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    eq: &EquationItem,
) -> Result<(), MomError> {
    let mut ex = BytesStart::new("ex");
    let fh = ((eq.font_size * 10.0).round() as i32).to_string();
    ex.push_attribute(("fh", fh.as_str()));
    if eq.mode == EntryMode::Text {
        ex.push_attribute(("stxt", "1"));
    }
    writer.write_event(Event::Start(ex))?;

    if eq.mode == EntryMode::Text {
        for word in eq.source.split(' ') {
            let mut var = BytesStart::new("var");
            var.push_attribute(("t", word));
            writer.write_event(Event::Empty(var))?;
        }
    } else {
        let ast = parse_math_source(&eq.source, true);
        write_ast_xml(writer, &ast)?;
    }

    writer.write_event(Event::End(BytesEnd::new("ex")))?;
    Ok(())
}

fn write_ast_xml(writer: &mut Writer<Cursor<Vec<u8>>>, node: &ExprNode) -> Result<(), MomError> {
    match node {
        ExprNode::Sequence(items) => {
            for item in items {
                write_ast_xml(writer, item)?;
            }
        }
        ExprNode::Text(t) | ExprNode::Number(t) | ExprNode::Symbol(t) => {
            let mut var = BytesStart::new("var");
            var.push_attribute(("t", t.as_str()));
            writer.write_event(Event::Empty(var))?;
        }
        ExprNode::Operator(s) => {
            let mut opr = BytesStart::new("opr");
            opr.push_attribute(("s", s.as_str()));
            writer.write_event(Event::Empty(opr))?;
        }
        ExprNode::Fraction { num, den } => {
            writer.write_event(Event::Start(BytesStart::new("fra")))?;
            writer.write_event(Event::Start(BytesStart::new("ex")))?;
            write_ast_xml(writer, num)?;
            writer.write_event(Event::End(BytesEnd::new("ex")))?;
            writer.write_event(Event::Start(BytesStart::new("ex")))?;
            write_ast_xml(writer, den)?;
            writer.write_event(Event::End(BytesEnd::new("ex")))?;
            writer.write_event(Event::End(BytesEnd::new("fra")))?;
        }
        ExprNode::Power { base, exp } => {
            writer.write_event(Event::Start(BytesStart::new("pwr")))?;
            writer.write_event(Event::Start(BytesStart::new("ex")))?;
            write_ast_xml(writer, base)?;
            writer.write_event(Event::End(BytesEnd::new("ex")))?;
            writer.write_event(Event::Start(BytesStart::new("ex")))?;
            write_ast_xml(writer, exp)?;
            writer.write_event(Event::End(BytesEnd::new("ex")))?;
            writer.write_event(Event::End(BytesEnd::new("pwr")))?;
        }
        ExprNode::Index { base, sub } => {
            writer.write_event(Event::Start(BytesStart::new("idx")))?;
            writer.write_event(Event::Start(BytesStart::new("ex")))?;
            write_ast_xml(writer, base)?;
            writer.write_event(Event::End(BytesEnd::new("ex")))?;
            writer.write_event(Event::Start(BytesStart::new("ex")))?;
            write_ast_xml(writer, sub)?;
            writer.write_event(Event::End(BytesEnd::new("ex")))?;
            writer.write_event(Event::End(BytesEnd::new("idx")))?;
        }
        ExprNode::Root { radicand, .. } => {
            let mut elm = BytesStart::new("elm");
            elm.push_attribute(("tp", "8"));
            writer.write_event(Event::Start(elm))?;
            writer.write_event(Event::Start(BytesStart::new("ex")))?;
            write_ast_xml(writer, radicand)?;
            writer.write_event(Event::End(BytesEnd::new("ex")))?;
            writer.write_event(Event::End(BytesEnd::new("elm")))?;
        }
        ExprNode::Bracket { left, inner, .. } => {
            let mut elm = BytesStart::new("elm");
            elm.push_attribute(("tp", if *left == '[' { "2" } else { "1" }));
            writer.write_event(Event::Start(elm))?;
            writer.write_event(Event::Start(BytesStart::new("ex")))?;
            write_ast_xml(writer, inner)?;
            writer.write_event(Event::End(BytesEnd::new("ex")))?;
            writer.write_event(Event::End(BytesEnd::new("elm")))?;
        }
        ExprNode::BigOp {
            kind,
            lower,
            upper,
            body,
        } => {
            let cmd = match kind {
                BigOpKind::Sum => "\\sum",
                BigOpKind::Product => "\\prod",
                BigOpKind::Integral => "\\int",
            };
            let mut var = BytesStart::new("var");
            var.push_attribute(("t", cmd));
            writer.write_event(Event::Empty(var))?;
            if let Some(lo) = lower {
                let mut l_var = BytesStart::new("var");
                l_var.push_attribute(("t", "_{"));
                writer.write_event(Event::Empty(l_var))?;
                write_ast_xml(writer, lo)?;
                let mut r_var = BytesStart::new("var");
                r_var.push_attribute(("t", "}"));
                writer.write_event(Event::Empty(r_var))?;
            }
            if let Some(up) = upper {
                let mut l_var = BytesStart::new("var");
                l_var.push_attribute(("t", "^{"));
                writer.write_event(Event::Empty(l_var))?;
                write_ast_xml(writer, up)?;
                let mut r_var = BytesStart::new("var");
                r_var.push_attribute(("t", "}"));
                writer.write_event(Event::Empty(r_var))?;
            }
            if !body.is_empty() {
                write_ast_xml(writer, body)?;
            }
        }
    }
    Ok(())
}

fn attr_str(e: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key {
            return attr.unescape_value().ok().map(|v| v.into_owned());
        }
    }
    None
}

fn attr_f32(e: &BytesStart<'_>, key: &[u8]) -> Option<f32> {
    attr_str(e, key)?.parse::<f32>().ok()
}

fn attr_f64(e: &BytesStart<'_>, key: &[u8]) -> Option<f64> {
    attr_str(e, key)?.parse::<f64>().ok()
}

fn parse_rgb_attr(val: Option<&str>) -> [u8; 3] {
    let Some(s) = val else {
        return [17, 24, 39];
    };
    let nums: Vec<u8> = s.split(',').filter_map(|n| n.trim().parse::<u8>().ok()).collect();
    if nums.len() == 3 {
        [nums[0], nums[1], nums[2]]
    } else {
        [17, 24, 39]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_legacy_mom_xml_equation() {
        let sample = r#"<?xml version="1.0"?>
        <mathomir>
          <o X="79" Y="338">
            <ex fh="240">
              <var t="x" />
              <opr s="+" />
              <fra>
                <ex><var t="y" /></ex>
                <ex><var t="a" /></ex>
              </fra>
              <opr s="=" />
              <elm tp="8"><ex><var t="3" /></ex></elm>
            </ex>
          </o>
        </mathomir>"#;

        let doc = read_mom_xml(sample).unwrap();
        assert_eq!(doc.items.len(), 1);
        match &doc.items[0] {
            DocumentItem::Equation(eq) => {
                assert!((eq.x - 79.0).abs() < 1e-4);
                assert!((eq.y - 338.0).abs() < 1e-4);
                assert_eq!(eq.source, "x+\\frac{y}{a}=\\sqrt{3}");
            }
            other => panic!("expected equation, got {other:?}"),
        }
    }

    #[test]
    fn round_trips_document_through_mom_xml() {
        let original = NoteDocument::welcome_demo();
        let xml = write_mom_xml(&original).unwrap();
        let reloaded = read_mom_xml(&xml).unwrap();
        assert_eq!(reloaded.items.len(), original.items.len());
    }
}
