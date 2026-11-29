use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Painter};
use mathnote_core::{Size, TextMeasure};

pub struct EguiTextMeasure<'a> {
    pub painter: &'a Painter,
}

impl TextMeasure for EguiTextMeasure<'_> {
    fn measure(&self, text: &str, font_size: f32, italic: bool) -> Size {
        let mut job = LayoutJob::default();
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: FontId::proportional(font_size),
                color: Color32::BLACK,
                italics: italic,
                ..Default::default()
            },
        );
        let galley = self.painter.layout_job(job);
        Size {
            width: galley.size().x,
            height: galley.size().y,
        }
    }
}
