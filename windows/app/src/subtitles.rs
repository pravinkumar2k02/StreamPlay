//! Turns the subtitle settings into what mpv needs.
//!
//! mpv cannot offset a centred subtitle horizontally, so text subtitles are hidden in mpv and drawn
//! again from their text through `osd-overlay`, at exactly the chosen spot. libass still does the
//! drawing, so every script is shaped correctly. Bitmap subtitles, and ASS with its own styling,
//! stay with mpv's renderer.

use streamplay_core::store::{EdgeStyle, SubtitleSettings};

/// The overlay's coordinate system is this high; its width follows the window's shape.
pub const RES_Y: u32 = 720;
const FONT_SIZE: f32 = 36.0;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Renderer {
    Overlay,
    Mpv,
}

pub fn renderer_for(codec: &str, settings: &SubtitleSettings) -> Renderer {
    match codec {
        "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub" => Renderer::Mpv,
        "ass" | "ssa" if settings.original_ass_styling => Renderer::Mpv,
        _ => Renderer::Overlay,
    }
}

/// Where a subtitle sits: the ASS numpad alignment, the point it hangs from and its widest width.
#[derive(Debug, PartialEq)]
pub struct Placement {
    pub alignment: u8,
    pub x: f32,
    pub y: f32,
    /// Fraction of the window width.
    pub max_width: f32,
}

/// The anchoring rules of the Android app's `SubtitleCueTransformer`.
pub fn placement(settings: &SubtitleSettings) -> Placement {
    let settings = settings.clamped();
    let (v, h) = (settings.vertical_position, settings.horizontal_position);
    let row = if v < 0.30 {
        6 // top
    } else if v > 0.70 {
        0 // bottom
    } else {
        3 // middle
    };
    let (column, max_width) = if h < 0.35 {
        (1, (0.95 - h).clamp(0.30, 0.90))
    } else if h > 0.65 {
        (3, (h - 0.05).clamp(0.30, 0.90))
    } else {
        (2, (2.0 * (h - 0.04).min(0.96 - h)).min(0.90).clamp(0.30, 0.90))
    };
    Placement { alignment: row + column, x: h, y: v, max_width }
}

/// Keeps subtitle text from being read as ASS markup.
fn escape(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        match c {
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            // A word joiner after the backslash stops it starting an escape such as \N.
            '\\' => out.push_str("\\\u{2060}"),
            '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

/// One `ass-events` line that draws `text`, for a window of `res_x` x [`RES_Y`].
pub fn overlay_event(settings: &SubtitleSettings, text: &str, res_x: u32) -> String {
    let settings = settings.clamped();
    let spot = placement(&settings);
    let [r, g, b] = settings.text_color.rgb();
    let size = (FONT_SIZE * settings.text_size_scale).round();
    let boxed = settings.background_opacity > 0.0;
    let (border, shadow) = match settings.edge_style {
        EdgeStyle::Outline => (2, 0),
        EdgeStyle::DropShadow => (0, 3),
        EdgeStyle::None => (0, 0),
    };
    // With a box behind the text, the shadow would only shift the box.
    let shadow = if boxed { 0 } else { shadow };
    let shadow_alpha = if boxed { "" } else { "\\4a&H00&" };
    let body = text.trim_end().split('\n').map(escape).collect::<Vec<_>>().join("\\N");
    format!(
        "{{\\an{}\\pos({:.0},{:.0})\\q0\\fs{size}\\1c&H{b:02X}{g:02X}{r:02X}&\\3c&H000000&\\4c&H000000&{shadow_alpha}\\bord{border}\\shad{shadow}}}{body}",
        spot.alignment,
        spot.x * res_x as f32,
        spot.y * RES_Y as f32,
    )
}

/// The side margin that makes libass wrap at the placement's widest width.
pub fn overlay_margin_x(settings: &SubtitleSettings, res_x: u32) -> u32 {
    (((1.0 - placement(settings).max_width) / 2.0) * res_x as f32).round() as u32
}

/// Properties for the parts drawn outside the event text: the box behind an overlay, and the
/// position and size of subtitles mpv renders itself.
pub fn mpv_properties(settings: &SubtitleSettings, res_x: u32) -> Vec<(&'static str, String)> {
    let settings = settings.clamped();
    let alpha = (settings.background_opacity * 255.0).round() as u8;
    let [r, g, b] = settings.text_color.rgb();
    let (outline, shadow) = match settings.edge_style {
        EdgeStyle::Outline => ("2", "0"),
        EdgeStyle::DropShadow => ("0", "3"),
        EdgeStyle::None => ("0", "0"),
    };
    let border_style = if alpha > 0 { "background-box" } else { "outline-and-shadow" };
    let back_color = format!("#{:02X}000000", if alpha > 0 { alpha } else { 255 });
    vec![
        ("osd-border-style", border_style.into()),
        ("osd-back-color", back_color.clone()),
        ("osd-margin-x", overlay_margin_x(&settings, res_x).to_string()),
        ("osd-margin-y", "0".into()),
        ("sub-pos", format!("{:.0}", settings.vertical_position * 100.0)),
        ("sub-scale", format!("{:.2}", settings.text_size_scale)),
        ("sub-color", format!("#FF{r:02X}{g:02X}{b:02X}")),
        ("sub-border-style", border_style.into()),
        ("sub-back-color", back_color),
        ("sub-outline-size", outline.into()),
        ("sub-shadow-offset", shadow.into()),
        ("sub-ass-override", if settings.original_ass_styling { "scale" } else { "strip" }.into()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use streamplay_core::store::TextColor;

    fn at(h: f32, v: f32) -> SubtitleSettings {
        SubtitleSettings { horizontal_position: h, vertical_position: v, ..SubtitleSettings::default() }
    }

    #[test]
    fn anchors_like_the_android_app() {
        assert_eq!(placement(&at(0.50, 0.90)).alignment, 2);
        assert_eq!(placement(&at(0.14, 0.10)).alignment, 7);
        assert_eq!(placement(&at(0.86, 0.50)).alignment, 6);
        assert!((placement(&at(0.50, 0.90)).max_width - 0.90).abs() < 1e-6);
        assert!((placement(&at(0.14, 0.90)).max_width - 0.81).abs() < 1e-6);
        assert!((placement(&at(0.86, 0.90)).max_width - 0.81).abs() < 1e-6);
    }

    #[test]
    fn draws_text_without_letting_it_act_as_markup() {
        let settings = SubtitleSettings { text_color: TextColor::Yellow, ..at(0.5, 0.9) };
        let event = overlay_event(&settings, "one {two}\nC:\\Next", 1280);
        assert!(event.starts_with("{\\an2\\pos(640,648)"), "{event}");
        assert!(event.contains("\\1c&H3BEBFF&"), "{event}");
        assert!(event.ends_with("one \\{two\\}\\NC:\\\u{2060}Next"), "{event}");
        assert!(!event.contains('\n'));
    }

    #[test]
    fn picks_the_renderer_by_subtitle_kind() {
        let mut settings = SubtitleSettings::default();
        assert_eq!(renderer_for("subrip", &settings), Renderer::Overlay);
        assert_eq!(renderer_for("ass", &settings), Renderer::Overlay);
        assert_eq!(renderer_for("hdmv_pgs_subtitle", &settings), Renderer::Mpv);
        settings.original_ass_styling = true;
        assert_eq!(renderer_for("ass", &settings), Renderer::Mpv);
        assert_eq!(renderer_for("subrip", &settings), Renderer::Overlay);
    }

    #[test]
    fn boxes_only_when_there_is_opacity() {
        let property =
            |s: &SubtitleSettings, name: &str| mpv_properties(s, 1280).into_iter().find(|(n, _)| *n == name).unwrap().1;
        let clear = SubtitleSettings::default();
        assert_eq!(property(&clear, "osd-border-style"), "outline-and-shadow");
        let half = SubtitleSettings { background_opacity: 0.5, ..clear };
        assert_eq!(property(&half, "osd-border-style"), "background-box");
        assert_eq!(property(&half, "osd-back-color"), "#80000000");
        assert_eq!(property(&clear, "osd-margin-x"), "64");
    }
}
